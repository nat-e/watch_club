//! Sportarr's own calls: the Sports Events WatchClub asks it to download, their downloads, and the
//! files of the Sports Events it downloaded.
//!
//! Sportarr keeps each event in a league, and can split a fighting event into Parts, such as its
//! Prelims and Main Card, each with its own monitoring, search, download and file. A request waits
//! for the Parts Sportarr monitors but the Post Show, which Sportarr doesn't wait for either.

use std::time::Duration;

use anyhow::Context;
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize, de::IgnoredAny};
use serde_json::json;
use tracing::Level;

use super::{
    CommonServarrConfiguration, DownloadState, LIBRARY_TIMEOUT, RequestedDownloads,
    ServarrImportCandidate, ServarrItemId,
    download_queue::{self, AwaitedFile, QueuedDownload},
};
use crate::{
    api_client::ApiClient,
    domain::{
        contents::{
            matching::{MediaIdentity, PartIdentity, SportsEventIdentity},
            metadata::{SportarrId, SportsEventToDownload, SportsLeague},
        },
        library::media_files::ImportCandidate,
    },
};

/// The time Sportarr has to add a league, as it first asks sportarr.net about it, which can take
/// longer than the 10 s other calls get
const ADD_LEAGUE_TIMEOUT: Duration = Duration::from_secs(60);

/// The Part of a fighting event that Sportarr never waits for, as most releases don't have it
const POST_SHOW: &str = "Post Show";

/// The name Sportarr's queue can give a download of a whole event, in place of a Part's
const FULL_EVENT: &str = "Full Event";

/// Returns the import candidates of the Sportarr Source: the files of its Sports Events on its
/// quality profile, in its root folder and not parked, with their paths relative to it.
///
/// Sportarr lists every event it knows at once, with no paging, each with its files on disk: the
/// whole event, or some of its Parts, such as a UFC event's Prelims and Main Card. Its events don't
/// say their root folder, so a file's path does. It parks the files it hides from media servers in
/// a hidden folder, such as a UFC event's Parts once it keeps the whole event: they're left out.
pub(super) async fn list_import_candidates(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
) -> anyhow::Result<Vec<ServarrImportCandidate>> {
    let events: Vec<SportarrEvent> = api
        .get_required_within("/events", &[], &[], LIBRARY_TIMEOUT)
        .await
        .context("failed to list the Sports Events of the Source's Sportarr")?;

    Ok(events
        .into_iter()
        .flat_map(|event| event.into_candidates(configuration))
        .collect())
}

/// Returns Sportarr's ID of the Sports Event, after adding it, with its league when Sportarr
/// doesn't have it, in the Source's quality profile, and searching for it once it has started. An
/// event Sportarr lists without monitoring it, as it lists every event of its leagues, is
/// monitored and searched for.
///
/// An event Sportarr monitors, or has, keeps its own profile, as the Instance Administrator set it,
/// and a league keeps its own root folder. Fails when Sportarr lacks the Source's root folder, or
/// refuses the league or the event, but not when only the search does: Sportarr also finds the
/// event by itself, from its indexers' feeds, as it does for one to come.
pub(super) async fn find_or_add_event(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    event: &SportsEventToDownload,
) -> anyhow::Result<ServarrItemId> {
    let league = find_or_add_league(api, configuration, &event.league, &event.sport).await?;

    let new_event = NewEvent {
        external_id: event.id.to_string(),
        title: &event.title,
        sport: &league.sport,
        league_id: league.id,
        season: event.season.as_deref(),
        round: event.round.as_deref(),
        event_date: event.starts_at,
        monitored: true,
        quality_profile_id: configuration.quality_profile.id,
    };
    let added: AddedEvent = api
        .post("/events", &new_event)
        .await
        .context("failed to add the Sports Event to Sportarr")?;
    let (event_id, monitored_event) = match added {
        AddedEvent::New { id } => (id, None),
        AddedEvent::AlreadyListed { event } => {
            let listed: SportarrEvent = api
                .get_required("/events/{id}", &[&event.id.to_string()], &[])
                .await
                .context("failed to read the Sports Event that Sportarr lists")?;
            if listed.monitored || listed.has_file {
                return Ok(event.id);
            }
            (
                event.id,
                Some(monitor_event(api, configuration, event.id).await?),
            )
        }
    };
    tracing::event!(
        name: "sources.sportarr.event_wanted",
        Level::INFO,
        servarr.item_id = %event_id,
        "had Sportarr monitor a requested Sports Event",
    );

    if event.starts_at <= Timestamp::now()
        && let Err(error) = search_for_event(api, event_id, monitored_event).await
    {
        tracing::event!(
            name: "sources.sportarr.search_failed",
            Level::WARN,
            servarr.item_id = %event_id,
            exception.message = %format_args!("{error:#}"),
            "failed to have Sportarr search for a requested Sports Event, which it monitors",
        );
    }
    Ok(event_id)
}

