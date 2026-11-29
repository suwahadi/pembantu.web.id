use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use db::payments::{self, PaymentUpdate, UpdateError, UpdateSource};
use midtrans::Notification;
use serde_json::Value;

use crate::extract::ClientIp;
use crate::state::AppState;

pub async fn midtrans_notification(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    body: Bytes,
) -> Response {
    if state.limiters.webhook_rejections.is_blocked(&ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "terlalu banyak permintaan").into_response();
    }
    let response = process(&state, &body).await;
    if matches!(
        response.status(),
        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND
    ) {
        state.limiters.webhook_rejections.record(&ip);
    }
    response
}

async fn process(state: &AppState, body: &Bytes) -> Response {
    let Ok(payload) = serde_json::from_slice::<Value>(body) else {
        return (StatusCode::BAD_REQUEST, "payload tidak valid").into_response();
    };
    let Ok(notification) = serde_json::from_value::<Notification>(payload.clone()) else {
        return (StatusCode::BAD_REQUEST, "field notifikasi tidak lengkap").into_response();
    };
    if !notification.is_signature_valid(state.midtrans().config().signature_secret()) {
        tracing::warn!(order_id = %notification.order_id, "signature notifikasi Midtrans tidak valid");
        if let Err(error) = payments::log_invalid_callback(&state.pool, &payload).await {
            tracing::error!(%error, "gagal mencatat notifikasi tidak valid");
        }
        return (StatusCode::UNAUTHORIZED, "signature tidak valid").into_response();
    }
    let Some(status) = notification.outcome() else {
        tracing::info!(status = %notification.transaction_status, "status Midtrans diabaikan");
        return StatusCode::OK.into_response();
    };
    let update = PaymentUpdate {
        midtrans_order_id: &notification.order_id,
        status,
        amount: notification.amount(),
        transaction_id: notification.transaction_id.as_deref(),
        payload: &payload,
        source: UpdateSource::Webhook,
    };
    match payments::apply_update(&state.pool, update).await {
        Ok(outcome) => {
            tracing::info!(order_id = %notification.order_id, ?outcome, "notifikasi Midtrans diproses");
            StatusCode::OK.into_response()
        }
        Err(UpdateError::UnknownAttempt) => {
            (StatusCode::NOT_FOUND, "transaksi tidak dikenal").into_response()
        }
        Err(UpdateError::Db(error)) => {
            tracing::error!(%error, order_id = %notification.order_id, "gagal memproses notifikasi Midtrans");
            (StatusCode::INTERNAL_SERVER_ERROR, "gagal memproses").into_response()
        }
    }
}
