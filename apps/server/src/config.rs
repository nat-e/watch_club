//! The server's settings, which it reads from environment variables when it starts. The
//! OpenTelemetry SDK reads the rest of its standard variables itself, such as
//! `OTEL_EXPORTER_OTLP_ENDPOINT` and `OTEL_RESOURCE_ATTRIBUTES`.

use std::{env, path::PathBuf};

use anyhow::{Context, bail};
use secrecy::SecretString;
use sentry::types::Dsn;
use tracing_subscriber::EnvFilter;

use crate::utils::encryption::EncryptionKey;

/// The server's settings.
#[derive(Debug)]
pub struct Config {
    /// The URL of the Postgres database, from `DATABASE_URL`. It holds the database's password
    pub database_url: SecretString,
    /// The port the server listens on, from `PORT`
    pub port: u16,
    /// The Instance Name, from `INSTANCE_NAME`: `WatchClub` by default
    pub instance_name: String,
    /// The API Read Access Token the server calls TMDB with, from `TMDB_API_TOKEN`
    pub tmdb_api_token: SecretString,
    /// The API token the server calls Hardcover with, from `HARDCOVER_API_TOKEN`
    pub hardcover_api_token: SecretString,
    /// The key the server encrypts the secrets it stores with, from `ENCRYPTION_KEY`: the one built
    /// into WatchClub when it's unset
    pub encryption_key: EncryptionKey,
    /// The folder the segments of the streams being played go in, from `CACHE_DIR`: `watch_club`
    /// in the system's temporary folder when it's unset
    pub cache_dir: PathBuf,
    /// The settings of the server's logs, telemetry and error reports
    pub observability: ObservabilityConfig,
}

/// The settings of the server's logs, of its OpenTelemetry export, and of the Sentry reports.
#[derive(Debug)]
pub struct ObservabilityConfig {
    /// The logs the server writes, from `LOG_LEVEL`: `DEFAULT_LOG_LEVEL` when it's unset
    pub log_filter: EnvFilter,
    /// The format of the console's logs, from `LOG_FORMAT`: text by default
    pub log_format: LogFormat,
    /// The OpenTelemetry signals the server exports
    pub exports: Exports,
    /// The name the server reports its telemetry under, from `OTEL_SERVICE_NAME`: `watch_club` by
    /// default
    pub service_name: String,
    /// The Sentry project of the server's errors, from `SENTRY_DSN`
    pub sentry_dsn: Option<Dsn>,
    /// The Sentry DSN of the web app's errors, from `SENTRY_WEB_DSN`, as the host wrote it
    pub web_sentry_dsn: Option<String>,
    /// The Sentry DSN of the mobile apps' crashes and errors, from `SENTRY_MOBILE_DSN`, as the host
    /// wrote it
    pub mobile_sentry_dsn: Option<String>,
    /// The environment that the server's and the apps' Sentry reports name, from
    /// `SENTRY_ENVIRONMENT`: by default, Sentry's own, `production`, or `development` in debug builds
    pub sentry_environment: String,
}

/// The format of the console's logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Lines for people to read, from `LOG_FORMAT=text`
    Text,
    /// One JSON object per line, which log tools read without parsing rules, from `LOG_FORMAT=json`
    Json,
}

impl LogFormat {
    fn from_env() -> anyhow::Result<Self> {
        match optional_var("LOG_FORMAT").as_deref() {
            None | Some("text") => Ok(Self::Text),
            Some("json") => Ok(Self::Json),
            Some(other) => bail!("LOG_FORMAT must be text or json, not {other}"),
        }
    }
}

/// The OpenTelemetry signals the server exports: those whose `OTEL_{SIGNAL}_EXPORTER` is `otlp`,
/// unless `OTEL_SDK_DISABLED` is `true`. Unlike the standard, which defaults to `otlp`, a signal
/// stays off unless the host turns it on.
#[derive(Debug, Default, Clone, Copy)]
pub struct Exports {
    /// Whether the server exports traces
    pub traces: bool,
    /// Whether the server exports metrics
    pub metrics: bool,
    /// Whether the server exports logs
    pub logs: bool,
}

impl Config {
    /// Reads the settings from the environment variables, or fails on the first that's missing or
    /// invalid.
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            database_url: database_url()?,
            port: required_var("PORT")?
                .parse()
                .context("PORT isn't a port number")?,
            instance_name: instance_name()?,
            tmdb_api_token: required_var("TMDB_API_TOKEN")?.into(),
            hardcover_api_token: required_var("HARDCOVER_API_TOKEN")?.into(),
            encryption_key: encryption_key()?,
            cache_dir: cache_dir(),
            observability: ObservabilityConfig::from_env()?,
        })
    }
}

