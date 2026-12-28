//! The server's tests, in one crate so they compile and link once: the domain and the helpers
//! through their public functions, the API through requests to the app's router, and the settings
//! and the seed through their binaries.

#![expect(clippy::unwrap_used, reason = "a failed unwrap fails the test")]

mod api_client;
mod changes;
mod config;
mod db;
mod domain {
    mod accounts {
        mod app_sign_in_links;
        mod instance_administrator;
        mod instance_name;
        mod invitations;
        mod preferences;
        mod profile_pictures;
        mod sessions;
        mod users;
    }
    mod activity_feed;
    mod contents;
    mod conversations;
    mod library;
    mod playback;
    mod playback_sessions;
    mod playlists;
    mod problem_reports;
    mod requests;
    mod sources;
    mod watch_progress;
}
mod jobs;
mod migrations;
mod routes {
    mod activity_feed {
        mod list;
    }
    mod auth {
        mod login;
        mod login_token;
        mod logout;
    }
    mod health {
        mod get;
    }
    mod instance {
        mod create_administrator;
        mod get;
        mod rename;
    }
    mod invitations {
        mod check;
        mod create;
        mod delete;
        mod list;
        mod redeem;
        mod update;
    }
    mod kindles {
        mod connect;
        mod list;
        mod remove;
        mod send_book;
        mod update;
    }
    mod mail_server {
        mod get;
        mod set_up;
        mod turn_off;
    }
    mod app_sign_in {
        mod check;
        mod sign_in;
    }
    mod changes {
        mod stream;
    }
    mod contents {
        mod get;
        mod list_media;
    }
    mod conversations {
        mod conversation;
        mod recipients;
        mod recommend;
    }
    mod downloads {
        mod download;
        mod list;
    }
    mod errors;
    mod for_you {
        mod list;
    }
    mod library {
        mod browse;
        mod filter_choices;
        mod new_contents;
    }
    mod me {
        mod change_password;
        mod create_app_sign_in_link;
        mod get;
        mod profile_picture;
        mod update_preferences;
    }
    mod media_files {
        mod correct_audio_track;
        mod correct_text_track;
        mod list;
        mod match_media;
        mod remove;
    }
    mod play_state {
        mod get;
    }
    mod playback {
        mod list_versions;
        mod stream;
        mod thumbnails;
    }
    mod playback_sessions {
        mod cast;
        mod control_screen;
        mod get;
        mod list_watching_now;
        mod play;
    }
    mod password_reset {
        mod check;
        mod reset;
    }
    mod playlists {
        mod access;
        mod items;
        mod playlist;
    }
    mod problem_reports {
        mod archive;
        mod list;
        mod report;
    }
    mod profile_pictures {
        mod get;
        mod shown_with_users;
    }
    mod requests {
        mod list;
        mod request;
        mod stop_getting_notified;
        mod unseen;
    }
    mod screen {
        mod connect;
        mod open_media_file;
        mod record_position;
    }
    mod search {
        mod get;
    }
    mod sources {
        mod create;
        mod delete;
        mod list;
        mod queue_media_import;
        mod test_servarr_connection;
        mod update;
    }
    mod users {
        mod create_password_reset_link;
        mod delete;
        mod list;
    }
    mod watch_progress {
        mod continue_watching;
        mod get;
        mod list_watchers;
        mod mark;
    }
}
mod seed;
mod support;
mod utils {
    mod encryption;
    mod filesystem;
}
mod web;
