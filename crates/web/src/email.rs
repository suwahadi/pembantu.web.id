use std::collections::HashSet;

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
const SKIP_KIND_DISABLED: &str = "dilewati: email jenis ini dinonaktifkan admin";
const SKIP_RECIPIENT: &str = "dilewati: penerima tidak aktif atau notifikasi tidak ditemukan";
const TEST_SUBJECT: &str = "Email uji dari panel admin";
const TEST_TITLE: &str = "Pengaturan email berhasil";
const TEST_MESSAGE: &str = "Jika Anda menerima email ini, pengaturan Brevo di panel admin sudah benar dan email notifikasi siap dikirim.";
const TEST_LINK: &str = "/admin/settings?tab=email";
const RESET_SUBJECT: &str = "Atur ulang kata sandi Anda";
const RESET_TITLE: &str = "Permintaan atur ulang kata sandi";
const RESET_MESSAGE: &str = "Kami menerima permintaan untuk mengatur ulang kata sandi akun Anda. Klik tombol di bawah dalam 60 menit untuk membuat kata sandi baru.";
const VERIFY_SUBJECT: &str = "Verifikasi alamat email Anda";
const VERIFY_TITLE: &str = "Satu langkah lagi";
const VERIFY_MESSAGE: &str = "Klik tombol di bawah untuk memverifikasi alamat email Anda. Verifikasi diperlukan sebelum membuat kontrak atau menawarkan tenaga kerja. Link berlaku 48 jam.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailKind {
    Notification,
    Verification,
    PasswordReset,
    Test,
}

impl EmailKind {
    pub const ALL: [EmailKind; 4] = [
        EmailKind::Verification,
        EmailKind::PasswordReset,
        EmailKind::Notification,
        EmailKind::Test,
    ];

    pub fn code(self) -> &'static str {
        match self {
            EmailKind::Notification => "notification",
            EmailKind::Verification => "verification",
            EmailKind::PasswordReset => "password-reset",
            EmailKind::Test => "test",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    pub fn label(self) -> &'static str {
        match self {
            EmailKind::Notification => "Notifikasi pesanan",
            EmailKind::Verification => "Verifikasi email",
            EmailKind::PasswordReset => "Atur ulang kata sandi",
            EmailKind::Test => "Email uji",
        }
    }

    pub const ACCOUNT: [EmailKind; 3] = [
        EmailKind::Verification,
        EmailKind::PasswordReset,
        EmailKind::Test,
    ];

    pub fn subject(self) -> &'static str {
        self.account_copy().0
    }

    pub fn audience(self) -> &'static str {
        match self {
            EmailKind::Verification => "Pendaftar baru (pengunjung dan agency)",
            EmailKind::PasswordReset => "Pengguna yang meminta reset kata sandi",
            EmailKind::Test => "Admin yang menekan Kirim email uji",
            EmailKind::Notification => "Sesuai jenis notifikasi",
        }
    }

    pub fn trigger(self) -> &'static str {
        match self {
            EmailKind::Verification => "Registrasi akun baru atau tombol Kirim ulang link",
            EmailKind::PasswordReset => "Formulir Lupa kata sandi",
            EmailKind::Test => "Tab Email di Pengaturan",
            EmailKind::Notification => "Peristiwa pesanan",
        }
    }

    fn action_label(self) -> &'static str {
        match self {
            EmailKind::Notification => "Lihat detail",
            EmailKind::Verification => "Verifikasi email",
            EmailKind::PasswordReset => "Atur ulang kata sandi",
            EmailKind::Test => "Buka pengaturan email",
        }
    }

    fn footer_reason(self, site_name: &str) -> String {
        match self {
            EmailKind::Notification => {
                format!("Email ini dikirim otomatis karena ada pembaruan pada akun Anda di {site_name}.")
            }
            EmailKind::Verification => format!(
                "Anda menerima email ini karena mendaftar di {site_name}. Abaikan jika Anda tidak merasa mendaftar."
            ),
            EmailKind::PasswordReset => "Abaikan email ini jika Anda tidak memintanya; kata sandi Anda tidak akan berubah. Jangan teruskan email ini ke siapa pun.".to_owned(),
            EmailKind::Test => format!("Email uji ini dikirim dari panel admin {site_name}."),
        }
    }

    fn account_copy(self) -> (&'static str, &'static str, &'static str) {
        match self {
            EmailKind::PasswordReset => (RESET_SUBJECT, RESET_TITLE, RESET_MESSAGE),
            EmailKind::Verification => (VERIFY_SUBJECT, VERIFY_TITLE, VERIFY_MESSAGE),
            EmailKind::Notification | EmailKind::Test => (TEST_SUBJECT, TEST_TITLE, TEST_MESSAGE),
        }
    }
}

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
    action_label: &'a str,
    footer_reason: String,
    contact_email: Option<&'a str>,
}

struct Content<'a> {
    kind: EmailKind,
    subject: &'a str,
    title: &'a str,
    message: &'a str,
    action_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AccountEmail {
    pub kind: EmailKind,
    pub to_email: String,
    pub to_name: String,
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
    let disabled = db::email_preferences::disabled_kinds(&state.pool).await?;
    let delivery = Delivery {
        client: &client,
        settings: &settings,
        site: &site,
        disabled: &disabled,
    };
    let mut sent = 0;
    for job in &jobs {
        if deliver_one(state, &delivery, job).await? {
            sent += 1;
        }
    }
    Ok(sent)
}