/// Returns the league in Sportarr, after adding it in the Source's root folder and quality profile
/// when Sportarr doesn't have it.
///
/// Sportarr lists the events of a league it adds without monitoring them, so only the requested
/// ones download. It refuses a league it just got, such as for another request: the next try finds
/// it.
async fn find_or_add_league(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    league: &SportsLeague,
    sport: &str,
) -> anyhow::Result<SportarrLeague> {
    let leagues: Vec<SportarrLeague> = api
        .get_required_within("/leagues", &[], &[], LIBRARY_TIMEOUT)
        .await
        .context("failed to list the leagues of the Source's Sportarr")?;
    let found = leagues
        .into_iter()
        .find(|listed| listed.external_id.as_deref() == Some(league.id.as_str()));
    if let Some(found) = found {
        return Ok(found);
    }

    let root_folders: Vec<SportarrRootFolder> = api
        .get_required("/rootfolder", &[], &[])
        .await
        .context("failed to list the root folders of the Source's Sportarr")?;
    let root_folder = root_folders
        .iter()
        .find(|folder| folder.path.trim_end_matches('/') == configuration.root_folder())
        .context("Sportarr doesn't have the Source's root folder")?;

    let new_league = NewLeague {
        external_id: &league.id,
        name: &league.name,
        sport,
        root_folder_id: root_folder.id,
        quality_profile_id: configuration.quality_profile.id,
        monitored: true,
        monitor_type: "None",
        search_for_missing_events: true,
        enable_dvr: false,
    };
    let added: AddedLeague = api
        .post_within("/leagues", &new_league, ADD_LEAGUE_TIMEOUT)
        .await
        .context("failed to add the league of the Sports Event to Sportarr")?;
    let (AddedLeague::Monitored { id } | AddedLeague::Unmonitored { league_id: id }) = added;
    tracing::event!(
        name: "sources.sportarr.league_added",
        Level::INFO,
        servarr.item_id = id,
        "added the league of a requested Sports Event to Sportarr",
    );
    Ok(SportarrLeague {
        id,
        external_id: Some(league.id.clone()),
        sport: sport.to_owned(),
    })
}

/// Has Sportarr monitor the event with this ID, which it lists, in the Source's quality profile,
/// and returns the event, with the Parts it now monitors.
async fn monitor_event(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    event_id: ServarrItemId,
) -> anyhow::Result<SportarrEvent> {
    api.put(
        "/events/{id}",
        &[&event_id.to_string()],
        &json!({ "monitored": true, "qualityProfileId": configuration.quality_profile.id }),
    )
    .await
    .context("failed to have Sportarr monitor the Sports Event")
}

