use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use db::payments::{self, UpdateError, UpdateSource};
use midtrans::Notification;
use serde_json::Value;

use crate::extract::ClientIp;
use crate::payment_sync::{SyncError, sync_from_gateway};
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
    let order_id = notification.order_id.as_str();
    match sync_from_gateway(state, order_id, UpdateSource::Webhook, Some(&payload)).await {
        Ok(outcome) => {
            tracing::info!(order_id, claimed = %notification.transaction_status, ?outcome, "notifikasi Midtrans diverifikasi ke API status");
            StatusCode::OK.into_response()
        }
        Err(SyncError::NotFound | SyncError::Update(UpdateError::UnknownAttempt)) => {
            (StatusCode::NOT_FOUND, "transaksi tidak dikenal").into_response()
        }
        Err(error) => {
            tracing::error!(%error, order_id, "gagal memverifikasi notifikasi Midtrans");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "verifikasi status gagal, kirim ulang",
            )
                .into_response()
        }
    }
}