struct Delivery<'a> {
    client: &'a BrevoClient,
    settings: &'a EmailSettings,
    site: &'a SiteInfo,
    disabled: &'a HashSet<String>,
}

pub async fn send_account_email(state: &AppState, email: &AccountEmail) -> Result<(), EmailError> {
    let settings = state.email();
    if !settings.is_active() {
        return Err(EmailError::NotConfigured);
    }
    let client = client(&settings)?;
    let site = state.site();
    let (subject, title, message) = email.kind.account_copy();
    let content = Content {
        kind: email.kind,
        subject,
        title,
        message,
        action_url: Some(email.action_url.clone()),
    };
    let message = compose(&settings, &site, &email.to_email, &email.to_name, &content)?;
    client.send(&message).await?;
    Ok(())
}

pub fn spawn_account_email(state: &AppState, email: AccountEmail) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = send_account_email(&state, &email).await {
            tracing::warn!(%error, kind = email.kind.code(), "email akun gagal dikirim");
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
        kind: EmailKind::Test,
        subject: TEST_SUBJECT,
        title: TEST_TITLE,
        message: TEST_MESSAGE,
        action_url: relative_link(&site, TEST_LINK),
    };
    let message = compose(&settings, &site, to_email, to_name, &content)?;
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
    delivery: &Delivery<'_>,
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
    if delivery.disabled.contains(&recipient.notification.kind) {
        email_queue::skip(&state.pool, job.id, SKIP_KIND_DISABLED).await?;
        return Ok(false);
    }
    let (client, settings, site) = (delivery.client, delivery.settings, delivery.site);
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
        kind: EmailKind::Notification,
        subject: &view.title,
        title: &view.title,
        message: &view.message,
        action_url: view
            .link
            .as_deref()
            .and_then(|link| relative_link(site, link)),
    };
    compose(settings, site, &recipient.email, &recipient.name, &content)
}

fn render_html(
    site: &SiteInfo,
    to_name: &str,
    content: &Content<'_>,
) -> Result<String, EmailError> {
    Ok(NotificationEmail {
        subject: content.subject,
        site_name: &site.name,
        recipient_name: to_name,
        title: content.title,
        message: content.message,
        action_url: content.action_url.clone(),
        action_label: content.kind.action_label(),
        footer_reason: content.kind.footer_reason(&site.name),
        contact_email: site.contact.email.as_deref(),
    }
    .render()?)
}

fn render_text(site: &SiteInfo, to_name: &str, content: &Content<'_>) -> String {
    let mut text = format!(
        "Halo {to_name},\n\n{}\n\n{}",
        content.title, content.message
    );
    if let Some(url) = &content.action_url {
        text.push_str(&format!("\n\n{}: {url}", content.kind.action_label()));
    }
    text.push_str(&format!(
        "\n\n{}\n\n{}",
        content.kind.footer_reason(&site.name),
        site.name
    ));
    text
}

fn compose(
    settings: &EmailSettings,
    site: &SiteInfo,
    to_email: &str,
    to_name: &str,
    content: &Content<'_>,
) -> Result<EmailMessage, EmailError> {
    let sender_address = settings
        .sender_address
        .clone()
        .ok_or(EmailError::NotConfigured)?;
    let html = render_html(site, to_name, content)?;
    let text = render_text(site, to_name, content);
    let subject = content.subject;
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

const PREVIEW_RECIPIENT: &str = "Budi Santoso";
const PREVIEW_NOTIFICATION_KIND: &str = "payment_settled";
const PREVIEW_TOKEN: &str = "contoh-token";

pub fn preview_notification(
    state: &AppState,
    kind: &str,
    role: Role,
    base: &str,
) -> Result<Option<String>, EmailError> {
    if crate::email_catalog::find(kind, role).is_none() {
        return Ok(None);
    }
    preview_notification_html(&state.site(), kind, role, base).map(Some)
}

fn preview_notification_html(
    site: &SiteInfo,
    kind: &str,
    role: Role,
    base: &str,
) -> Result<String, EmailError> {
    let view = describe(&crate::email_catalog::sample(kind, role), role);
    let content = Content {
        kind: EmailKind::Notification,
        subject: &view.title,
        title: &view.title,
        message: &view.message,
        action_url: view.link.as_deref().map(|link| format!("{base}{link}")),
    };
    render_html(site, crate::email_catalog::sample_recipient(role), &content)
}

pub fn preview(state: &AppState, kind: EmailKind, base: &str) -> Result<String, EmailError> {
    let site = state.site();
    let preview_link = |path: String| Some(format!("{base}{path}"));
    match kind {
        EmailKind::Notification => {
            preview_notification_html(&site, PREVIEW_NOTIFICATION_KIND, Role::Visitor, base)
        }
        EmailKind::Test => {
            let content = Content {
                kind,
                subject: TEST_SUBJECT,
                title: TEST_TITLE,
                message: TEST_MESSAGE,
                action_url: preview_link(TEST_LINK.to_owned()),
            };
            render_html(&site, PREVIEW_RECIPIENT, &content)
        }
        EmailKind::Verification | EmailKind::PasswordReset => {
            let (subject, title, message) = kind.account_copy();
            let route = if kind == EmailKind::Verification {
                "verify-email"
            } else {
                "reset-password"
            };
            let content = Content {
                kind,
                subject,
                title,
                message,
                action_url: preview_link(format!("/{route}/{PREVIEW_TOKEN}")),
            };
            render_html(&site, PREVIEW_RECIPIENT, &content)
        }
    }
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
