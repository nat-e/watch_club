//! Kindles: the Users' e-readers, which WatchClub sends the Library's Books to. Kindles only receive
//! files by email, at an address that Amazon gives each of them, and only from the senders that their
//! owner approved there. Amazon never tells whether a Book arrived.
//!
//! Only its User sees a Kindle: to the others, the Instance Administrator included, it doesn't exist.

use std::{
    fmt::{self, Display, Formatter},
    io::{self, ErrorKind},
    path::Path,
};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use tokio::{fs::File, io::AsyncReadExt};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    AppContext,
    db::Pool,
    domain::{
        accounts::users::UserId,
        library::media_files::{self, MediaFileId},
        mail_server::{self, Attachment, Email, EmailAddress, SendEmailError},
    },
    utils::filesystem::extension,
};

/// The domains of the addresses that Amazon gives Kindles
const KINDLE_DOMAINS: &[&str] = &["kindle.com", "free.kindle.com"];

/// The formats of the Library's ebooks that Amazon takes by email. It takes no other Kindle format
const KINDLE_FORMATS: &[&str] = &["epub", "pdf"];
/// The largest file that Amazon takes by email, in bytes
const MAX_FILE_SIZE: u64 = 50_000_000;

/// The unique ID of a Kindle. A `UUIDv7`, so IDs sort by when they were connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(transparent)]
pub struct KindleId(Uuid);

impl Display for KindleId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The email address of a Kindle, which ends in `@kindle.com` or `@free.kindle.com`. Without that
/// rule, any User could have WatchClub email files to anyone.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct KindleAddress(EmailAddress);

/// The text isn't the email address of a Kindle.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("it isn't the email address of a Kindle")]
pub struct InvalidKindleAddress;

impl KindleAddress {
    /// Trims the address and puts it in lowercase, then checks that it's a Kindle's.
    pub fn parse(text: &str) -> Result<Self, InvalidKindleAddress> {
        let address = EmailAddress::parse(text).map_err(|_| InvalidKindleAddress)?;
        if !KINDLE_DOMAINS.contains(&address.domain()) {
            return Err(InvalidKindleAddress);
        }
        Ok(Self(address))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// The name that tells a Kindle from the User's others: 1 to 30 characters, without the spaces
/// around it.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct KindleName(String);

/// The reason a text can't be the name of a Kindle.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParseKindleNameError {
    /// Nothing but spaces
    #[error("the name is empty")]
    Empty,
    #[error("the name is longer than {max} characters")]
    TooLong { max: usize },
}

impl KindleName {
    pub const MAX_LENGTH: usize = 30;

    /// Trims the name and checks its length.
    pub fn parse(name: &str) -> Result<Self, ParseKindleNameError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ParseKindleNameError::Empty);
        }
        if name.chars().count() > Self::MAX_LENGTH {
            return Err(ParseKindleNameError::TooLong {
                max: Self::MAX_LENGTH,
            });
        }
        Ok(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The name of a Kindle whose User gave none, which is the same in every language.
impl Default for KindleName {
    fn default() -> Self {
        Self("Kindle".to_owned())
    }
}

/// A Kindle that a User connected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kindle {
    pub id: KindleId,
    pub name: KindleName,
    pub address: KindleAddress,
}

/// The reason Amazon wouldn't take a file for a Kindle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum KindleRefusal {
    #[error("a Kindle only takes EPUB and PDF files")]
    UnsupportedFormat,
    #[error("the file is too large to email to a Kindle")]
    TooLarge,
}

