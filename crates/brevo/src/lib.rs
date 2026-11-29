use std::time::Duration;

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

pub const DEFAULT_API_URL: &str = "https://api.brevo.com/v3";
const SEND_PATH: &str = "/smtp/email";
const API_KEY_HEADER: &str = "api-key";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error)]
pub enum BrevoError {
    #[error("gagal menghubungi Brevo: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Brevo menolak email ({status}): {message}")]
    Rejected { status: u16, message: String },
    #[error("Brevo sedang tidak tersedia ({status})")]
    Unavailable { status: u16 },
}

impl BrevoError {
    pub fn is_retryable(&self) -> bool {
        matches!(self, BrevoError::Http(_) | BrevoError::Unavailable { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mailbox {
    pub email: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailMessage {
    pub sender: Mailbox,
    pub to: Mailbox,
    pub reply_to: Option<String>,
    pub subject: String,
    pub html: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct BrevoClient {
    http: reqwest::Client,
    api_key: String,
    api_url: String,
}

#[derive(Serialize)]
struct Address<'a> {
    email: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SendBody<'a> {
    sender: Address<'a>,
    to: [Address<'a>; 1],
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_to: Option<Address<'a>>,
    subject: &'a str,
    html_content: &'a str,
    text_content: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SendResponse {
    message_id: Option<String>,
}

#[derive(Deserialize)]
struct ErrorResponse {
    message: Option<String>,
}

impl BrevoClient {
    pub fn new(api_key: &str, api_url: Option<&str>) -> Result<Self, BrevoError> {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            api_key: api_key.to_owned(),
            api_url: api_url
                .unwrap_or(DEFAULT_API_URL)
                .trim_end_matches('/')
                .to_owned(),
        })
    }

    pub async fn send(&self, message: &EmailMessage) -> Result<Option<String>, BrevoError> {
        let body = SendBody {
            sender: address(&message.sender),
            to: [address(&message.to)],
            reply_to: message
                .reply_to
                .as_deref()
                .map(|email| Address { email, name: None }),
            subject: &message.subject,
            html_content: &message.html,
            text_content: &message.text,
        };
        let response = self
            .http
            .post(format!("{}{SEND_PATH}", self.api_url))
            .header(API_KEY_HEADER, &self.api_key)
            .json(&body)
            .send()
            .await?;
        let status = response.status();
        if status.is_success() {
            let parsed: SendResponse = response
                .json()
                .await
                .unwrap_or(SendResponse { message_id: None });
            return Ok(parsed.message_id);
        }
        if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
            return Err(BrevoError::Unavailable {
                status: status.as_u16(),
            });
        }
        let message = response
            .json::<ErrorResponse>()
            .await
            .ok()
            .and_then(|error| error.message)
            .unwrap_or_else(|| status.to_string());
        Err(BrevoError::Rejected {
            status: status.as_u16(),
            message,
        })
    }
}

fn address(mailbox: &Mailbox) -> Address<'_> {
    Address {
        email: &mailbox.email,
        name: mailbox.name.as_deref(),
    }
}
