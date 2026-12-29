use std::{
    fs,
    io::Write,
    sync::{Arc, Mutex},
};

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use tempfile::TempDir;
use tracing::{Dispatch, instrument::WithSubscriber, subscriber::NoSubscriber};
use tracing_subscriber::fmt::format::FmtSpan;
use watch_club::{
    AppContext,
    db::Pool,
    domain::{
        contents::{ContentType, MediaId, MediaType},
        library::media_files::MediaFileId,
        sources::{self, SourceId},
    },
    utils::filesystem::AbsoluteFolder,
};
use watch_club_test_macros::database_test;

use crate::support::{self, Client, FakeMailServer, Response};

/// What the ebooks hold. It isn't text, so that it only arrives whole if nothing changes its bytes
const EBOOK_BYTES: &[u8] = b"PK\x03\x04\r\n.\r\n\n\0\xff\xfe a book";

/// An Instance with a mail server and a folder of Books on disk, whose signed-in User has a Kindle.
struct Instance {
    db: Pool,
    mail_server: FakeMailServer,
    browser: Client,
    kindle_id: String,
    books: TempDir,
    source_id: SourceId,
    media_id: MediaId,
}

impl Instance {
    async fn start(db: PgPool) -> Self {
        let db = watch_club::db::instrument(db);
        let context = support::app_context(&db).await;
        let mail_server = FakeMailServer::start().await;
        support::set_up_mail_server(&db, &mail_server).await;
        let books = TempDir::new().unwrap();
        let folder = AbsoluteFolder::parse(books.path().to_str().unwrap())
            .await
            .unwrap();
        let source = sources::filesystem::create(&context, MediaType::Ebook, folder)
            .await
            .unwrap();
        let book =
            support::create_content(&db, ContentType::Book, "9000102", "Example Book", None).await;
        let mut browser = support::user_browser(&db, "ada").await;
        Self {
            kindle_id: support::connect_kindle(&mut browser, "ada@kindle.com").await,
            media_id: support::media_ids(&db, book).await[0],
            source_id: source.id(),
            db,
            mail_server,
            browser,
            books,
        }
    }

    /// Writes an ebook of the Book, which the Library has under this name.
    async fn add_ebook(&self, name: &str) -> MediaFileId {
        fs::write(self.books.path().join(name), EBOOK_BYTES).unwrap();
        let media_file_id = support::create_ebook_file(&self.db, self.source_id, name).await;
        support::hold_part(&self.db, media_file_id, self.media_id, 1).await;
        media_file_id
    }

    /// Has the User send the file to their Kindle.
    async fn send(&mut self, media_file_id: MediaFileId) -> Response {
        let uri = books_uri(&self.kindle_id);
        self.browser
            .post(&uri, json!({ "media_file_id": media_file_id }))
            .await
    }
}

fn books_uri(kindle_id: &str) -> String {
    format!("/api/me/kindles/{kindle_id}/books")
}

#[database_test]
async fn emails_the_file_as_it_is_to_that_kindle_only(db: PgPool) {
    let mut instance = Instance::start(db).await;
    support::connect_kindle(&mut instance.browser, "ada_2@kindle.com").await;
    let epub = instance.add_ebook("Example Book.EPUB").await;
    let pdf = instance.add_ebook("Example Book.pdf").await;

    let sent = instance.send(epub).await;
    instance.send(pdf).await;

    assert_eq!(sent.status, StatusCode::NO_CONTENT, "{sent:?}");
    let emails = instance.mail_server.emails();
    let [epub_email, pdf_email] = emails.as_slice() else {
        panic!("{emails:?}");
    };
    assert_eq!(epub_email.sender, "MAIL FROM:<books@watchclub.example>");
    assert_eq!(epub_email.recipients, ["RCPT TO:<ada@kindle.com>"]);
    assert_eq!(epub_email.attached_bytes(), EBOOK_BYTES);
    for line in [
        "From: books@watchclub.example",
        "To: ada@kindle.com",
        "Subject: Example Book.EPUB",
        "Content-Type: application/epub+zip",
        "Content-Disposition: attachment; filename=\"Example Book.EPUB\"",
    ] {
        assert!(
            epub_email.text.lines().any(|each| each == line),
            "no {line} in {}",
            epub_email.text
        );
    }
    assert!(pdf_email.text.contains("Content-Type: application/pdf\r\n"));
}

