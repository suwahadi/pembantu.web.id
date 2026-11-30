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
            format!("Order {code} dianggap selesai secara otomatis."),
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
            format!("Dispute diajukan untuk order {code}."),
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
            format!("Admin telah memutuskan dispute order {code}."),
            Some(order),
        ),
        "transfer_completed" => (
            "Dana ditransfer",
            format!(
                "Dana {} untuk order {code} sudah ditransfer.",
                MoneyIdr::new(row.number("amount").unwrap_or_default()).unwrap_or_default()
            ),
            Some(order),
        ),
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
        _ => ("Pemberitahuan", String::new(), None),
    };
    NotificationView {
        title: title.to_owned(),
        message,
        link,
        unread: row.is_unread(),
        time: jakarta_text(row.created_at),
    }
}
