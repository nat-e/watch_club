//! Sportarr's own calls: the files of the Sports Events it downloaded.

use anyhow::Context;
use jiff::civil::Date;
use serde::Deserialize;
use tracing::Level;

use super::{CommonServarrConfiguration, LIBRARY_TIMEOUT, ServarrImportCandidate, ServarrItemId};
use crate::{
    api_client::ApiClient,
    domain::{
        contents::{
            matching::{MediaIdentity, PartIdentity, SportsEventIdentity},
            metadata::SportarrId,
        },
        library::media_files::ImportCandidate,
    },
};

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

    let candidates: Vec<_> = events
        .into_iter()
        .filter(|event| event.quality_profile_id == Some(configuration.quality_profile.id))
        .flat_map(|event| event.into_candidates(configuration))
        .collect();
    tracing::event!(
        name: "sources.sportarr.listed",
        Level::INFO,
        import.candidates = candidates.len(),
        "listed the files of the Source's Sportarr",
    );

    Ok(candidates)
}

/// A Sports Event of a Sportarr library, from `GET /api/events`.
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
    /// Its files on disk
    #[serde(default)]
    files: Vec<SportarrEventFile>,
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
    /// Returns the event's files as import candidates of the Source, each with the Part it holds.
    /// It leaves out those Sportarr parks, those it keeps outside the root folder, where WatchClub
    /// doesn't look, and those that aren't a video WatchClub imports, such as an MPEG-TS recording.
    fn into_candidates(
        self,
        configuration: &CommonServarrConfiguration,
    ) -> Vec<ServarrImportCandidate> {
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
                if !super::is_imported_video(path) {
                    return None;
                }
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
