use askama::Template;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use db::notifications::{self, NotificationRow};
use domain::money::MoneyIdr;
use domain::role::{Role, primary_role};

use super::orders::jakarta_text;
use crate::error::AppResult;
use crate::extract::{AnyMember, Member};
use crate::state::AppState;
use crate::views::{PageContext, render};

#[derive(Debug, Clone)]
pub struct NotificationView {
    pub title: String,
    pub message: String,
    pub link: Option<String>,
    pub unread: bool,
    pub time: String,
}

#[derive(Template)]
#[template(path = "notifications/public.html")]
struct PublicPage {
    ctx: PageContext,
    items: Vec<NotificationView>,
}

#[derive(Template)]
#[template(path = "notifications/panel.html")]
struct PanelPage {
    ctx: PageContext,
    items: Vec<NotificationView>,
}

pub async fn index(
    State(state): State<AppState>,
    member: Member<AnyMember>,
) -> AppResult<Response> {
    let role = primary_role(&member.user.roles).unwrap_or(Role::Visitor);
    let rows = notifications::recent(&state.pool, member.user.id).await?;
    notifications::mark_all_read(&state.pool, member.user.id).await?;
    let items = rows.iter().map(|row| describe(row, role)).collect();
    let ctx = member.page("Notifikasi").await?;
    let html = match role {
        Role::Visitor => render(&PublicPage { ctx, items })?,
        Role::Admin | Role::Agency => render(&PanelPage { ctx, items })?,
    };
    Ok(html.into_response())
}

fn view(
    title: &str,
    message: String,
    link: Option<String>,
    row: &NotificationRow,
) -> NotificationView {
    NotificationView {
        title: title.to_owned(),
        message,
        link,
        unread: row.is_unread(),
        time: jakarta_text(row.created_at),
    }
}

fn extended(row: &NotificationRow, role: Role, kind: &str, code: &str) -> NotificationView {
    let name = row.text("name").unwrap_or_default();
    let reason = row
        .text("reason")
        .map(|reason| reason_sentence(&reason))
        .unwrap_or_default();
    let (title, message, link) = match kind {
        "agency_verified" => (
            "Agency terverifikasi",
            format!(
                "Profil agency {name} sudah diverifikasi admin. Tenaga kerja yang terverifikasi kini tampil di katalog."
            ),
            Some("/agency/company".to_owned()),
        ),
        "agency_rejected" => (
            "Verifikasi agency ditolak",
            format!(
                "Profil agency {name} belum dapat diverifikasi.{reason} Perbarui profil lalu ajukan kembali."
            ),
            Some("/agency/company".to_owned()),
        ),
        "worker_verified" => (
            "Tenaga kerja terverifikasi",
            format!("{name} sudah diverifikasi admin dan tampil di katalog."),
            worker_link(row),
        ),
        "worker_rejected" => (
            "Verifikasi tenaga kerja ditolak",
            format!(
                "Data {name} belum dapat diverifikasi.{reason} Perbaiki data lalu simpan kembali."
            ),
            worker_link(row),
        ),
        "bank_account_verified" => (
            "Rekening bank terverifikasi",
            format!("Rekening {name} sudah diverifikasi dan bisa dipakai menerima dana."),
            Some(bank_link(role)),
        ),
        "bank_account_rejected" => (
            "Verifikasi rekening ditolak",
            format!(
                "Rekening {name} belum dapat diverifikasi.{reason} Tambahkan rekening yang benar."
            ),
            Some(bank_link(role)),
        ),
        "verification_pending" => (
            "Verifikasi baru menunggu",
            pending_message(row, &name),
            Some(pending_link(row)),
        ),
        "refund_ready" => (
            "Refund siap ditransfer",
            ready_message(row, "Refund", code, "pengunjung"),
            Some("/admin/refunds".to_owned()),
        ),
        "payout_ready" => (
            "Payout siap ditransfer",
            ready_message(row, "Payout", code, "agency"),
            Some("/admin/payouts".to_owned()),
        ),
        _ => ("Pemberitahuan", String::new(), None),
    };
    view(title, message, link, row)
}

fn reason_sentence(reason: &str) -> String {
    let trimmed = reason.trim();
    let closed = trimmed.ends_with(['.', '!', '?']);
    format!(" Alasan: {trimmed}{}", if closed { "" } else { "." })
}

fn money_text(row: &NotificationRow, key: &str) -> String {
    MoneyIdr::new(row.number(key).unwrap_or_default())
        .unwrap_or_default()
        .to_string()
}

