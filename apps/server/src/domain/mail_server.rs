//! The mail server: the host's own, which the Instance Administrator sets up, and which WatchClub
//! sends its emails through. There's none until then.
//!
//! It's the only module that knows SMTP. A mail server's reply can quote email addresses, so its text
//! never leaves this module: the logs only get the kind of a failure and the reply's code.

use std::{num::NonZeroU16, ops::RangeInclusive, time::Duration};

use anyhow::Context;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Attachment as AttachmentPart, Mailbox, MultiPart},
    transport::smtp::{
        self,
        authentication::Credentials as SmtpCredentials,
        client::{Tls, TlsParameters},
    },
};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sqlx_otel::QueryAnnotateExt;
use tokio::time;
use tracing::Level;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{AppContext, db::Pool, utils::encryption::EncryptedSecret};

/// The longest that sending an email takes, with a large attachment over a slow connection
const SEND_TIMEOUT: Duration = Duration::from_mins(5);
/// The longest that checking the mail server takes, while the Instance Administrator waits
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
/// The longest wait for one IP address of the mail server, which leaves time for its other ones, such
/// as when the host has no IPv6
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The replies that refuse a username and password: RFC 4954 keeps the codes in 53x for signing in
const SIGN_IN_REFUSED_CODES: RangeInclusive<u16> = 530..=539;
/// The reply to an email larger than the mail server takes
const TOO_LARGE_CODE: u16 = 552;

/// A bare email address, in lowercase, without a display name or quotes.
// Read from the database unchecked: only `parse` makes the addresses it stores
#[derive(Clone, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct EmailAddress(String);

/// The text isn't a bare email address.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("it isn't an email address")]
pub struct InvalidEmailAddress;

