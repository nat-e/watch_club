//! Fills the database with what to try the app with: the Instance Administrator, the Sources of
//! the dev catalog's Radarr, Sonarr, Sportarr and Chaptarr and of its folders of Movies, TV Shows,
//! Sports Events and Books, and an import of every Source, which brings in their Contents. Only for
//! development: the primary worktree runs it with `pnpm --filter server seed`, and the other
//! worktrees copy its database. It only adds what's missing, so it can run again, such as after the
//! catalog changes.

mod catalog;

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::Context;
use secrecy::{ExposeSecret, SecretString};
use tokio_util::sync::CancellationToken;
use watch_club::{
    AppContext,
    api_client::HttpClient,
    config::Config,
    db::{self, Pool},
    domain::{
        accounts::{
            instance_administrator::{self, CreateInstanceAdministratorError},
            preferences::Locale,
            users::{Password, Username},
        },
        playback::Streams,
        sources::{
            self, Source, SourceType,
            jobs::QueueMediaImports,
            servarr::{self, CommonServarrConfiguration, ServarrAppKind, ServarrConfiguration},
        },
    },
    jobs,
    utils::filesystem::AbsoluteFolder,
};

/// The Instance Administrator's username
const USERNAME: &str = "admin";
/// The Instance Administrator's password
const PASSWORD: &str = "passw0rd";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    let db = db::connect(config.database_url.expose_secret()).await?;
    // The seed shares the cache folder with the server it seeds for, which owns it: it only names
    // the folder, so it leaves the runs of a server that's playing alone
    let streams = Streams::in_cache_folder(db.clone(), &config.cache_dir);
    // The seed publishes no changes, and nothing listens to them
    let context = AppContext::new(
        config,
        db,
        HttpClient::new()?,
        streams,
        CancellationToken::new(),
    )?;

    seed_instance_administrator(&context).await?;
    seed_catalog_sources(&context).await?;
    queue_catalog_imports(&context.db).await?;
    Ok(())
}