/// Has Sportarr search for each Part a request waits for that has no file, or for the whole event
/// when it has no Parts. Reads the event in Sportarr unless given one that Sportarr monitors.
///
/// Sportarr queues the searches and answers at once. When it doesn't split events into Parts, it
/// would run each Part's search for the whole event, so it only gets one.
async fn search_for_event(
    api: &ApiClient,
    event_id: ServarrItemId,
    monitored_event: Option<SportarrEvent>,
) -> anyhow::Result<()> {
    let settings: SportarrSettings = api
        .get_required("/config", &[], &[])
        .await
        .context("failed to read whether Sportarr splits events into Parts")?;
    if !settings.enable_multi_part_episodes {
        return queue_search(api, event_id, None).await;
    }

    let event = match monitored_event {
        Some(event) => event,
        None => api
            .get_required("/events/{id}", &[&event_id.to_string()], &[])
            .await
            .context("failed to read the Parts of the Sports Event in Sportarr")?,
    };
    let awaited_parts = event.awaited_parts();
    if awaited_parts.is_empty() {
        return queue_search(api, event_id, None).await;
    }
    for part in awaited_parts {
        if !event.has_part_file(part) {
            queue_search(api, event_id, Some(&part.part_name)).await?;
        }
    }
    Ok(())
}

/// Has Sportarr search for a Part of the event, or for the whole event without one.
async fn queue_search(
    api: &ApiClient,
    event_id: ServarrItemId,
    part: Option<&str>,
) -> anyhow::Result<()> {
    api.post::<IgnoredAny>("/search/queue", &NewSearch { event_id, part })
        .await
        .context("failed to have Sportarr search for the Sports Event")?;
    Ok(())
}

/// Returns what Sportarr shows of the events with these Sportarr IDs, as
/// `SportarrEvent::download_state` says, with their files that are the Source's. Leaves out the
/// events Sportarr no longer has.
///
/// It takes one call per event, and one for the download queue when an event waits for a file.
/// Sportarr reads its download client every 30 seconds, so it isn't asked to refresh.
pub(super) async fn check_downloads(
    api: &ApiClient,
    configuration: &CommonServarrConfiguration,
    event_ids: &[ServarrItemId],
) -> anyhow::Result<RequestedDownloads> {
    let mut events = Vec::with_capacity(event_ids.len());
    for event_id in event_ids {
        let event: Option<SportarrEvent> = api
            .get("/events/{id}", &[&event_id.to_string()], &[])
            .await
            .context("failed to read a Sports Event in Sportarr")?;
        events.extend(event);
    }

    let queue: Vec<QueueEntry> = if events.iter().all(|event| event.has_file) {
        Vec::new()
    } else {
        api.get_required("/queue", &[], &[])
            .await
            .context("failed to read Sportarr's download queue")?
    };

    let mut requested = RequestedDownloads::default();
    for event in events {
        if let Some(state) = event.download_state(&queue) {
            requested.states.insert(event.id, state);
        }
        requested
            .candidates
            .extend(event.into_candidates(configuration));
    }
    Ok(requested)
}

/// A Sports Event of a Sportarr library, from `GET /events` or `GET /events/{id}`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SportarrEvent {
    /// Sportarr's own ID of the event
    id: ServarrItemId,
    /// Its sportarr.net ID, such as `ev-369605`
    external_id: Option<String>,
    title: Option<String>,
    /// When it takes place, such as `2024-04-19T00:00:00Z`
    event_date: Option<String>,
    quality_profile_id: Option<i32>,
    #[serde(default)]
    monitored: bool,
    /// Whether Sportarr has the whole event, or every Part a request waits for
    #[serde(default)]
    has_file: bool,
    /// Its files on disk
    #[serde(default)]
    files: Vec<SportarrEventFile>,
    /// Its Parts, or None outside fighting sports. None is monitored while the event isn't
    part_statuses: Option<Vec<SportarrPart>>,
}

/// A Part of a fighting event, such as its Main Card.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SportarrPart {
    part_name: String,
    /// Such as 3 for a Main Card
    part_number: i32,
    monitored: bool,
}

