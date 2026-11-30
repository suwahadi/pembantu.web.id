use askama::Template;
use brevo::{BrevoClient, BrevoError, EmailMessage, Mailbox};
use db::email_queue::{self, EmailJob, EmailRecipient};
use domain::role::{Role, primary_role};

use crate::routes::notifications::describe;
use crate::settings::{EmailSettings, SiteInfo};
use crate::state::AppState;

const BATCH_SIZE: i64 = 20;
const WORKER_NAME: &str = "email-worker";
const BASE_RETRY_SECONDS: i32 = 60;
const MAX_RETRY_SECONDS: i32 = 3_600;
const SKIP_DISABLED: &str = "dilewati: email notifikasi nonaktif atau belum dikonfigurasi";
const SKIP_RECIPIENT: &str = "dilewati: penerima tidak aktif atau notifikasi tidak ditemukan";
const TEST_SUBJECT: &str = "Email uji dari panel admin";
const TEST_TITLE: &str = "Pengaturan email berhasil";
const TEST_MESSAGE: &str = "Jika Anda menerima email ini, pengaturan Brevo di panel admin sudah benar dan email notifikasi siap dikirim.";

#[derive(Debug, thiserror::Error)]
pub enum EmailError {
    #[error(transparent)]
    Db(#[from] db::DbError),
    #[error(transparent)]
    Brevo(#[from] BrevoError),
    #[error(transparent)]
    Render(#[from] askama::Error),
    #[error("API key dan email pengirim Brevo belum diisi")]
    NotConfigured,
}

#[derive(Template)]
#[template(path = "emails/notification.html")]
struct NotificationEmail<'a> {
    subject: &'a str,
    site_name: &'a str,
    recipient_name: &'a str,
    title: &'a str,
    message: &'a str,
    action_url: Option<String>,
    contact_email: Option<&'a str>,
}

struct Content<'a> {
    title: &'a str,
    message: &'a str,
    action_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AccountEmail {
    pub to_email: String,
    pub to_name: String,
    pub subject: &'static str,
    pub title: &'static str,
    pub message: &'static str,
    pub action_url: String,
}

pub async fn deliver_due(state: &AppState) -> Result<usize, EmailError> {
    let jobs = email_queue::claim_due(&state.pool, WORKER_NAME, BATCH_SIZE).await?;
    if jobs.is_empty() {
        return Ok(0);
    }
    let settings = state.email();
    let client = match client(&settings) {
        Ok(client) if settings.enabled => client,
        _ => {
            for job in &jobs {
                email_queue::skip(&state.pool, job.id, SKIP_DISABLED).await?;
            }
            return Ok(0);
        }
    };
    let site = state.site();
    let mut sent = 0;
    for job in &jobs {
        if deliver_one(state, &client, &settings, &site, job).await? {
            sent += 1;
        }
    }
    Ok(sent)
}

pub async fn send_account_email(state: &AppState, email: &AccountEmail) -> Result<(), EmailError> {
    let settings = state.email();
    if !settings.is_active() {
        return Err(EmailError::NotConfigured);
    }
    let client = client(&settings)?;
    let site = state.site();
    let content = Content {
        title: email.title,
        message: email.message,
        action_url: Some(email.action_url.clone()),
    };
    let message = compose(
        &settings,
        &site,
        &email.to_email,
        &email.to_name,
        email.subject,
        &content,
    )?;
    client.send(&message).await?;
    Ok(())
}

pub fn spawn_account_email(state: &AppState, email: AccountEmail) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = send_account_email(&state, &email).await {
            tracing::warn!(%error, subject = email.subject, "email akun gagal dikirim");
        }
    });
}

fn relative_link(site: &SiteInfo, link: &str) -> Option<String> {
    site.url.as_ref().map(|_| site.absolute_url(link))
}

pub async fn send_test(state: &AppState, to_email: &str, to_name: &str) -> Result<(), EmailError> {
    let settings = state.email();
    let client = client(&settings)?;
    let site = state.site();
    let content = Content {
        title: TEST_TITLE,
        message: TEST_MESSAGE,
        action_url: relative_link(&site, "/admin/settings?tab=email"),
    };
    let message = compose(&settings, &site, to_email, to_name, TEST_SUBJECT, &content)?;
    client.send(&message).await?;
    Ok(())
}

