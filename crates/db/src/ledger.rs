use domain::ledger::Entry;
use sqlx::{Postgres, Transaction};

pub async fn post(
    tx: &mut Transaction<'_, Postgres>,
    entries: &[Entry],
) -> Result<(), sqlx::Error> {
    for entry in entries {
        sqlx::query!(
            "INSERT INTO wallet_ledgers (entry_key, debit_account, credit_account, amount_idr, ref_type, ref_id, description)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (entry_key) DO NOTHING",
            entry.key,
            entry.debit.to_string(),
            entry.credit.to_string(),
            entry.amount.amount(),
            entry.ref_type.code(),
            entry.ref_id,
            entry.description
        )
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct StatementRow {
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub description: Option<String>,
    pub ref_type: String,
    pub change: domain::money::MoneyIdr,
    pub is_credit: bool,
    pub balance: i64,
}

impl StatementRow {
    pub fn balance_text(&self) -> String {
        domain::money::MoneyIdr::new(self.balance)
            .map(|money| money.to_string())
            .unwrap_or_else(|_| format!("-Rp {}", self.balance.unsigned_abs()))
    }
}

pub async fn statement(
    pool: &sqlx::PgPool,
    account: &str,
) -> Result<Vec<StatementRow>, crate::DbError> {
    let rows = sqlx::query!(
        "SELECT created_at, description, ref_type, amount_idr, credit_account = $1 AS is_credit
         FROM wallet_ledgers WHERE debit_account = $1 OR credit_account = $1 ORDER BY created_at, id",
        account
    )
    .fetch_all(pool)
    .await?;
    let mut balance = 0_i64;
    let mut statement = Vec::with_capacity(rows.len());
    for row in rows {
        let is_credit = row.is_credit.unwrap_or(false);
        balance += if is_credit {
            row.amount_idr
        } else {
            -row.amount_idr
        };
        statement.push(StatementRow {
            created_at: row.created_at,
            description: row.description,
            ref_type: row.ref_type,
            change: crate::catalog::money(row.amount_idr)?,
            is_credit,
            balance,
        });
    }
    statement.reverse();
    Ok(statement)
}

pub async fn balance(pool: &sqlx::PgPool, account: &str) -> Result<i64, crate::DbError> {
    let balance = sqlx::query_scalar!(
        r#"SELECT (COALESCE(SUM(CASE WHEN credit_account = $1 THEN amount_idr END), 0)
                 - COALESCE(SUM(CASE WHEN debit_account = $1 THEN amount_idr END), 0))::bigint AS "balance!"
           FROM wallet_ledgers WHERE debit_account = $1 OR credit_account = $1"#,
        account
    )
    .fetch_one(pool)
    .await?;
    Ok(balance)
}