fn auto_confirmed_message(role: Role, code: &str) -> String {
    match role {
        Role::Agency => format!(
            "Order {code} dikonfirmasi otomatis karena pengunjung tidak menanggapi. Dana masuk antrean payout setelah masa sanggah berakhir."
        ),
        _ => format!(
            "Order {code} dianggap selesai otomatis karena belum ada konfirmasi. Anda masih bisa mengajukan dispute sampai masa sanggah berakhir."
        ),
    }
}

fn dispute_opened_message(row: &NotificationRow, code: &str) -> String {
    match row.text("complaint").filter(|text| !text.is_empty()) {
        Some(complaint) => {
            format!("Pengunjung mengajukan dispute untuk order {code}: \u{201c}{complaint}\u{201d}")
        }
        None => format!("Dispute diajukan untuk order {code}."),
    }
}

fn dispute_decided_message(row: &NotificationRow, code: &str) -> String {
    let refund = money_text(row, "refund");
    let release = money_text(row, "release");
    match row.text("decision").as_deref() {
        Some("full_refund") => format!(
            "Dispute order {code} diputuskan: dana dikembalikan penuh ke pengunjung sebesar {refund}."
        ),
        Some("full_release") => format!(
            "Dispute order {code} diputuskan: dana diteruskan penuh ke agency sebesar {release}."
        ),
        Some("partial") => format!(
            "Dispute order {code} diputuskan sebagian: refund {refund} ke pengunjung dan {release} diteruskan ke agency."
        ),
        Some("reject") => format!(
            "Dispute order {code} ditolak admin. Pesanan kembali ke status sebelum dispute."
        ),
        _ => format!("Admin telah memutuskan dispute order {code}."),
    }
}

fn transfer_message(row: &NotificationRow, code: &str) -> String {
    let amount = money_text(row, "amount");
    match row.text("kind").as_deref() {
        Some("refund") => {
            format!("Refund {amount} untuk order {code} sudah ditransfer ke rekening Anda.")
        }
        Some("payout") => {
            format!("Payout {amount} untuk order {code} sudah ditransfer ke rekening agency Anda.")
        }
        _ => format!("Dana {amount} untuk order {code} sudah ditransfer."),
    }
}

fn ready_message(row: &NotificationRow, label: &str, code: &str, payee: &str) -> String {
    let amount = money_text(row, "amount");
    let bank = if row
        .data
        .get("bank_ready")
        .and_then(serde_json::Value::as_bool)
        == Some(false)
    {
        format!(" Rekening utama {payee} belum terverifikasi, transfer menunggu rekening.")
    } else {
        String::new()
    };
    format!("{label} {amount} untuk order {code} masuk antrean transfer manual.{bank}")
}

fn pending_message(row: &NotificationRow, name: &str) -> String {
    match row.text("entity").as_deref() {
        Some("agency") => format!("Agency {name} memperbarui profil dan menunggu verifikasi."),
        Some("bank_account") => {
            format!("Rekening {name} baru ditambahkan dan menunggu verifikasi.")
        }
        _ => format!("Tenaga kerja {name} menunggu verifikasi."),
    }
}

fn pending_link(row: &NotificationRow) -> String {
    match row.text("entity").as_deref() {
        Some("agency") => "/admin/agencies",
        Some("bank_account") => "/admin/bank-accounts",
        _ => "/admin/workers",
    }
    .to_owned()
}

fn worker_link(row: &NotificationRow) -> Option<String> {
    Some(match row.text("public_id") {
        Some(id) => format!("/agency/workers/{id}/edit"),
        None => "/agency/workers".to_owned(),
    })
}

fn bank_link(role: Role) -> String {
    if role == Role::Agency {
        "/agency/bank-accounts"
    } else {
        "/rekening-bank"
    }
    .to_owned()
}

fn order_link(role: Role, code: &str) -> String {
    match role {
        Role::Visitor => format!("/pesanan/{code}"),
        Role::Agency => format!("/agency/orders/{code}"),
        Role::Admin if code.is_empty() => "/admin/orders".to_owned(),
        Role::Admin => format!("/admin/orders/{code}"),
    }
}

