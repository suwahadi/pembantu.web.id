use axum::http::StatusCode;
use db::payments::{self, PaymentUpdate, UpdateOutcome, UpdateSource};
use domain::money::MoneyIdr;
use domain::status::PaymentStatus;
use serde_json::{Value, json};
use sqlx::PgPool;
use testkit::{
    DEMO_AGENCY_EMAIL, DEMO_PASSWORD, TestApp, TestResult, seed_admin_and_demo,
    visitor_registration,
};
use wiremock::matchers::{method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SIGNATURE_SECRET: &str = "test-signature-secret";
const SERVER_KEY: &str = "test-server-key";

struct Scenario {
    visitor: TestApp,
    agency: TestApp,
    midtrans: MockServer,
    pool: PgPool,
}

impl Scenario {
    async fn start(pool: PgPool) -> TestResult<Self> {
        let midtrans = MockServer::start().await;
        let uri = midtrans.uri();
        let mut visitor = TestApp::with_config(pool.clone(), |config| {
            config.midtrans.api_url_override = Some(uri);
        })
        .await?;
        seed_admin_and_demo(&pool).await?;
        visitor
            .post_form(
                "/register",
                &visitor_registration("budi@contoh.id", "081234567890"),
            )
            .await?;
        let mut agency = TestApp::new_from(&visitor);
        agency.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;
        Ok(Self {
            visitor,
            agency,
            midtrans,
            pool,
        })
    }

    async fn sign_contract(&mut self) -> TestResult<String> {
        let public_id: String =
            sqlx::query_scalar("SELECT public_id FROM workers WHERE name = 'Siti Aminah'")
                .fetch_one(&self.pool)
                .await?;
        let location: i64 = sqlx::query_scalar(
            "SELECT wa.location_id FROM worker_service_areas wa JOIN workers w ON w.id = wa.worker_id
             WHERE w.name = 'Siti Aminah' AND wa.is_primary",
        )
        .fetch_one(&self.pool)
        .await?;
        let location = location.to_string();
        let start = (chrono::Utc::now().date_naive() + chrono::Duration::days(2)).to_string();
        let end = (chrono::Utc::now().date_naive() + chrono::Duration::days(31)).to_string();
        let response = self
            .visitor
            .post_form(
                &format!("/checkout/{public_id}"),
                &[
                    ("step", "3"),
                    ("action", "sign"),
                    ("agree", "1"),
                    ("scheme", "monthly"),
                    ("start_date", &start),
                    ("end_date", &end),
                    ("location_id", &location),
                    ("work_address", "Jl. Mawar No. 1, Depok"),
                    ("scope_of_work", "Membersihkan rumah dan memasak"),
                ],
            )
            .await?;
        assert_eq!(response.location(), Some("/pesanan"));
        let contract_no: String =
            sqlx::query_scalar("SELECT contract_no FROM contracts ORDER BY id DESC LIMIT 1")
                .fetch_one(&self.pool)
                .await?;
        Ok(contract_no)
    }

    async fn create_order(&mut self) -> TestResult<String> {
        let contract_no = self.sign_contract().await?;
        self.agency
            .post_form(&format!("/agency/contracts/{contract_no}/sign"), &[])
            .await?;
        let code: String = sqlx::query_scalar("SELECT code FROM orders ORDER BY id DESC LIMIT 1")
            .fetch_one(&self.pool)
            .await?;
        Ok(code)
    }

    async fn mock_charge(&self) {
        Mock::given(method("POST"))
            .and(path("/v2/charge"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status_code": "201",
                "transaction_id": "tx-1",
                "transaction_status": "pending",
                "va_numbers": [{ "bank": "bca", "va_number": "12345678901" }]
            })))
            .mount(&self.midtrans)
            .await;
    }

    async fn charge(&mut self, code: &str) -> TestResult<String> {
        self.visitor
            .post_form(&format!("/pembayaran/{code}"), &[("method", "bca")])
            .await?;
        let midtrans_id: String = sqlx::query_scalar(
            "SELECT pa.midtrans_order_id FROM payment_attempts pa JOIN orders o ON o.id = pa.order_id
             WHERE o.code = $1 ORDER BY pa.attempt_no DESC LIMIT 1",
        )
        .bind(code)
        .fetch_one(&self.pool)
        .await?;
        Ok(midtrans_id)
    }

    async fn total(&self, code: &str) -> TestResult<i64> {
        Ok(
            sqlx::query_scalar("SELECT total_idr FROM orders WHERE code = $1")
                .bind(code)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    async fn order_status(&self, code: &str) -> TestResult<String> {
        Ok(
            sqlx::query_scalar("SELECT status FROM orders WHERE code = $1")
                .bind(code)
                .fetch_one(&self.pool)
                .await?,
        )
    }
}

fn notification(order_id: &str, status: &str, amount: i64, secret: &str) -> Value {
    let gross = format!("{amount}.00");
    json!({
        "order_id": order_id,
        "status_code": "200",
        "gross_amount": gross,
        "signature_key": midtrans::signature(order_id, "200", &gross, secret),
        "transaction_status": status,
        "fraud_status": "accept",
        "transaction_id": "tx-1"
    })
}

async fn send_webhook(app: &mut TestApp, body: &Value) -> TestResult<StatusCode> {
    Ok(app
        .post_json("/api/payment/midtrans/notification", body)
        .await?
        .status)
}

async fn count(pool: &PgPool, sql: &'static str) -> TestResult<i64> {
    Ok(sqlx::query_scalar(sql).fetch_one(pool).await?)
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn checkout_to_settlement_moves_money_into_escrow(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    assert_eq!(scenario.order_status(&code).await?, "pending_payment");

    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let payment_page = scenario.visitor.get(&format!("/pembayaran/{code}")).await?;
    assert!(payment_page.body.contains("12345678901"));

    let total = scenario.total(&code).await?;
    let status = send_webhook(
        &mut scenario.visitor,
        &notification(&midtrans_id, "settlement", total, SIGNATURE_SECRET),
    )
    .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scenario.order_status(&code).await?, "paid_escrow");

    let escrow: i64 =
        sqlx::query_scalar("SELECT amount_idr FROM escrow_holds WHERE status = 'hold'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(escrow, total);
    let ledger: (String, String, i64) =
        sqlx::query_as("SELECT debit_account, credit_account, amount_idr FROM wallet_ledgers")
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        ledger,
        (
            "external:midtrans".to_owned(),
            "escrow:hold".to_owned(),
            total
        )
    );

    let redirect = scenario.visitor.get(&format!("/pembayaran/{code}")).await?;
    assert_eq!(
        redirect.location(),
        Some(format!("/pesanan/{code}").as_str())
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn webhook_rejects_server_key_signature_and_unknown_orders(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let total = scenario.total(&code).await?;

    let old_scheme = notification(&midtrans_id, "settlement", total, SERVER_KEY);
    assert_eq!(
        send_webhook(&mut scenario.visitor, &old_scheme).await?,
        StatusCode::UNAUTHORIZED
    );
    let unknown = notification("PBT-000000-XXXXXX-1", "settlement", total, SIGNATURE_SECRET);
    assert_eq!(
        send_webhook(&mut scenario.visitor, &unknown).await?,
        StatusCode::NOT_FOUND
    );
    assert_eq!(scenario.order_status(&code).await?, "pending_payment");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payment_callbacks WHERE NOT signature_valid"
        )
        .await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn amount_mismatch_is_flagged_and_not_settled(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;

    let wrong = notification(&midtrans_id, "settlement", 1_000, SIGNATURE_SECRET);
    assert_eq!(
        send_webhook(&mut scenario.visitor, &wrong).await?,
        StatusCode::OK
    );
    assert_eq!(scenario.order_status(&code).await?, "pending_payment");
    assert_eq!(
        count(&pool, "SELECT count(*) FROM wallet_ledgers").await?,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM notifications WHERE kind = 'payment_amount_mismatch'"
        )
        .await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn concurrent_settlements_post_a_single_ledger_entry(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let total = MoneyIdr::new(scenario.total(&code).await?)?;
    let payload = json!({});

    let mut handles = Vec::new();
    for _ in 0..20 {
        let pool = pool.clone();
        let midtrans_id = midtrans_id.clone();
        let payload = payload.clone();
        handles.push(tokio::spawn(async move {
            payments::apply_update(
                &pool,
                PaymentUpdate {
                    midtrans_order_id: &midtrans_id,
                    status: PaymentStatus::Settlement,
                    amount: Some(total),
                    transaction_id: Some("tx-1"),
                    payload: &payload,
                    source: UpdateSource::Webhook,
                },
            )
            .await
        }));
    }
    let mut settled = 0;
    for handle in handles {
        if handle.await?? == UpdateOutcome::Settled {
            settled += 1;
        }
    }
    assert_eq!(settled, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM wallet_ledgers").await?,
        1
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM escrow_holds").await?, 1);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM order_events WHERE event_type = 'payment_settled'"
        )
        .await?,
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn expired_payment_cancels_order(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let total = scenario.total(&code).await?;
    send_webhook(
        &mut scenario.visitor,
        &notification(&midtrans_id, "expire", total, SIGNATURE_SECRET),
    )
    .await?;
    assert_eq!(scenario.order_status(&code).await?, "cancelled");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn visitor_cancel_voids_pending_charge(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    Mock::given(method("POST"))
        .and(path(format!("/v2/{midtrans_id}/cancel")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "200", "transaction_status": "cancel", "order_id": midtrans_id
        })))
        .expect(1)
        .mount(&scenario.midtrans)
        .await;
    scenario
        .visitor
        .post_form(&format!("/pesanan/{code}/cancel"), &[])
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "cancelled");
    let attempt: String =
        sqlx::query_scalar("SELECT status FROM payment_attempts WHERE midtrans_order_id = $1")
            .bind(&midtrans_id)
            .fetch_one(&pool)
            .await?;
    assert_eq!(attempt, "cancel");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn reconciliation_settles_when_webhook_is_lost(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let total = scenario.total(&code).await?;
    Mock::given(method("GET"))
        .and(path_regex(r"^/v2/.+/status$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "200", "order_id": midtrans_id, "transaction_status": "settlement",
            "gross_amount": format!("{total}.00"), "transaction_id": "tx-1"
        })))
        .mount(&scenario.midtrans)
        .await;
    sqlx::query("UPDATE payment_attempts SET created_at = now() - interval '2 hours'")
        .execute(&pool)
        .await?;
    web::jobs::run_once(&scenario.visitor.state()?).await?;
    assert_eq!(scenario.order_status(&code).await?, "paid_escrow");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn agency_rejection_and_expiry_close_contracts(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let rejected = scenario.sign_contract().await?;
    scenario
        .agency
        .post_form(
            &format!("/agency/contracts/{rejected}/reject"),
            &[("reason", "Jadwal tenaga kerja penuh")],
        )
        .await?;
    let orders = scenario.visitor.get("/pesanan").await?;
    assert!(orders.body.contains("Jadwal tenaga kerja penuh"));

    let expiring = scenario.sign_contract().await?;
    sqlx::query(
        "UPDATE contracts SET expires_at = now() - interval '1 minute' WHERE contract_no = $1",
    )
    .bind(&expiring)
    .execute(&pool)
    .await?;
    web::jobs::run_once(&scenario.visitor.state()?).await?;
    let status: String = sqlx::query_scalar("SELECT status FROM contracts WHERE contract_no = $1")
        .bind(&expiring)
        .fetch_one(&pool)
        .await?;
    assert_eq!(status, "expired");

    scenario
        .agency
        .post_form(&format!("/agency/contracts/{expiring}/sign"), &[])
        .await?;
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await?, 0);
    Ok(())
}
