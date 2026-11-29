use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use testkit::{TestApp, TestResult};

const REGISTER_LIMIT: usize = 10;
const WEBHOOK_REJECTION_LIMIT: usize = 20;
const NOTIFICATION_PATH: &str = "/api/payment/midtrans/notification";

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn registration_is_rate_limited_per_ip(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool).await?;
    for _ in 0..REGISTER_LIMIT {
        let response = app.post_form("/register", &[("name", "x")]).await?;
        assert_eq!(response.status, StatusCode::OK);
    }
    let blocked = app.post_form("/register", &[("name", "x")]).await?;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked.body.contains("Terlalu banyak pendaftaran"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn repeated_invalid_webhooks_are_rejected_early(pool: PgPool) -> TestResult {
    let mut app = TestApp::new(pool.clone()).await?;
    let forged = json!({
        "order_id": "PBT-000000-AAAAAA-1",
        "status_code": "200",
        "gross_amount": "100000.00",
        "signature_key": "palsu",
        "transaction_status": "settlement"
    });
    for _ in 0..WEBHOOK_REJECTION_LIMIT {
        let response = app.post_json(NOTIFICATION_PATH, &forged).await?;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    }
    let blocked = app.post_json(NOTIFICATION_PATH, &forged).await?;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    let logged: i64 = sqlx::query_scalar("SELECT count(*) FROM payment_callbacks")
        .fetch_one(&pool)
        .await?;
    assert_eq!(logged, i64::try_from(WEBHOOK_REJECTION_LIMIT)?);
    Ok(())
}