impl EmailAddress {
    /// Trims the address and puts it in lowercase, then checks that it's one.
    pub fn parse(text: &str) -> Result<Self, InvalidEmailAddress> {
        let address = text.trim().to_lowercase();
        // Quotes would let spaces and nearly any character in
        if address.contains('"') || address.parse::<lettre::Address>().is_err() {
            return Err(InvalidEmailAddress);
        }
        Ok(Self(address))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns what follows the `@`, such as `kindle.com`.
    pub fn domain(&self) -> &str {
        self.0.rsplit_once('@').map_or("", |(_, domain)| domain)
    }

    /// Returns the address as an email's header has it.
    fn to_mailbox(&self) -> Mailbox {
        let address = self.0.parse().expect("`parse` checked the address");
        Mailbox::new(None, address)
    }
}

/// The host name or IP address of the mail server, such as `smtp.example.com`, without the spaces
/// around it.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct MailHost(String);

/// The text can't be the mail server's host, as it's nothing but spaces.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("the host is empty")]
pub struct EmptyMailHost;

impl MailHost {
    /// Trims the host and checks that something is left. Only connecting tells whether it exists.
    pub fn parse(text: &str) -> Result<Self, EmptyMailHost> {
        let host = text.trim();
        if host.is_empty() {
            return Err(EmptyMailHost);
        }
        Ok(Self(host.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How the connection to the mail server is encrypted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "mail_security", rename_all = "lowercase")]
pub enum MailSecurity {
    /// From its start, usually on port 465
    Tls,
    /// Once it's open, usually on port 587
    StartTls,
    /// Never, such as for a mail server on the host's own network
    None,
}

/// The settings of the host's mail server, without its password.
#[derive(Clone, Debug)]
pub struct MailServer {
    /// The address the emails come from
    pub sender_address: EmailAddress,
    pub host: MailHost,
    pub port: NonZeroU16,
    pub security: MailSecurity,
    /// None when it takes emails without signing in
    pub username: Option<String>,
}

/// The settings that the Instance Administrator enters for the mail server.
#[derive(Clone, Debug)]
pub struct MailServerSettings {
    /// The address the emails come from
    pub sender_address: EmailAddress,
    pub host: MailHost,
    pub port: NonZeroU16,
    pub security: MailSecurity,
    /// None when it takes emails without signing in
    pub credentials: Option<EnteredCredentials>,
}

/// The username and password that the Instance Administrator enters for the mail server.
#[derive(Clone, Debug)]
pub struct EnteredCredentials {
    pub username: String,
    /// None for the saved one
    pub password: Option<SecretString>,
}

/// Sends emails through the host's mail server, whose password never leaves it.
#[derive(Debug)]
pub struct Mailer {
    sender_address: EmailAddress,
    host: MailHost,
    port: NonZeroU16,
    security: MailSecurity,
    credentials: Option<Credentials>,
}

/// The username and password that WatchClub signs in to the mail server with.
#[derive(Debug)]
struct Credentials {
    username: String,
    password: SecretString,
}

/// An email that only carries a file, without a text.
pub struct Email {
    pub to: EmailAddress,
    pub subject: String,
    pub attachment: Attachment,
}

/// A file that an email carries, whose type is the one of its extension.
pub struct Attachment {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// The reason the mail server's settings weren't saved.
#[derive(Debug, thiserror::Error)]
pub enum SetUpMailServerError {
    /// The settings have a username without a password, and none is saved
    #[error("the mail server's password is missing")]
    PasswordRequired,
    /// Nothing answers at the host and port, or not as a mail server with this security does
    #[error("the connection to the mail server failed")]
    ConnectionFailed,
    /// The mail server refuses the username and password, or WatchClub can't decrypt the saved
    /// password
    #[error("the mail server refused the username and password")]
    CredentialsRefused,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The reason an email wasn't sent.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SendEmailError {
    #[error("the email is larger than the mail server takes")]
    TooLarge,
    /// The logs say why
    #[error("the mail server failed to take the email")]
    Failed,
}

/// Returns the mail server's settings, or None until the Instance Administrator sets it up.
#[tracing::instrument(skip_all)]
pub async fn get(db: &Pool) -> anyhow::Result<Option<MailServer>> {
    let row =
        sqlx::query!("SELECT sender_address, host, port, security, username FROM mail_server")
            .with_operation("SELECT", "mail_server")
            .fetch_optional(db)
            .await
            .context("failed to find the mail server")?;

    Ok(row.map(|row| MailServer {
        sender_address: row.sender_address,
        host: row.host,
        port: read_port(row.port),
        security: row.security,
        username: row.username,
    }))
}

/// Returns what sends emails through the mail server, or None until the Instance Administrator sets
/// it up. Fails when another key encrypted its password, such as before the host changed
/// `ENCRYPTION_KEY`.
#[tracing::instrument(skip_all)]
pub async fn get_mailer(context: &AppContext) -> anyhow::Result<Option<Mailer>> {
    let row = sqlx::query!(
        "SELECT sender_address, host, port, security, username, password_encrypted FROM mail_server"
    )
    .with_operation("SELECT", "mail_server")
    .fetch_optional(&context.db)
    .await
    .context("failed to find the mail server to send with")?;
    let Some(row) = row else {
        return Ok(None);
    };

    let credentials = match row.username.zip(row.password_encrypted) {
        None => None,
        Some((username, password)) => {
            let password = context.encryption_key.decrypt(&password).context(
                "failed to decrypt the mail server's password, which has to be entered again",
            )?;
            Some(Credentials { username, password })
        }
    };
    Ok(Some(Mailer {
        sender_address: row.sender_address,
        host: row.host,
        port: read_port(row.port),
        security: row.security,
        credentials,
    }))
}

/// Returns the mail server's port, from its column.
fn read_port(port: i32) -> NonZeroU16 {
    u16::try_from(port)
        .ok()
        .and_then(NonZeroU16::new)
        .expect("the table's check keeps the port between 1 and 65535")
}

/// Connects to the mail server and signs in, then saves its settings, in place of the last ones.
#[tracing::instrument(skip_all)]
pub async fn set_up(
    context: &AppContext,
    settings: MailServerSettings,
) -> Result<(), SetUpMailServerError> {
    let credentials = match settings.credentials {
        None => None,
        Some(EnteredCredentials { username, password }) => {
            let password = match password {
                Some(password) => password,
                None => saved_password(context).await?,
            };
            Some(Credentials { username, password })
        }
    };
    let mailer = Mailer {
        sender_address: settings.sender_address,
        host: settings.host,
        port: settings.port,
        security: settings.security,
        credentials,
    };

    mailer.check().await?;
    save(context, &mailer).await?;
    Ok(())
}

/// Returns the saved password, for settings entered without one. Refuses it when another key encrypted
/// it, such as before the host changed `ENCRYPTION_KEY`: the Instance Administrator enters it again.
async fn saved_password(context: &AppContext) -> Result<SecretString, SetUpMailServerError> {
    let encrypted = sqlx::query_scalar!("SELECT password_encrypted FROM mail_server")
        .with_operation("SELECT", "mail_server")
        .fetch_optional(&context.db)
        .await
        .context("failed to find the mail server's password")?
        .flatten()
        .ok_or(SetUpMailServerError::PasswordRequired)?;

    context.encryption_key.decrypt(&encrypted).map_err(|error| {
        tracing::event!(
            name: "mail_server.password.unreadable",
            Level::WARN,
            exception.message = %error,
            "failed to decrypt the mail server's password",
        );
        SetUpMailServerError::CredentialsRefused
    })
}

/// Saves the mail server that the mailer sends through, in place of the last one.
async fn save(context: &AppContext, mailer: &Mailer) -> anyhow::Result<()> {
    let credentials = mailer.credentials.as_ref();
    let password_encrypted =
        credentials.map(|credentials| context.encryption_key.encrypt(&credentials.password));
    sqlx::query!(
        r#"
        INSERT INTO mail_server (
            sender_address, host, port, security, username, password_encrypted
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (is_singleton) DO UPDATE
        SET sender_address = excluded.sender_address, host = excluded.host, port = excluded.port,
            security = excluded.security, username = excluded.username,
            password_encrypted = excluded.password_encrypted
        "#,
        &mailer.sender_address as &EmailAddress,
        &mailer.host as &MailHost,
        i32::from(mailer.port.get()),
        mailer.security,
        credentials.map(|credentials| credentials.username.as_str()),
        password_encrypted as Option<EncryptedSecret>,
    )
    .with_operation("INSERT", "mail_server")
    .execute(&context.db)
    .await
    .context("failed to save the mail server")?;
    Ok(())
}

/// Forgets the mail server, so that WatchClub sends no more emails.
#[tracing::instrument(skip_all)]
pub async fn turn_off(db: &Pool) -> anyhow::Result<()> {
    sqlx::query!("DELETE FROM mail_server")
        .with_operation("DELETE", "mail_server")
        .execute(db)
        .await
        .context("failed to delete the mail server")?;
    Ok(())
}

impl Mailer {
    /// Sends the email, and returns once the mail server accepts it. It doesn't tell whether the email
    /// then reaches its recipient.
    #[tracing::instrument(skip_all)]
    pub async fn send(&self, email: Email) -> Result<(), SendEmailError> {
        let message = email.into_message(&self.sender_address);
        let sending = async {
            self.transport()?.send(message).await?;
            Ok(())
        };

        exchange(SEND_TIMEOUT, sending)
            .await
            .map_err(|failure| match failure.reply_code() {
                Some(TOO_LARGE_CODE) => SendEmailError::TooLarge,
                _ => SendEmailError::Failed,
            })
    }

    /// Connects to the mail server and signs in, without sending anything.
    #[tracing::instrument(skip_all)]
    async fn check(&self) -> Result<(), SetUpMailServerError> {
        let checking = async { Ok(self.transport()?.test_connection().await?) };

        match exchange(CHECK_TIMEOUT, checking).await {
            Ok(true) => Ok(()),
            Err(failure) if failure.refuses_credentials() => {
                Err(SetUpMailServerError::CredentialsRefused)
            }
            Ok(false) | Err(_) => Err(SetUpMailServerError::ConnectionFailed),
        }
    }

    /// Returns what connects to the mail server and signs in, for each email.
    fn transport(&self) -> Result<AsyncSmtpTransport<Tokio1Executor>, smtp::Error> {
        let host = self.host.as_str();
        let tls = match self.security {
            MailSecurity::Tls => Tls::Wrapper(TlsParameters::new(host.to_owned())?),
            MailSecurity::StartTls => Tls::Required(TlsParameters::new(host.to_owned())?),
            MailSecurity::None => Tls::None,
        };
        // Lettre calls it dangerous as it's unencrypted until `tls` says otherwise
        let mut transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
            .port(self.port.get())
            .tls(tls)
            .timeout(Some(CONNECT_TIMEOUT));

        if let Some(Credentials { username, password }) = &self.credentials {
            transport = transport.credentials(SmtpCredentials::new(
                username.clone(),
                password.expose_secret().to_owned(),
            ));
        }
        Ok(transport.build())
    }
}

/// Waits for an exchange with the mail server, for `limit` at most, as Lettre's own timeout only
/// limits the connection. Logs why it failed.
async fn exchange<T>(
    limit: Duration,
    exchange: impl Future<Output = Result<T, ExchangeFailure>>,
) -> Result<T, ExchangeFailure> {
    let result = time::timeout(limit, exchange)
        .await
        .unwrap_or(Err(ExchangeFailure::TimedOut));

    if let Err(failure) = &result {
        tracing::event!(
            name: "mail_server.exchange.failed",
            Level::WARN,
            error.type = failure.kind(),
            smtp.reply.code = failure.reply_code(),
            "the mail server failed",
        );
    }
    result
}

/// The reason an exchange with the mail server failed. It has no `Debug` or `Display`, as Lettre's
/// error has the mail server's reply, which can quote email addresses.
enum ExchangeFailure {
    TimedOut,
    Smtp(smtp::Error),
}

impl ExchangeFailure {
    /// Returns the kind of failure, for the logs.
    fn kind(&self) -> &'static str {
        match self {
            Self::TimedOut => "timeout",
            Self::Smtp(error) if error.is_timeout() => "timeout",
            Self::Smtp(error) if error.status().is_some() => "refused",
            Self::Smtp(error) if error.is_response() => "invalid_reply",
            // Such as when it has no STARTTLS, or no way to sign in that WatchClub knows
            Self::Smtp(error) if error.is_client() => "unsupported",
            Self::Smtp(error) if error.is_tls() => "tls",
            Self::Smtp(_) => "connection",
        }
    }

    /// Returns the code of the mail server's reply, such as 535, or None when it didn't refuse.
    fn reply_code(&self) -> Option<u16> {
        match self {
            Self::Smtp(error) => error.status().map(u16::from),
            Self::TimedOut => None,
        }
    }

    /// Returns whether another username or password could fix it.
    fn refuses_credentials(&self) -> bool {
        self.reply_code()
            .is_some_and(|code| SIGN_IN_REFUSED_CODES.contains(&code))
    }
}

impl From<smtp::Error> for ExchangeFailure {
    fn from(error: smtp::Error) -> Self {
        Self::Smtp(error)
    }
}

impl Email {
    /// Returns the email as the mail server takes it.
    fn into_message(self, sender_address: &EmailAddress) -> Message {
        let Attachment { file_name, bytes } = self.attachment;
        let content_type = mime_guess::from_path(&file_name).first_or_octet_stream();
        let attachment = AttachmentPart::new(file_name).body(bytes, content_type.into());
        // Lettre would put the name of the host's machine in it
        let message_id = format!("<{}@{}>", Uuid::new_v4(), sender_address.domain());

        Message::builder()
            .from(sender_address.to_mailbox())
            .to(self.to.to_mailbox())
            .subject(self.subject)
            .message_id(Some(message_id))
            .multipart(MultiPart::mixed().singlepart(attachment))
            .expect("the email has a sender and a recipient")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_an_address_and_puts_it_in_lowercase() {
        let address = EmailAddress::parse(" Books@WatchClub.Example\n").unwrap();

        assert_eq!(address.as_str(), "books@watchclub.example");
        assert_eq!(address.domain(), "watchclub.example");
    }

    #[test]
    fn refuses_what_is_not_a_bare_address() {
        for text in [
            "",
            "books",
            "@watchclub.example",
            "books@",
            "Books <books@watchclub.example>",
            "<books@watchclub.example>",
            "\"books\"@watchclub.example",
            "\"a b\"@watchclub.example",
            "a b@watchclub.example",
            "books@watchclub.example, ada@watchclub.example",
            "books@watchclub.example\r\nBcc: ada@watchclub.example",
            "books\n@watchclub.example",
            "books\0@watchclub.example",
        ] {
            assert_eq!(
                EmailAddress::parse(text),
                Err(InvalidEmailAddress),
                "{text:?}"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_on_a_mail_server_that_never_answers() {
        let result = exchange::<()>(SEND_TIMEOUT, std::future::pending()).await;

        assert!(matches!(result, Err(ExchangeFailure::TimedOut)));
    }

    #[test]
    fn keeps_a_strange_file_name_inside_its_headers() {
        let name = "Adélie; \"a\"\r\nBcc: ada@watchclub.example\r\n.epub";
        let email = Email {
            to: EmailAddress::parse("ada@kindle.com").unwrap(),
            subject: name.to_owned(),
            attachment: Attachment {
                file_name: name.to_owned(),
                bytes: b"book".to_vec(),
            },
        };

        let sender_address = EmailAddress::parse("books@watchclub.example").unwrap();
        let message = email.into_message(&sender_address);

        assert_eq!(message.envelope().to().len(), 1);
        let text = String::from_utf8(message.formatted()).unwrap();
        assert!(!text.lines().any(|line| line.starts_with("Bcc")), "{text}");
        assert!(text.contains("application/epub+zip"), "{text}");
    }
}
