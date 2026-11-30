use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, FixedOffset, Utc};
use db::audit::{self, AuditEntry};
use serde_json::Value;

use crate::error::AppResult;
use crate::extract::{AdminOnly, Member};
use crate::state::AppState;

const BOM: &str = "\u{feff}";
const CONTENT_TYPE: &str = "text/csv; charset=utf-8";
const FORMULA_PREFIXES: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];
const JAKARTA_OFFSET_SECONDS: i32 = 7 * 3600;
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";
const DATE_FORMAT: &str = "%Y-%m-%d";
const AUDIT_ACTION: &str = "data_exported";
const AUDIT_ENTITY: &str = "export";

pub enum Cell {
    Text(String),
    Number(i64),
}

impl Cell {
    pub fn text(value: impl Into<String>) -> Self {
        Cell::Text(value.into())
    }

    pub fn optional(value: Option<impl Into<String>>) -> Self {
        Cell::Text(value.map(Into::into).unwrap_or_default())
    }

    pub fn time(value: DateTime<Utc>) -> Self {
        Cell::Text(jakarta(value))
    }

    pub fn optional_time(value: Option<DateTime<Utc>>) -> Self {
        Cell::Text(value.map(jakarta).unwrap_or_default())
    }

    fn render(&self) -> String {
        match self {
            Cell::Number(value) => value.to_string(),
            Cell::Text(value) => quote(&neutralize(value)),
        }
    }
}

pub struct Csv {
    lines: Vec<String>,
}

impl Csv {
    pub fn new(headers: &[&str]) -> Self {
        let header = headers
            .iter()
            .map(|title| quote(title))
            .collect::<Vec<_>>()
            .join(",");
        Self {
            lines: vec![header],
        }
    }

    pub fn push(&mut self, cells: &[Cell]) {
        self.lines
            .push(cells.iter().map(Cell::render).collect::<Vec<_>>().join(","));
    }

    pub fn rows(&self) -> usize {
        self.lines.len().saturating_sub(1)
    }

    pub fn body(&self) -> String {
        format!("{BOM}{}\r\n", self.lines.join("\r\n"))
    }
}

pub async fn download(
    state: &AppState,
    member: &Member<AdminOnly>,
    dataset: &str,
    filters: Value,
    csv: Csv,
) -> AppResult<Response> {
    audit::record(
        &state.pool,
        AuditEntry {
            action: AUDIT_ACTION,
            entity_type: AUDIT_ENTITY,
            entity_id: member.user.id,
            actor_user_id: Some(member.user.id),
            actor_role: Some("admin"),
            before: None,
            after: Some(
                serde_json::json!({ "dataset": dataset, "filters": filters, "rows": csv.rows() }),
            ),
        },
    )
    .await
    .map_err(db::DbError::from)?;
    let filename = format!("{dataset}-{}.csv", Utc::now().format(DATE_FORMAT));
    Ok((
        [
            (header::CONTENT_TYPE, CONTENT_TYPE.to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        csv.body(),
    )
        .into_response())
}

fn neutralize(value: &str) -> String {
    if value.starts_with(FORMULA_PREFIXES) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

fn quote(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn jakarta(value: DateTime<Utc>) -> String {
    match FixedOffset::east_opt(JAKARTA_OFFSET_SECONDS) {
        Some(offset) => value.with_timezone(&offset).format(TIME_FORMAT).to_string(),
        None => value.format(TIME_FORMAT).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_and_neutralizes_formulas() {
        let mut csv = Csv::new(&["Nama", "Nominal"]);
        csv.push(&[Cell::text("=HYPERLINK(\"x\")"), Cell::Number(-1500)]);
        csv.push(&[Cell::text("Budi, \"Pak\""), Cell::Number(4_830_000)]);
        let body = csv.body();
        assert!(body.starts_with('\u{feff}'));
        assert!(body.contains("\"'=HYPERLINK(\"\"x\"\")\",-1500"));
        assert!(body.contains("\"Budi, \"\"Pak\"\"\",4830000"));
        assert_eq!(csv.rows(), 2);
    }

    #[test]
    fn formats_times_in_jakarta() {
        let time = DateTime::from_timestamp(1_764_460_800, 0).unwrap_or_default();
        assert_eq!(jakarta(time), "2025-11-30 07:00:00");
    }
}
