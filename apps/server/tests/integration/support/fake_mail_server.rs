//! A fake mail server, which speaks enough SMTP to take the emails that WatchClub sends, without
//! encryption.

use std::{
    num::NonZeroU16,
    sync::{Arc, Mutex},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tokio::{
    io::{self, AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
use watch_club::domain::mail_server::{
    EmailAddress, EnteredCredentials, MailHost, MailSecurity, MailServerSettings,
};

/// The address that the emails come from
pub const SENDER_ADDRESS: &str = "books@watchclub.example";
/// The username and password that the mail server takes
pub const USERNAME: &str = "books";
pub const MAIL_PASSWORD: &str = "app-passw0rd";

/// A mail server that signs `USERNAME` in with `MAIL_PASSWORD`, and keeps the emails it takes.
pub struct FakeMailServer {
    port: u16,
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    emails: Vec<ReceivedEmail>,
    /// What it answers to an email, instead of taking it
    refusal: Option<String>,
}

/// An email that the mail server took.
#[derive(Clone, Debug, Default)]
pub struct ReceivedEmail {
    /// The commands that name the sender and the recipient, such as `MAIL FROM:<ada@example.com>`
    pub sender: String,
    pub recipients: Vec<String>,
    /// Its headers and its parts, as they came
    pub text: String,
}

impl ReceivedEmail {
    /// Returns the bytes of the file it carries, in base64 in its only part.
    pub fn attached_bytes(&self) -> Vec<u8> {
        let (_, part) = self.text.split_once("base64\r\n\r\n").unwrap();
        let (base64, _) = part.split_once("\r\n--").unwrap();
        STANDARD.decode(base64.replace("\r\n", "")).unwrap()
    }
}

impl FakeMailServer {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State::default()));

        let shared_state = Arc::clone(&state);
        tokio::spawn(async move {
            while let Ok((connection, _)) = listener.accept().await {
                let state = Arc::clone(&shared_state);
                // It fails once WatchClub leaves
                tokio::spawn(async move { serve(connection, &state).await });
            }
        });
        Self { port, state }
    }

    /// Returns the settings of this mail server, as the domain takes them.
    pub fn domain_settings(&self) -> MailServerSettings {
        MailServerSettings {
            sender_address: EmailAddress::parse(SENDER_ADDRESS).unwrap(),
            host: MailHost::parse("127.0.0.1").unwrap(),
            port: NonZeroU16::new(self.port).unwrap(),
            security: MailSecurity::None,
            credentials: Some(EnteredCredentials {
                username: USERNAME.to_owned(),
                password: Some(MAIL_PASSWORD.into()),
            }),
        }
    }

    /// Returns the settings of this mail server, as the Instance Administrator's app sends them.
    pub fn settings(&self) -> Value {
        json!({
            "sender_address": SENDER_ADDRESS,
            "host": "127.0.0.1",
            "port": self.port,
            "security": "none",
            "credentials": { "username": USERNAME, "password": MAIL_PASSWORD },
        })
    }

    /// Answers this to the emails from now on, such as `552 5.3.4 Too big`, instead of taking them.
    pub fn refuse_emails(&self, reply: &str) {
        self.state.lock().unwrap().refusal = Some(reply.to_owned());
    }

    /// Returns the emails it took, in order.
    pub fn emails(&self) -> Vec<ReceivedEmail> {
        self.state.lock().unwrap().emails.clone()
    }
}

/// Answers the commands of a connection until it closes.
async fn serve(connection: TcpStream, state: &Mutex<State>) -> io::Result<()> {
    let mut connection = BufReader::new(connection);
    let mut email = ReceivedEmail::default();
    reply(&mut connection, "220 mail.example ready").await?;

    loop {
        let command = read_line(&mut connection).await?;
        let verb = command.split([' ', ':']).next().unwrap_or_default();
        let answer = match verb {
            "" => return Ok(()),
            "EHLO" => "250-mail.example\r\n250 AUTH PLAIN".to_owned(),
            "AUTH" => sign_in(&command),
            "NOOP" => "250 OK".to_owned(),
            "MAIL" => {
                command.clone_into(&mut email.sender);
                "250 OK".to_owned()
            }
            "RCPT" => {
                email.recipients.push(command);
                "250 OK".to_owned()
            }
            "DATA" => {
                reply(&mut connection, "354 Go on").await?;
                email.text = read_email(&mut connection).await?;
                let email = std::mem::take(&mut email);
                let mut state = state.lock().unwrap();
                if let Some(refusal) = &state.refusal {
                    refusal.clone()
                } else {
                    state.emails.push(email);
                    "250 Queued".to_owned()
                }
            }
            "QUIT" => "221 Bye".to_owned(),
            _ => "502 Not a command it knows".to_owned(),
        };
        reply(&mut connection, &answer).await?;
    }
}

/// Answers `AUTH PLAIN <credentials>`.
fn sign_in(command: &str) -> String {
    let credentials = STANDARD.encode(format!("\0{USERNAME}\0{MAIL_PASSWORD}"));
    if command == format!("AUTH PLAIN {credentials}") {
        "235 Signed in".to_owned()
    } else {
        "535 5.7.8 Wrong username or password".to_owned()
    }
}

/// Reads a line, without its end. It's empty once the connection closed.
async fn read_line(connection: &mut BufReader<TcpStream>) -> io::Result<String> {
    let mut line = String::new();
    connection.read_line(&mut line).await?;
    Ok(line.trim_end().to_owned())
}

/// Reads an email, up to the dot that ends it.
async fn read_email(connection: &mut BufReader<TcpStream>) -> io::Result<String> {
    let mut text = String::new();
    while !text.ends_with("\r\n.\r\n") {
        if connection.read_line(&mut text).await? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(text)
}

async fn reply(connection: &mut BufReader<TcpStream>, text: &str) -> io::Result<()> {
    connection
        .get_mut()
        .write_all(format!("{text}\r\n").as_bytes())
        .await
}