/// Creates the Instance Administrator, unless the database has one.
async fn seed_instance_administrator(context: &AppContext) -> anyhow::Result<()> {
    let username = Username::parse(USERNAME).expect("the seed's username follows the rules");
    let password = Password::parse(PASSWORD.into()).expect("the seed's password follows the rules");

    // Signs them in too, on a device nobody uses
    match instance_administrator::create(context, username, password, Locale::EnUs).await {
        Ok(_) => println!("Sign in as {USERNAME} with the password \"{PASSWORD}\""),
        Err(CreateInstanceAdministratorError::AlreadyExists) => {
            println!("The database already has its Instance Administrator");
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

/// Queues the job that imports the new and changed files of every Source, which brings the dev
/// catalog's Movies, TV Shows, Sports Events and Books in as Media Files. The server's job runner runs it,
/// and queues it again every 15 minutes. Queues nothing while one waits or runs, such as the last
/// seed's.
async fn queue_catalog_imports(db: &Pool) -> anyhow::Result<()> {
    match jobs::enqueue_unless_unfinished(db, QueueMediaImports {}).await? {
        Some(_) => println!("Queued an import of every Source, which the server runs"),
        None => println!("An import of every Source already waits or runs"),
    }
    Ok(())
}

/// Adds a Source for each of the dev catalog's apps and folders, unless the database has a Source
/// of that app, or a Filesystem Source of that folder's Media Type. Skips the apps that don't run.
async fn seed_catalog_sources(context: &AppContext) -> anyhow::Result<()> {
    let existing_sources = sources::list(&context.db).await?;
    // The catalog is in the primary worktree, which every worktree shares
    let primary_worktree = primary_worktree()?;
    for folder in catalog::FOLDERS {
        seed_catalog_folder(context, &existing_sources, &primary_worktree, &folder).await?;
    }

    for source in catalog::SOURCES {
        let name = source.app.name();
        let has_source_of_app = existing_sources
            .iter()
            .any(|existing| existing.source_type() == SourceType::from(source.app));
        if has_source_of_app {
            println!("The database already has a {name} Source");
            continue;
        }

        // Tests the connection first, as the form does, which also skips the apps that don't run
        let url = source.url();
        let api_key = SecretString::from(source.api_key);
        let choices = match servarr::test_connection(
            &context.http_client,
            source.app,
            &url,
            &api_key,
        )
        .await
        {
            Ok(choices) => choices,
            Err(error) => {
                println!(
                    "The dev catalog's {name} wasn't added, as {error}. Run `pnpm catalog`, then seed again"
                );
                continue;
            }
        };
        let quality_profile = choices
            .quality_profiles
            .iter()
            .find(|profile| profile.id == source.quality_profile_id)
            .cloned()
            .with_context(|| {
                format!(
                    "the dev catalog's {name} has no quality profile {}",
                    source.quality_profile_id
                )
            })?;

        let local_root_folder = primary_worktree.join(source.local_root_folder);
        let local_root_folder = match AbsoluteFolder::parse(&local_root_folder.to_string_lossy())
            .await
        {
            Ok(folder) => folder,
            Err(error) => {
                println!(
                    "The dev catalog's {name} wasn't added, as its local root folder: {error}. Run `pnpm catalog`, then seed again"
                );
                continue;
            }
        };
        let common = CommonServarrConfiguration {
            url: url
                .parse()
                .with_context(|| format!("the dev catalog's {name} has an invalid URL"))?,
            quality_profile,
            root_folder_path: source.root_folder_path.to_owned(),
            local_root_folder_path: Some(local_root_folder),
        };
        let configuration = match source.app {
            ServarrAppKind::Radarr => ServarrConfiguration::Radarr(common),
            ServarrAppKind::Sonarr => ServarrConfiguration::Sonarr(common),
            ServarrAppKind::Sportarr => ServarrConfiguration::Sportarr(common),
            ServarrAppKind::Chaptarr => {
                let metadata_profile = choices
                    .metadata_profiles
                    .unwrap_or_default()
                    .into_iter()
                    .find(|profile| Some(profile.id) == source.metadata_profile_id)
                    .with_context(|| {
                        format!(
                            "the dev catalog's {name} has no metadata profile {:?}",
                            source.metadata_profile_id
                        )
                    })?;
                ServarrConfiguration::Chaptarr {
                    common,
                    metadata_profile,
                }
            }
        };
        servarr::create(context, configuration, &api_key).await?;
        println!("Added the dev catalog's {name} as a Source");
    }
    Ok(())
}

/// Adds a Filesystem Source of the dev catalog's folder, unless the database already has a
/// Filesystem Source of its Media Type.
async fn seed_catalog_folder(
    context: &AppContext,
    existing_sources: &[Source],
    primary_worktree: &Path,
    folder: &catalog::CatalogFolder,
) -> anyhow::Result<()> {
    let has_folder_source = existing_sources.iter().any(|source| {
        source.source_type() == SourceType::Filesystem && source.media_type() == folder.media_type
    });
    if has_folder_source {
        println!(
            "The dev catalog's folder {} wasn't added, as the database has a Filesystem Source of its Media Type",
            folder.path
        );
        return Ok(());
    }

    let path = primary_worktree.join(folder.path);
    let path = match AbsoluteFolder::parse(&path.to_string_lossy()).await {
        Ok(path) => path,
        Err(error) => {
            println!(
                "The dev catalog's folder {} wasn't added, as {error}. Run `pnpm catalog`, then seed again",
                folder.path
            );
            return Ok(());
        }
    };
    sources::filesystem::create(context, folder.media_type, path).await?;
    println!("Added the dev catalog's folder {} as a Source", folder.path);
    Ok(())
}

/// Returns the folder of the repository's primary worktree.
fn primary_worktree() -> anyhow::Result<PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .context("failed to run git")?;
    anyhow::ensure!(output.status.success(), "git didn't find the repository");
    let git_dir = PathBuf::from(String::from_utf8(output.stdout)?.trim());
    git_dir
        .parent()
        .map(PathBuf::from)
        .context("the repository's .git folder has no parent")
}
