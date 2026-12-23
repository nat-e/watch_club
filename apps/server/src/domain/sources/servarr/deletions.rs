//! Content deleted in its app, which Radarr, Sonarr and Chaptarr all answer 404 about, each on its
//! own route.

use anyhow::{Context, bail};
use serde::de::IgnoredAny;

use super::{ServarrAppKind, ServarrItemId, client::SystemStatus};
use crate::api_client::ApiClient;

/// Returns which of the items that the app said it doesn't have are indeed deleted, reading each
/// again at `item_route`, such as `/movie/{id}`. Makes no call when there are none.
///
/// Fails when the app itself doesn't answer: a reverse proxy can answer 404 to every call while the
/// app restarts, and WatchClub never undoes a deletion.
pub(super) async fn confirm_deleted_items(
    api: &ApiClient,
    app: ServarrAppKind,
    item_route: &'static str,
    missing_item_ids: &[ServarrItemId],
) -> anyhow::Result<Vec<ServarrItemId>> {
    if missing_item_ids.is_empty() {
        return Ok(Vec::new());
    }

    let answering_app: SystemStatus = api
        .get_required("/system/status", &[], &[])
        .await
        .with_context(|| format!("failed to check that {} runs", app.name()))?;
    if answering_app.app_name != app.name() {
        bail!(
            "{} answered, rather than {}",
            answering_app.app_name,
            app.name()
        );
    }

    let mut deleted_item_ids = Vec::with_capacity(missing_item_ids.len());
    for &item_id in missing_item_ids {
        let item: Option<IgnoredAny> = api
            .get(item_route, &[&item_id.to_string()], &[])
            .await
            .with_context(|| format!("failed to check that {} deleted a Content", app.name()))?;
        if item.is_none() {
            deleted_item_ids.push(item_id);
        }
    }
    Ok(deleted_item_ids)
}
