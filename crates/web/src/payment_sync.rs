use db::payments::{self, PaymentUpdate, UpdateError, UpdateOutcome, UpdateSource};
use domain::status::PaymentStatus;
use midtrans::{MidtransError, StatusResponse};
use serde_json::Value;

use crate::state::AppState;

const NOTIFICATION_KEY: &str = "notification";

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("transaksi tidak dikenal payment gateway")]
    NotFound,
    #[error("respons status payment gateway tidak cocok dengan transaksi")]
    Mismatch,
    #[error(transparent)]
    Gateway(#[from] MidtransError),
    #[error(transparent)]
    Update(#[from] UpdateError),
}

pub async fn sync_from_gateway(
    state: &AppState,
    midtrans_order_id: &str,
    source: UpdateSource,
    notification: Option<&Value>,
) -> Result<Option<UpdateOutcome>, SyncError> {
    let status = fetch_status(state, midtrans_order_id).await?;
    let Some(next) = status.status.filter(|next| *next != PaymentStatus::Pending) else {
        return Ok(None);
    };
    let payload = evidence(&status, notification);
    let update = PaymentUpdate {
        midtrans_order_id,
        status: next,
        amount: status.gross_amount,
        transaction_id: status.transaction_id.as_deref(),
        payload: &payload,
        source,
    };
    Ok(Some(payments::apply_update(&state.pool, update).await?))
}

async fn fetch_status(
    state: &AppState,
    midtrans_order_id: &str,
) -> Result<StatusResponse, SyncError> {
    let status = match state.midtrans().status(midtrans_order_id).await {
        Ok(status) => status,
        Err(error) if error.is_not_found() => return Err(SyncError::NotFound),
        Err(error) => return Err(error.into()),
    };
    if status.order_id != midtrans_order_id {
        return Err(SyncError::Mismatch);
    }
    Ok(status)
}

fn evidence(status: &StatusResponse, notification: Option<&Value>) -> Value {
    let mut payload = status.raw.clone();
    if let (Some(object), Some(notification)) = (payload.as_object_mut(), notification) {
        object.insert(NOTIFICATION_KEY.to_owned(), notification.clone());
    }
    payload
}
