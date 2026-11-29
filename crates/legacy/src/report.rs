use std::fmt;

use db::import::{ImportBatch, TableCount};

use crate::issues::{IssueLog, Severity};
use crate::source::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableLine {
    pub table: &'static str,
    pub source: usize,
    pub planned: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    DryRun,
    Blocked,
    Written,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub outcome: Outcome,
    pub tables: Vec<TableLine>,
    pub target_counts: Vec<TableCount>,
    pub photos_requested: usize,
    pub photos_ready: usize,
    pub photos_copied: usize,
    pub issues: IssueLog,
}

impl Report {
    pub fn tables(snapshot: &Snapshot, batch: &ImportBatch) -> Vec<TableLine> {
        let roles: usize = batch.users.iter().map(|user| user.roles.len()).sum();
        vec![
            line("locations", snapshot.locations.len(), batch.locations.len()),
            line(
                "service_categories",
                snapshot.categories.len(),
                batch.categories.len(),
            ),
            line("service_skills", snapshot.skills.len(), batch.skills.len()),
            line("users", snapshot.users.len(), batch.users.len()),
            line("user_roles", snapshot.user_roles.len(), roles),
            line("agencies", snapshot.agencies.len(), batch.agencies.len()),
            line(
                "bank_accounts",
                snapshot.bank_accounts.len(),
                batch.bank_accounts.len(),
            ),
            line("workers", snapshot.workers.len(), batch.workers.len()),
            line(
                "worker_skills",
                snapshot.worker_skills.len(),
                batch.worker_skills.len(),
            ),
            line(
                "worker_service_pricings",
                snapshot.pricings.len(),
                batch.pricings.len(),
            ),
            line(
                "worker_service_areas",
                snapshot.areas.len(),
                batch.areas.len(),
            ),
        ]
    }

    pub fn is_blocked(&self) -> bool {
        self.outcome == Outcome::Blocked
    }

    fn outcome_text(&self) -> &'static str {
        match self.outcome {
            Outcome::DryRun => "Simulasi selesai, tidak ada data yang ditulis.",
            Outcome::Blocked => {
                "Import dibatalkan karena ada masalah yang menghambat. Perbaiki data sumber lalu jalankan ulang."
            }
            Outcome::Written => "Import selesai dan data sudah tersimpan.",
        }
    }

    fn target_rows(&self, table: &str) -> Option<i64> {
        self.target_counts
            .iter()
            .find(|count| count.table == table)
            .map(|count| count.rows)
    }
}

fn line(table: &'static str, source: usize, planned: usize) -> TableLine {
    TableLine {
        table,
        source,
        planned,
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Laporan import data Laravel")?;
        writeln!(
            f,
            "{:<26} {:>8} {:>8} {:>8}",
            "Tabel", "Sumber", "Rencana", "Tujuan"
        )?;
        for table in &self.tables {
            let target = self
                .target_rows(table.table)
                .map_or_else(|| "-".to_owned(), |rows| rows.to_string());
            writeln!(
                f,
                "{:<26} {:>8} {:>8} {:>8}",
                table.table, table.source, table.planned, target
            )?;
        }
        writeln!(
            f,
            "Foto tenaga kerja: {} tercatat, {} siap disalin, {} disalin",
            self.photos_requested, self.photos_ready, self.photos_copied
        )?;
        writeln!(
            f,
            "Masalah: {} menghambat, {} dilewati, {} disesuaikan",
            self.issues.count(Severity::Blocking),
            self.issues.count(Severity::Skipped),
            self.issues.count(Severity::Adjusted)
        )?;
        for issue in self.issues.sorted() {
            writeln!(f, "  {issue}")?;
        }
        write!(f, "{}", self.outcome_text())
    }
}
