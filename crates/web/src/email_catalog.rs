use db::notifications::NotificationRow;
use domain::role::Role;
use serde_json::{Value, json};

use crate::routes::notifications::describe;

pub const SAMPLE_ORDER: &str = "PBT-241129-K7Q2";
const SAMPLE_CONTRACT: &str = "KTR-241129-AB12";
const SAMPLE_WORKER: &str = "Siti Aminah";
const SAMPLE_REJECTION: &str = "Jadwal tenaga kerja sudah penuh pada tanggal tersebut";
const SAMPLE_PAYOUT_FAILURE: &str = "Rekening tujuan ditolak bank karena nama pemilik tidak sesuai";
const PAYOUT_FAILED_KIND: &str = "payout_failed";
const SAMPLE_AMOUNT: i64 = 4_830_000;
const SAMPLE_DISPUTE: i64 = 12;

#[derive(Debug, Clone, Copy)]
pub struct CatalogEntry {
    pub kind: &'static str,
    pub roles: &'static [Role],
    pub trigger: &'static str,
}

const VISITOR: &[Role] = &[Role::Visitor];
const AGENCY: &[Role] = &[Role::Agency];
const ADMIN: &[Role] = &[Role::Admin];
const BOTH_PARTIES: &[Role] = &[Role::Visitor, Role::Agency];
const DISPUTE_OPENED: &[Role] = &[Role::Agency, Role::Admin];

pub const CATALOG: [CatalogEntry; 22] = [
    CatalogEntry {
        kind: "contract_awaiting_agency",
        roles: AGENCY,
        trigger: "Pengunjung menandatangani kontrak baru",
    },
    CatalogEntry {
        kind: "contract_signed",
        roles: VISITOR,
        trigger: "Agency menyetujui kontrak",
    },
    CatalogEntry {
        kind: "contract_rejected",
        roles: VISITOR,
        trigger: "Agency menolak kontrak",
    },
    CatalogEntry {
        kind: "contract_expired",
        roles: VISITOR,
        trigger: "Agency tidak merespons sampai batas waktu",
    },
    CatalogEntry {
        kind: "payment_settled",
        roles: VISITOR,
        trigger: "Pembayaran lunas dan masuk escrow",
    },
    CatalogEntry {
        kind: "order_paid",
        roles: AGENCY,
        trigger: "Pembayaran pengunjung lunas",
    },
    CatalogEntry {
        kind: "payment_failed",
        roles: VISITOR,
        trigger: "Pembayaran gagal atau kedaluwarsa",
    },
    CatalogEntry {
        kind: "work_started",
        roles: VISITOR,
        trigger: "Agency menekan Mulai Pekerjaan",
    },
    CatalogEntry {
        kind: "work_finished",
        roles: VISITOR,
        trigger: "Agency menandai pekerjaan selesai",
    },
    CatalogEntry {
        kind: "visitor_confirmed",
        roles: AGENCY,
        trigger: "Pengunjung mengonfirmasi selesai",
    },
    CatalogEntry {
        kind: "auto_confirmed",
        roles: BOTH_PARTIES,
        trigger: "Tidak ada tanggapan pengunjung sampai batas konfirmasi otomatis",
    },
    CatalogEntry {
        kind: "payout_queued",
        roles: AGENCY,
        trigger: "Masa sanggah berakhir, dana masuk antrean payout",
    },
    CatalogEntry {
        kind: "bank_account_required",
        roles: BOTH_PARTIES,
        trigger: "Dana siap ditransfer tetapi belum ada rekening utama terverifikasi",
    },
    CatalogEntry {
        kind: "dispute_opened",
        roles: DISPUTE_OPENED,
        trigger: "Pengunjung mengajukan dispute",
    },
    CatalogEntry {
        kind: "dispute_investigating",
        roles: BOTH_PARTIES,
        trigger: "Admin mulai meninjau dispute",
    },
    CatalogEntry {
        kind: "dispute_decided",
        roles: BOTH_PARTIES,
        trigger: "Admin memutuskan dispute",
    },
    CatalogEntry {
        kind: "transfer_completed",
        roles: BOTH_PARTIES,
        trigger: "Admin mencatat transfer refund (pengunjung) atau payout (agency)",
    },
    CatalogEntry {
        kind: "payout_failed",
        roles: AGENCY,
        trigger: "Admin menandai transfer payout gagal",
    },
    CatalogEntry {
        kind: "payment_amount_mismatch",
        roles: ADMIN,
        trigger: "Nominal dari payment gateway tidak sama dengan total order",
    },
    CatalogEntry {
        kind: "payment_settled_for_inactive_order",
        roles: ADMIN,
        trigger: "Pembayaran masuk untuk order yang sudah batal",
    },
    CatalogEntry {
        kind: "payment_reversal_detected",
        roles: ADMIN,
        trigger: "Gateway melaporkan refund atau chargeback",
    },
    CatalogEntry {
        kind: "ledger_mismatch",
        roles: ADMIN,
        trigger: "Pemeriksaan harian menemukan selisih ledger (maks. sekali per 24 jam)",
    },
];

#[derive(Debug, Clone)]
pub struct CatalogRow {
    pub kind: &'static str,
    pub role: Role,
    pub subject: String,
    pub message: String,
    pub trigger: &'static str,
}

impl CatalogRow {
    pub fn role_code(&self) -> &'static str {
        self.role.code()
    }

    pub fn subject_line(&self, site_name: &str) -> String {
        format!("{} | {site_name}", self.subject)
    }
}

pub fn rows() -> Vec<CatalogRow> {
    let mut rows: Vec<CatalogRow> = CATALOG
        .iter()
        .flat_map(|entry| {
            entry.roles.iter().map(move |role| {
                let view = describe(&sample(entry.kind), *role);
                CatalogRow {
                    kind: entry.kind,
                    role: *role,
                    subject: view.title,
                    message: view.message,
                    trigger: entry.trigger,
                }
            })
        })
        .collect();
    rows.sort_by_key(|row| role_rank(row.role));
    rows
}

pub fn find(kind: &str, role: Role) -> Option<&'static CatalogEntry> {
    CATALOG
        .iter()
        .find(|entry| entry.kind == kind && entry.roles.contains(&role))
}

pub fn sample(kind: &str) -> NotificationRow {
    NotificationRow {
        id: String::new(),
        kind: kind.to_owned(),
        data: sample_data(kind),
        read_at: None,
        created_at: chrono::Utc::now(),
    }
}

pub fn sample_recipient(role: Role) -> &'static str {
    match role {
        Role::Admin => "Administrator",
        Role::Agency => "Amanah Jaya Mandiri",
        Role::Visitor => "Budi Santoso",
    }
}

fn sample_data(kind: &str) -> Value {
    let reason = if kind == PAYOUT_FAILED_KIND {
        SAMPLE_PAYOUT_FAILURE
    } else {
        SAMPLE_REJECTION
    };
    json!({
        "order_code": SAMPLE_ORDER,
        "contract_no": SAMPLE_CONTRACT,
        "worker": SAMPLE_WORKER,
        "reason": reason,
        "amount": SAMPLE_AMOUNT,
        "dispute_id": SAMPLE_DISPUTE,
    })
}

fn role_rank(role: Role) -> u8 {
    match role {
        Role::Admin => 0,
        Role::Agency => 1,
        Role::Visitor => 2,
    }
}