fn client(settings: &EmailSettings) -> Result<BrevoClient, EmailError> {
    let (Some(api_key), true) = (settings.api_key.as_deref(), settings.is_configured()) else {
        return Err(EmailError::NotConfigured);
    };
    Ok(BrevoClient::new(
        api_key,
        settings.api_url_override.as_deref(),
    )?)
}

async fn deliver_one(
    state: &AppState,
    client: &BrevoClient,
    settings: &EmailSettings,
    site: &SiteInfo,
    job: &EmailJob,
) -> Result<bool, EmailError> {
    let recipient = match job.notification_id.as_deref() {
        Some(id) => email_queue::recipient(&state.pool, id).await?,
        None => None,
    };
    let Some(recipient) = recipient else {
        email_queue::skip(&state.pool, job.id, SKIP_RECIPIENT).await?;
        return Ok(false);
    };
    let message = notification_message(settings, site, &recipient)?;
    match client.send(&message).await {
        Ok(_) => {
            email_queue::complete(&state.pool, job.id).await?;
            Ok(true)
        }
        Err(error) if error.is_retryable() && !job.is_last_attempt() => {
            email_queue::retry_later(
                &state.pool,
                job,
                &error.to_string(),
                retry_delay(job.attempts),
            )
            .await?;
            Ok(false)
        }
        Err(error) => {
            tracing::warn!(%error, job = job.id, "email notifikasi gagal dikirim");
            email_queue::skip(&state.pool, job.id, &error.to_string()).await?;
            Ok(false)
        }
    }
}

fn notification_message(
    settings: &EmailSettings,
    site: &SiteInfo,
    recipient: &EmailRecipient,
) -> Result<EmailMessage, EmailError> {
    let role = primary_role(&recipient.roles).unwrap_or(Role::Visitor);
    let view = describe(&recipient.notification, role);
    let content = Content {
        title: &view.title,
        message: &view.message,
        action_url: view
            .link
            .as_deref()
            .and_then(|link| relative_link(site, link)),
    };
    compose(
        settings,
        site,
        &recipient.email,
        &recipient.name,
        &view.title,
        &content,
    )
}

fn compose(
    settings: &EmailSettings,
    site: &SiteInfo,
    to_email: &str,
    to_name: &str,
    subject: &str,
    content: &Content<'_>,
) -> Result<EmailMessage, EmailError> {
    let sender_address = settings
        .sender_address
        .clone()
        .ok_or(EmailError::NotConfigured)?;
    let action_url = content.action_url.clone();
    let html = NotificationEmail {
        subject,
        site_name: &site.name,
        recipient_name: to_name,
        title: content.title,
        message: content.message,
        action_url: action_url.clone(),
        contact_email: site.contact.email.as_deref(),
    }
    .render()?;
    let mut text = format!(
        "Halo {to_name},\n\n{}\n\n{}",
        content.title, content.message
    );
    if let Some(url) = action_url {
        text.push_str(&format!("\n\nBuka: {url}"));
    }
    text.push_str(&format!("\n\n{}", site.name));
    Ok(EmailMessage {
        sender: Mailbox {
            email: sender_address,
            name: Some(settings.sender_name.clone()),
        },
        to: Mailbox {
            email: to_email.to_owned(),
            name: Some(to_name.to_owned()),
        },
        reply_to: settings.reply_to.clone(),
        subject: format!("{subject} | {}", site.name),
        html,
        text,
    })
}

fn retry_delay(attempts: i32) -> i32 {
    let exponent = u32::try_from(attempts.saturating_sub(1).clamp(0, 6)).unwrap_or_default();
    BASE_RETRY_SECONDS
        .saturating_mul(2_i32.saturating_pow(exponent))
        .min(MAX_RETRY_SECONDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delay_grows_and_caps() {
        assert_eq!(retry_delay(1), 60);
        assert_eq!(retry_delay(2), 120);
        assert_eq!(retry_delay(4), 480);
        assert_eq!(retry_delay(20), MAX_RETRY_SECONDS);
    }
}
