//! The web app, on every path outside the API, from the files that release builds embed.

use axum::{
    http::{
        StatusCode, Uri,
        header::{CACHE_CONTROL, CONTENT_TYPE},
    },
    response::{IntoResponse, Response},
};
use rust_embed::{EmbeddedFile, RustEmbed};

#[derive(RustEmbed)]
#[folder = "../web/dist"]
// The web app's dev server serves it during development, so the server builds without it
#[allow_missing = true]
struct Files;

/// The TV's code, `apps/web/src/tv`. WatchClub's receiver page loads it at this path from every
/// Instance, so its name can't change with its content
const TV_CODE_PATH: &str = "assets/js/tv.js";

/// Returns the web app's file at the URI's path, or else its page, which shows the right screen
/// for the path itself.
pub(crate) async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if let Some(file) = Files::get(path) {
        return respond(path, file);
    }
    match Files::get("index.html") {
        Some(page) => respond("index.html", page),
        None => (
            StatusCode::NOT_FOUND,
            "The web app isn't built: open the dev server instead, or run `pnpm build`",
        )
            .into_response(),
    }
}

fn respond(path: &str, file: EmbeddedFile) -> Response {
    let headers = [
        (CONTENT_TYPE, file.metadata.mimetype()),
        (CACHE_CONTROL, cache_control(path)),
    ];
    (headers, file.data).into_response()
}

/// Returns how long browsers and TVs keep the file. Vite names those in `assets/` after their
/// content, so they never change, except for the TV's code.
fn cache_control(path: &str) -> &'static str {
    if path.starts_with("assets/") && path != TV_CODE_PATH {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_files_named_after_their_content() {
        assert!(cache_control("assets/index-B2x9.js").contains("immutable"));
        assert_eq!(cache_control("assets/js/tv.js"), "no-cache");
        assert_eq!(cache_control("index.html"), "no-cache");
    }
}