/// A file that Sportarr downloaded for a Sports Event: the whole event, or one of its Parts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SportarrEventFile {
    /// Its path, as Sportarr sees it
    file_path: Option<String>,
    /// The number of the Part it holds, such as 3 for a UFC event's Main Card, or none when it
    /// holds the whole event
    part_number: Option<i32>,
    /// The name of that Part, such as Main Card
    part_name: Option<String>,
    /// Whether Sportarr hides it from media servers, in a hidden folder
    #[serde(default)]
    is_parked: bool,
}

impl SportarrEvent {
    /// Returns the Parts a request waits for: those Sportarr monitors, but the Post Show.
    fn awaited_parts(&self) -> Vec<&SportarrPart> {
        self.part_statuses
            .iter()
            .flatten()
            .filter(|part| part.monitored && !part.part_name.eq_ignore_ascii_case(POST_SHOW))
            .collect()
    }

    /// Returns whether Sportarr has the Part in a file of its own that it doesn't hide.
    fn has_part_file(&self, part: &SportarrPart) -> bool {
        self.files
            .iter()
            .any(|file| !file.is_parked && file.part_number == Some(part.part_number))
    }

    /// Returns the Download State of the event, with Sportarr's download queue: Downloaded once
    /// Sportarr says it has it, else from the Parts a request waits for, as
    /// `state_of_awaited_files` says. An event without such Parts counts as one file.
    fn download_state(&self, queue: &[QueueEntry]) -> Option<DownloadState> {
        if self.has_file {
            return Some(DownloadState::Downloaded);
        }

        let event_downloads = || queue.iter().filter(|entry| entry.event_id == self.id);
        let awaited_parts = self.awaited_parts();
        let awaited_files: Vec<AwaitedFile> = if awaited_parts.is_empty() {
            let furthest = event_downloads().filter_map(QueueEntry::download).max();
            vec![AwaitedFile::Missing(furthest)]
        } else {
            awaited_parts
                .into_iter()
                .map(|part| {
                    if self.has_part_file(part) {
                        return AwaitedFile::Present;
                    }
                    let furthest = event_downloads()
                        .filter(|entry| entry.brings(part))
                        .filter_map(QueueEntry::download)
                        .max();
                    AwaitedFile::Missing(furthest)
                })
                .collect()
        };
        download_queue::state_of_awaited_files(&awaited_files)
    }

    /// Returns the event's files as import candidates of the Source, each with the Part it holds,
    /// or none when the event is on another quality profile. It leaves out those Sportarr parks,
    /// and those it keeps outside the root folder, where WatchClub doesn't look.
    fn into_candidates(
        self,
        configuration: &CommonServarrConfiguration,
    ) -> Vec<ServarrImportCandidate> {
        if self.quality_profile_id != Some(configuration.quality_profile.id) {
            return Vec::new();
        }

        let Self {
            id,
            external_id,
            title,
            event_date,
            files,
            ..
        } = self;
        let sportarr_id = external_id.filter(|id| !id.is_empty()).map(SportarrId::new);
        // The date it starts with is enough for its year, whatever its time and zone
        let year = event_date
            .as_deref()
            .and_then(|date| date.get(..10)?.parse::<Date>().ok())
            .map(Date::year);

        files
            .into_iter()
            .filter(|file| !file.is_parked)
            .filter_map(|file| {
                let path = configuration.relative_path(file.file_path.as_deref()?)?;
                // Sportarr numbers the whole event 0, its "Full Event", when it numbers it at all
                let part =
                    file.part_number
                        .filter(|&number| number > 0)
                        .map(|number| PartIdentity {
                            number,
                            name: file.part_name.filter(|name| !name.trim().is_empty()),
                        });

                Some(ServarrImportCandidate {
                    item_id: id,
                    candidate: ImportCandidate {
                        path: path.to_owned(),
                        identity: MediaIdentity::SportsEvent(SportsEventIdentity {
                            sportarr_id: sportarr_id.clone(),
                            title: title.clone(),
                            year,
                            part,
                        }),
                    },
                })
            })
            .collect()
    }
}