#[database_test]
async fn refuses_files_that_kindles_do_not_take(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let azw3 = instance.add_ebook("Example Book.azw3").await;
    let large = instance.add_ebook("Example Book.epub").await;
    // Larger on disk than the Library knows
    let file = fs::File::create(instance.books.path().join("Example Book.epub")).unwrap();
    file.set_len(50_000_001).unwrap();

    for (media_file_id, code) in [(azw3, "unsupported_format"), (large, "too_large")] {
        let refused = instance.send(media_file_id).await;

        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{refused:?}"
        );
        assert_eq!(refused.body["code"], code);
    }
    assert!(instance.mail_server.emails().is_empty());
}

#[database_test]
async fn does_not_find_a_file_that_is_gone(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let deleted = instance.add_ebook("Example Book.epub").await;
    fs::remove_file(instance.books.path().join("Example Book.epub")).unwrap();
    let unmatched =
        support::create_ebook_file(&instance.db, instance.source_id, "Unmatched.epub").await;

    for media_file_id in [deleted, unmatched] {
        let refused = instance.send(media_file_id).await;

        assert_eq!(refused.status, StatusCode::NOT_FOUND, "{refused:?}");
        assert_eq!(refused.body["code"], "not_in_library");
    }
}

#[database_test]
async fn does_not_find_another_users_kindle(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let epub = instance.add_ebook("Example Book.epub").await;
    instance.browser = support::user_browser(&instance.db, "bob").await;

    let refused = instance.send(epub).await;

    assert_eq!(refused.status, StatusCode::NOT_FOUND, "{refused:?}");
    assert_eq!(refused.body["code"], "kindle_not_found");
    assert!(instance.mail_server.emails().is_empty());
}

#[database_test]
async fn needs_a_mail_server(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let epub = instance.add_ebook("Example Book.epub").await;
    sqlx::query!("DELETE FROM mail_server")
        .execute(&instance.db)
        .await
        .unwrap();

    let refused = instance.send(epub).await;

    assert_eq!(refused.status, StatusCode::CONFLICT, "{refused:?}");
    assert_eq!(refused.body["code"], "mail_server_not_set_up");
}

#[database_test]
async fn says_when_the_mail_server_refuses_the_email(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let epub = instance.add_ebook("Example Book.epub").await;

    instance.mail_server.refuse_emails("552 5.3.4 Too big");
    let too_large = instance.send(epub).await;
    instance.mail_server.refuse_emails("451 4.3.0 Try later");
    let failed = instance.send(epub).await;

    assert_eq!(too_large.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(too_large.body["code"], "too_large");
    assert_eq!(failed.status, StatusCode::BAD_GATEWAY, "{failed:?}");
    assert_eq!(failed.body["code"], "mail_server_failed");
}

#[database_test]
async fn fails_when_another_key_encrypted_the_password(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let epub = instance.add_ebook("Example Book.epub").await;
    instance.browser = Client::with_context(AppContext {
        encryption_key: support::another_encryption_key(),
        ..support::app_context(&instance.db).await
    });
    let user = json!({ "username": "ada", "password": support::PASSWORD });
    instance.browser.post("/api/auth/login", user).await;

    let failed = instance.send(epub).await;

    assert_eq!(
        failed.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{failed:?}"
    );
    assert!(instance.mail_server.emails().is_empty());
}

/// Collects what the server logs.
#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[database_test]
async fn logs_neither_addresses_nor_file_names(db: PgPool) {
    let mut instance = Instance::start(db).await;
    let epub = instance.add_ebook("Example Book.epub").await;
    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_span_events(FmtSpan::CLOSE)
        .with_writer(move || writer.clone())
        .finish();
    // TODO: Remove it once https://github.com/tokio-rs/tracing/issues/3611 is fixed. While there's a
    // single subscriber, a test on another thread that logs the failure first, without one, turns that
    // log off for the whole process
    let _silent_subscriber = Dispatch::new(NoSubscriber::new());
    instance
        .mail_server
        .refuse_emails("550 5.1.1 <ada@kindle.com> refuses Example Book.epub");

    async {
        instance.send(epub).await;
    }
    .with_subscriber(subscriber)
    .await;

    let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    let failure = logs
        .lines()
        .find(|line| line.contains("the mail server failed"))
        .unwrap();
    assert!(failure.contains("550"), "{failure}");
    for private_text in ["ada@", "kindle.com", "books@", "Example Book"] {
        let leak = logs.lines().find(|line| line.contains(private_text));
        assert_eq!(leak, None);
    }
}