/// The reason a Kindle wasn't connected.
#[derive(Debug, thiserror::Error)]
pub enum ConnectKindleError {
    #[error("the User already connected a Kindle with this address")]
    AlreadyConnected,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Kindle wasn't updated.
#[derive(Debug, thiserror::Error)]
pub enum UpdateKindleError {
    #[error("the User has no such Kindle")]
    NotFound,
    #[error("another Kindle of the User has this address")]
    AlreadyConnected,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Kindle wasn't removed.
#[derive(Debug, thiserror::Error)]
pub enum RemoveKindleError {
    #[error("the User has no such Kindle")]
    NotFound,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason a Book wasn't sent to a Kindle.
#[derive(Debug, thiserror::Error)]
pub enum SendBookError {
    #[error("the User has no such Kindle")]
    KindleNotFound,
    /// There's no such Media File, it holds nothing, or its file is gone from disk
    #[error("no such file in the Library")]
    NotInLibrary,
    #[error(transparent)]
    Refused(KindleRefusal),
    #[error("the Instance has no mail server")]
    MailServerNotSetUp,
    /// The logs say why
    #[error("the mail server failed to take the email")]
    MailServerFailed,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Returns the User's Kindles, oldest first.
#[tracing::instrument(skip_all)]
pub async fn list(db: &Pool, user_id: UserId) -> anyhow::Result<Vec<Kindle>> {
    sqlx::query_as!(
        Kindle,
        "SELECT id, name, address FROM kindles WHERE user_id = $1 ORDER BY id",
        user_id as UserId,
    )
    .with_operation("SELECT", "kindles")
    .fetch_all(db)
    .await
    .context("failed to list a User's Kindles")
}

/// Connects a Kindle to the User's account, and returns it.
#[tracing::instrument(skip_all)]
pub async fn connect(
    db: &Pool,
    user_id: UserId,
    name: KindleName,
    address: KindleAddress,
) -> Result<Kindle, ConnectKindleError> {
    let inserted = sqlx::query_scalar!(
        "INSERT INTO kindles (user_id, name, address) VALUES ($1, $2, $3) RETURNING id",
        user_id as UserId,
        &name as &KindleName,
        &address as &KindleAddress,
    )
    .with_operation("INSERT", "kindles")
    .fetch_one(db)
    .await;

    match inserted {
        Ok(id) => Ok(Kindle { id, name, address }),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
            Err(ConnectKindleError::AlreadyConnected)
        }
        Err(error) => Err(anyhow::Error::new(error)
            .context("failed to connect a Kindle")
            .into()),
    }
}

/// Gives the User's Kindle this name and address.
#[tracing::instrument(skip_all, fields(kindle.id = %kindle.id))]
pub async fn update(db: &Pool, user_id: UserId, kindle: &Kindle) -> Result<(), UpdateKindleError> {
    let updated = sqlx::query!(
        "UPDATE kindles SET name = $3, address = $4 WHERE id = $1 AND user_id = $2",
        kindle.id as KindleId,
        user_id as UserId,
        &kindle.name as &KindleName,
        &kindle.address as &KindleAddress,
    )
    .with_operation("UPDATE", "kindles")
    .execute(db)
    .await;

    match updated {
        Ok(updated) if updated.rows_affected() == 0 => Err(UpdateKindleError::NotFound),
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
            Err(UpdateKindleError::AlreadyConnected)
        }
        Err(error) => Err(anyhow::Error::new(error)
            .context("failed to update a Kindle")
            .into()),
    }
}

/// Removes the User's Kindle.
#[tracing::instrument(skip_all, fields(kindle.id = %id))]
pub async fn remove(db: &Pool, user_id: UserId, id: KindleId) -> Result<(), RemoveKindleError> {
    let removed = sqlx::query!(
        "DELETE FROM kindles WHERE id = $1 AND user_id = $2",
        id as KindleId,
        user_id as UserId,
    )
    .with_operation("DELETE", "kindles")
    .execute(db)
    .await
    .context("failed to remove a Kindle")?;

    if removed.rows_affected() == 0 {
        return Err(RemoveKindleError::NotFound);
    }
    Ok(())
}

/// Checks that Amazon takes a file of this format, such as `epub`, and size in bytes for a Kindle.
pub fn check_file(format: &str, size: u64) -> Result<(), KindleRefusal> {
    if !KINDLE_FORMATS.contains(&format) {
        return Err(KindleRefusal::UnsupportedFormat);
    }
    if size > MAX_FILE_SIZE {
        return Err(KindleRefusal::TooLarge);
    }
    Ok(())
}

/// Emails the ebook to the User's Kindle, as it is on disk, and returns once the mail server accepts
/// it.
#[tracing::instrument(skip_all, fields(kindle.id = %kindle_id, media_file.id = %media_file_id))]
pub async fn send_book(
    context: &AppContext,
    user_id: UserId,
    kindle_id: KindleId,
    media_file_id: MediaFileId,
) -> Result<(), SendBookError> {
    let db = &context.db;
    let KindleAddress(address) = find_address(db, user_id, kindle_id)
        .await?
        .ok_or(SendBookError::KindleNotFound)?;
    let mail_server = mail_server::find(db)
        .await?
        .ok_or(SendBookError::MailServerNotSetUp)?;
    let path = media_files::get_file_path(db, media_file_id)
        .await?
        .ok_or(SendBookError::NotInLibrary)?;

    let file_name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let bytes = read_book(&path, &file_name)
        .await
        .map_err(|error| match error.kind() {
            // Moved or deleted since the last import, or one of its folders is a file now
            ErrorKind::NotFound | ErrorKind::NotADirectory => SendBookError::NotInLibrary,
            _ => SendBookError::Internal(
                // Without its path, which stays out of the logs and Sentry
                anyhow::Error::new(error)
                    .context(format!("failed to read the Media File {media_file_id}")),
            ),
        })?
        .map_err(SendBookError::Refused)?;

    let email = Email {
        to: address,
        subject: file_name.clone(),
        attachment: Attachment { file_name, bytes },
    };
    mail_server
        .send(&context.encryption_key, email)
        .await
        .map_err(|error| match error {
            SendEmailError::TooLarge => SendBookError::Refused(KindleRefusal::TooLarge),
            SendEmailError::Failed => SendBookError::MailServerFailed,
        })
}

/// Returns the address of the User's Kindle, or None when they have no such Kindle.
async fn find_address(
    db: &Pool,
    user_id: UserId,
    id: KindleId,
) -> anyhow::Result<Option<KindleAddress>> {
    sqlx::query_scalar!(
        "SELECT address FROM kindles WHERE id = $1 AND user_id = $2",
        id as KindleId,
        user_id as UserId,
    )
    .with_operation("SELECT", "kindles")
    .fetch_optional(db)
    .await
    .context("failed to find a Kindle")
}

/// Returns the bytes of the file, unless `check_file` refuses it with the size it has on disk.
async fn read_book(path: &Path, file_name: &str) -> io::Result<Result<Vec<u8>, KindleRefusal>> {
    let mut file = File::open(path).await?;
    let size = file.metadata().await?.len();
    let format = extension(file_name).unwrap_or_default();
    if let Err(refusal) = check_file(&format, size) {
        return Ok(Err(refusal));
    }

    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).await?;
    Ok(Ok(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_addresses_of_kindles_only() {
        for (text, address) in [
            ("ada_4821@kindle.com", "ada_4821@kindle.com"),
            (" Ada@Free.Kindle.com ", "ada@free.kindle.com"),
        ] {
            assert_eq!(KindleAddress::parse(text).unwrap().as_str(), address);
        }

        for text in [
            "",
            "ada@example.com",
            "ada@kindle.com.example.com",
            "ada@notkindle.com",
            "ada@other.kindle.com",
            "ada@example.com@kindle.com",
            "Ada <ada@kindle.com>",
            "ada@example.com\n@kindle.com",
        ] {
            assert_eq!(
                KindleAddress::parse(text),
                Err(InvalidKindleAddress),
                "{text:?}"
            );
        }
    }

    #[test]
    fn takes_names_of_up_to_30_characters() {
        assert_eq!(KindleName::parse(" Ada's ").unwrap().as_str(), "Ada's");
        assert!(KindleName::parse(&"é".repeat(30)).is_ok());
        assert_eq!(KindleName::parse("  "), Err(ParseKindleNameError::Empty));
        assert_eq!(
            KindleName::parse(&"é".repeat(31)),
            Err(ParseKindleNameError::TooLong { max: 30 })
        );
    }

    #[test]
    fn takes_epub_and_pdf_files_of_up_to_50_megabytes() {
        assert_eq!(check_file("epub", 50_000_000), Ok(()));
        assert_eq!(check_file("pdf", 1), Ok(()));
        assert_eq!(check_file("epub", 50_000_001), Err(KindleRefusal::TooLarge));
        for format in ["azw", "azw3", "mobi", "mkv", ""] {
            assert_eq!(check_file(format, 1), Err(KindleRefusal::UnsupportedFormat));
        }
    }
}