pub(crate) fn describe(row: &NotificationRow, role: Role) -> NotificationView {
    let code = row.text("order_code").unwrap_or_default();
    let contract = row.text("contract_no").unwrap_or_default();
    let order = order_link(role, &code);
    let (title, message, link): (&str, String, Option<String>) = match row.kind.as_str() {
        "contract_awaiting_agency" => (
            "Kontrak baru menunggu persetujuan",
            format!(
                "Kontrak {contract} untuk {} menunggu persetujuan Anda.",
                row.text("worker").unwrap_or_default()
            ),
            Some("/agency/contracts".to_owned()),
        ),
        "contract_signed" => (
            "Kontrak disetujui",
            format!(
                "Agency menyetujui kontrak {contract}. Silakan lakukan pembayaran order {code}."
            ),
            Some(format!("/pembayaran/{code}")),
        ),
        "contract_rejected" => (
            "Kontrak ditolak",
            format!(
                "Kontrak {contract} ditolak agency: {}",
                row.text("reason").unwrap_or_default()
            ),
            Some("/pesanan".to_owned()),
        ),
        "contract_expired" => (
            "Kontrak kedaluwarsa",
            format!("Kontrak {contract} tidak disetujui agency dalam batas waktu."),
            Some("/pesanan".to_owned()),
        ),
        "payment_settled" => (
            "Pembayaran diterima",
            format!("Pembayaran order {code} diterima dan ditahan di escrow."),
            Some(order),
        ),
        "order_paid" => (
            "Order sudah dibayar",
            format!("Order {code} sudah dibayar. Pekerjaan dapat dimulai."),
            Some(order),
        ),
        "payment_failed" => (
            "Pembayaran gagal",
            format!("Pembayaran order {code} gagal atau kedaluwarsa."),
            Some(order),
        ),
        "work_started" => (
            "Pekerjaan dimulai",
            format!("Agency memulai pekerjaan untuk order {code}."),
            Some(order),
        ),
        "work_finished" => (
            "Pekerjaan selesai",
            format!("Agency menandai order {code} selesai. Mohon konfirmasi atau ajukan dispute."),
            Some(order),
        ),
        "visitor_confirmed" => (
            "Pekerjaan dikonfirmasi",
            format!("Pengunjung mengonfirmasi order {code} selesai."),
            Some(order),
        ),
        "auto_confirmed" => (
            "Konfirmasi otomatis",
            auto_confirmed_message(role, &code),
            Some(order),
        ),
        "payout_queued" => (
            "Payout dijadwalkan",
            format!("Dana order {code} masuk antrean payout."),
            Some(order),
        ),
        "bank_account_required" => (
            "Rekening bank dibutuhkan",
            format!(
                "Tambahkan rekening utama terverifikasi agar dana order {code} dapat ditransfer."
            ),
            Some(
                if role == Role::Agency {
                    "/agency/bank-accounts"
                } else {
                    "/rekening-bank"
                }
                .to_owned(),
            ),
        ),
        "dispute_opened" => (
            "Dispute dibuka",
            dispute_opened_message(row, &code),
            Some(match role {
                Role::Admin => format!(
                    "/admin/disputes/{}",
                    row.number("dispute_id").unwrap_or_default()
                ),
                _ => order,
            }),
        ),
        "dispute_investigating" => (
            "Dispute ditinjau",
            format!("Admin sedang meninjau dispute order {code}."),
            Some(order),
        ),
        "dispute_decided" => (
            "Dispute diputuskan",
            dispute_decided_message(row, &code),
            Some(order),
        ),
        "transfer_completed" => ("Dana ditransfer", transfer_message(row, &code), Some(order)),
        "payout_failed" => (
            "Payout gagal",
            format!(
                "Transfer payout order {code} gagal: {}",
                row.text("reason").unwrap_or_default()
            ),
            Some(order),
        ),
        "payment_amount_mismatch" => (
            "Nominal pembayaran tidak cocok",
            format!(
                "Pembayaran order {code} tidak sesuai total. Periksa transaksi di dashboard payment gateway."
            ),
            Some("/admin/payments".to_owned()),
        ),
        "payment_settled_for_inactive_order" => (
            "Pembayaran untuk order tidak aktif",
            format!("Order {code} menerima pembayaran setelah tidak aktif. Perlu refund manual."),
            Some("/admin/payments".to_owned()),
        ),
        "payment_reversal_detected" => (
            "Refund atau chargeback dari gateway",
            format!("Payment gateway melaporkan refund atau chargeback untuk order {code}."),
            Some("/admin/payments".to_owned()),
        ),
        "ledger_mismatch" => (
            "Ketidaksesuaian ledger",
            "Pemeriksaan harian menemukan ketidaksesuaian saldo ledger.".to_owned(),
            Some("/admin".to_owned()),
        ),
        other => return extended(row, role, other, &code),
    };
    view(title, message, link, row)
}
