use std::time::Duration;

use db::payments::{self, PaymentUpdate, UpdateError, UpdateSource};
use domain::status::PaymentStatus;
use midtrans::MidtransError;

use crate::state::AppState;

const JOB_LOCK_KEY: i64 = 7_101_001;
const LEDGER_ALERT_KIND: &str = "ledger_mismatch";
const LEDGER_ALERT_INTERVAL_HOURS: i32 = 24;

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error(transparent)]
    Db(#[from] db::DbError),
    #[error(transparent)]
    Midtrans(#[from] MidtransError),
    #[error(transparent)]
    Update(#[from] UpdateError),
}

const EMAIL_INTERVAL: Duration = Duration::from_secs(30);

pub fn spawn(state: AppState) {
    spawn_email_worker(state.clone());
    let interval = state.config.business.job_interval;
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval.max(Duration::from_secs(1)));
        loop {
            ticker.tick().await;
            if let Err(error) = run_once(&state).await {
                tracing::error!(%error, "job terjadwal gagal");
            }
        }
    });
}

fn spawn_email_worker(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(EMAIL_INTERVAL);
        loop {
            ticker.tick().await;
            match crate::email::deliver_due(&state).await {
                Ok(0) => {}
                Ok(sent) => tracing::info!(sent, "email notifikasi terkirim"),
                Err(error) => tracing::error!(%error, "pengiriman email notifikasi gagal"),
            }
        }
    });
}

pub async fn run_once(state: &AppState) -> Result<(), JobError> {
    let Some(lock) = db::jobs::try_lock(&state.pool, JOB_LOCK_KEY).await? else {
        tracing::debug!("job sedang dijalankan instance lain");
        return Ok(());
    };
    let expired = db::contracts::expire_due(&state.pool).await?;
    if expired > 0 {
        tracing::info!(expired, "kontrak kedaluwarsa diproses");
    }
    let business = state.business();
    let confirmed = db::flow::auto_confirm_due(&state.pool, business.auto_confirm_hours).await?;
    if confirmed > 0 {
        tracing::info!(confirmed, "order dikonfirmasi otomatis");
    }
    let released = db::flow::auto_release_due(&state.pool, business.dispute_window_hours).await?;
    if released > 0 {
        tracing::info!(released, "escrow dilepas otomatis");
    }
    reconcile_pending(state).await;
    alert_ledger_mismatch(state).await?;
    lock.release().await?;
    Ok(())
}

async fn alert_ledger_mismatch(state: &AppState) -> Result<(), JobError> {
    let mismatches = db::reports::reconcile(&state.pool).await?;
    if mismatches.is_empty() {
        return Ok(());
    }
    tracing::error!(
        count = mismatches.len(),
        "ketidaksesuaian ledger terdeteksi"
    );
    if db::notifications::admins_alerted_since(
        &state.pool,
        LEDGER_ALERT_KIND,
        LEDGER_ALERT_INTERVAL_HOURS,
    )
    .await?
    {
        return Ok(());
    }
    let checks: Vec<String> = mismatches
        .into_iter()
        .map(|mismatch| mismatch.check)
        .collect();
    db::notifications::alert_admins(
        &state.pool,
        LEDGER_ALERT_KIND,
        serde_json::json!({ "checks": checks }),
    )
    .await?;
    Ok(())
}

async fn reconcile_pending(state: &AppState) {
    if !state.midtrans().config().is_configured() {
        return;
    }
    let stale = match payments::stale_pending(&state.pool, state.business().reconcile_after_minutes)
        .await
    {
        Ok(stale) => stale,
        Err(error) => {
            tracing::error!(%error, "gagal membaca pembayaran tertunda");
            return;
        }
    };
    for midtrans_order_id in stale {
        if let Err(error) = reconcile_one(state, &midtrans_order_id).await {
            tracing::warn!(%error, midtrans_order_id, "rekonsiliasi pembayaran gagal");
        }
    }
}

pub async fn reconcile_one(state: &AppState, midtrans_order_id: &str) -> Result<bool, JobError> {
    let status = match state.midtrans().status(midtrans_order_id).await {
        Ok(status) => status,
        Err(error) if error.is_not_found() => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let Some(next) = status.status.filter(|next| *next != PaymentStatus::Pending) else {
        return Ok(false);
    };
    let update = PaymentUpdate {
        midtrans_order_id,
        status: next,
        amount: status.gross_amount,
        transaction_id: status.transaction_id.as_deref(),
        payload: &status.raw,
        source: UpdateSource::Reconciliation,
    };
    payments::apply_update(&state.pool, update).await?;
    Ok(true)
}
