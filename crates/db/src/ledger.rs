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