/// An entry of Sportarr's download queue, from `GET /queue`: a download of a whole event, or of one
/// of its Parts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QueueEntry {
    /// Sportarr's ID of the event
    event_id: ServarrItemId,
    /// The number of Sportarr's status, such as 1 while it downloads
    status: i32,
    /// How much is done, from 0 to 100
    #[serde(default)]
    progress: f64,
    /// The name of the Part it downloads, or None or `Full Event` for the whole event
    part: Option<String>,
}

impl QueueEntry {
    /// Returns whether the download brings the Part, alone or with the whole event.
    fn brings(&self, part: &SportarrPart) -> bool {
        self.part.as_deref().is_none_or(|name| {
            name.eq_ignore_ascii_case(FULL_EVENT) || name.eq_ignore_ascii_case(&part.part_name)
        })
    }

    /// Returns the download the entry shows, or None once it's imported, or in a status WatchClub
    /// doesn't know.
    fn download(&self) -> Option<QueuedDownload> {
        match self.status {
            // Queued, downloading, paused, completed, importing, and waiting to be imported, which
            // goes on by itself, such as while an archive is extracted
            0..=3 | 6 | 8 => Some(QueuedDownload::going_on(self.progress)),
            // Failed, a warning of the download client, and a warning of the import
            4 | 5 | 9 => Some(QueuedDownload::Stuck),
            // 7, imported, or unknown
            _ => None,
        }
    }
}

/// A league of a Sportarr library, from `GET /leagues`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SportarrLeague {
    /// Sportarr's own ID of the league
    id: i32,
    /// Its sportarr.net ID, such as `lg-900001`
    external_id: Option<String>,
    sport: String,
}

/// A root folder of Sportarr, from `GET /rootfolder`.
#[derive(Debug, Deserialize)]
struct SportarrRootFolder {
    id: i32,
    path: String,
}

/// A setting of Sportarr, from `GET /config`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SportarrSettings {
    /// Whether it splits fighting events into Parts
    enable_multi_part_episodes: bool,
}

/// A league for Sportarr to add, as `POST /leagues` takes it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewLeague<'a> {
    external_id: &'a str,
    name: &'a str,
    sport: &'a str,
    root_folder_id: i32,
    quality_profile_id: i32,
    /// Whether Sportarr downloads the events it monitors
    monitored: bool,
    /// Which of its events Sportarr monitors by itself, such as `None`
    monitor_type: &'static str,
    /// Whether Sportarr searches again, every 6 hours, for the monitored events it misses
    search_for_missing_events: bool,
    /// Whether Sportarr can record its events from TV channels
    enable_dvr: bool,
}

/// Sportarr's answer to `POST /leagues`, of which only the league's ID matters.
#[derive(Debug, Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum AddedLeague {
    /// A league of a sport without teams
    Monitored { id: i32 },
    /// A league of a team sport, which Sportarr keeps unmonitored until it's given a team
    Unmonitored { league_id: i32 },
}

/// A Sports Event for Sportarr to add, as `POST /events` takes it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewEvent<'a> {
    external_id: String,
    title: &'a str,
    /// Its league's, as Sportarr names it
    sport: &'a str,
    league_id: i32,
    season: Option<&'a str>,
    round: Option<&'a str>,
    event_date: Timestamp,
    monitored: bool,
    quality_profile_id: i32,
}

/// Sportarr's answer to `POST /events`, of which only the event's ID matters.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum AddedEvent {
    /// Sportarr lists the event already, and changed nothing
    AlreadyListed {
        event: ListedEventId,
    },
    New {
        id: ServarrItemId,
    },
}

/// The event that Sportarr lists already.
#[derive(Debug, Deserialize)]
struct ListedEventId {
    id: ServarrItemId,
}

/// A search for Sportarr to queue, as `POST /search/queue` takes it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewSearch<'a> {
    event_id: ServarrItemId,
    /// The Part to search for, or None for the whole event
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<&'a str>,
}