/// The logs the server writes when `LOG_LEVEL` is unset: `info`, without the notices Postgres sends
/// on every start, such as the one saying the table `_sqlx_migrations` already exists, and without
/// what `mkv-element` says of every element of a video it skips while reading its index.
const DEFAULT_LOG_LEVEL: &str = "info,sqlx::postgres::notice=warn,mkv_element=error";

impl ObservabilityConfig {
    fn from_env() -> anyhow::Result<Self> {
        let log_filter = EnvFilter::try_new(
            optional_var("LOG_LEVEL")
                .as_deref()
                .unwrap_or(DEFAULT_LOG_LEVEL),
        )
        .context("LOG_LEVEL isn't a log level")?;
        Ok(Self {
            log_filter,
            log_format: LogFormat::from_env()?,
            exports: Exports::from_env()?,
            service_name: optional_var("OTEL_SERVICE_NAME")
                .unwrap_or_else(|| "watch_club".to_owned()),
            sentry_dsn: optional_var("SENTRY_DSN")
                .map(|dsn| parse_dsn("SENTRY_DSN", &dsn))
                .transpose()?,
            web_sentry_dsn: app_dsn("SENTRY_WEB_DSN")?,
            mobile_sentry_dsn: app_dsn("SENTRY_MOBILE_DSN")?,
            sentry_environment: optional_var("SENTRY_ENVIRONMENT").unwrap_or_else(|| {
                let default = if cfg!(debug_assertions) {
                    "development"
                } else {
                    "production"
                };
                default.to_owned()
            }),
        })
    }
}

impl Exports {
    fn from_env() -> anyhow::Result<Self> {
        let disabled = optional_var("OTEL_SDK_DISABLED")
            .is_some_and(|disabled| disabled.eq_ignore_ascii_case("true"));
        if disabled {
            return Ok(Self::default());
        }
        Ok(Self {
            traces: exports("TRACES")?,
            metrics: exports("METRICS")?,
            logs: exports("LOGS")?,
        })
    }
}

/// The most characters an Instance Name has, so the texts that show it stay short.
const INSTANCE_NAME_MAX_LENGTH: usize = 30;

/// Returns the Instance Name the host chose in `INSTANCE_NAME`, or `WatchClub`.
fn instance_name() -> anyhow::Result<String> {
    let name = optional_var("INSTANCE_NAME").unwrap_or_else(|| "WatchClub".to_owned());
    if name.chars().count() > INSTANCE_NAME_MAX_LENGTH {
        bail!("INSTANCE_NAME can't be longer than {INSTANCE_NAME_MAX_LENGTH} characters");
    }
    Ok(name)
}

/// Reads the URL of the Postgres database from `DATABASE_URL`, for tools that only need the
/// database, which shouldn't need the server's other settings.
pub fn database_url() -> anyhow::Result<SecretString> {
    required_var("DATABASE_URL").map(SecretString::from)
}

/// Reads the key the server encrypts the secrets it stores with from `ENCRYPTION_KEY`, or returns
/// the one built into WatchClub when it's unset.
fn encryption_key() -> anyhow::Result<EncryptionKey> {
    match optional_var("ENCRYPTION_KEY") {
        Some(key) => EncryptionKey::from_base64(&key).context("ENCRYPTION_KEY isn't a key"),
        None => Ok(EncryptionKey::built_in()),
    }
}

/// Returns the folder the segments of the streams being played go in, from `CACHE_DIR`, or
/// `watch_club` in the system's temporary folder. The Docker image sets it to `/cache`, a volume.
fn cache_dir() -> PathBuf {
    optional_var("CACHE_DIR")
        .map_or_else(|| env::temp_dir().join("watch_club"), PathBuf::from)
}

/// Returns whether `OTEL_{signal}_EXPORTER` turns the signal on.
fn exports(signal: &str) -> anyhow::Result<bool> {
    let name = format!("OTEL_{signal}_EXPORTER");
    match optional_var(&name).as_deref() {
        None | Some("none") => Ok(false),
        Some("otlp") => Ok(true),
        Some(other) => bail!("{name} must be otlp or none, not {other}"),
    }
}

/// Returns the Sentry DSN that an app reports to, from the environment variable `name`, as the host
/// wrote it, once it reads as one.
fn app_dsn(name: &str) -> anyhow::Result<Option<String>> {
    let dsn = optional_var(name);
    if let Some(dsn) = &dsn {
        parse_dsn(name, dsn)?;
    }
    Ok(dsn)
}

/// Parses the Sentry DSN that the environment variable `name` holds.
fn parse_dsn(name: &str, dsn: &str) -> anyhow::Result<Dsn> {
    dsn.parse()
        .with_context(|| format!("{name} isn't a Sentry DSN"))
}

/// Returns the value of the environment variable `name`. An empty value counts as unset.
fn required_var(name: &str) -> anyhow::Result<String> {
    optional_var(name).with_context(|| format!("{name} isn't set"))
}

/// Returns the value of the environment variable `name`, or None when it's unset or empty.
fn optional_var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}
