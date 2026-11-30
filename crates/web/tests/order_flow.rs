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

async fn mirror_gateway_status(gateway: &MockServer, body: &Value) {
    let order_id = body["order_id"].as_str().unwrap_or_default();
    gateway_status(gateway, order_id, body).await;
}

async fn gateway_status(gateway: &MockServer, order_id: &str, state: &Value) {
    Mock::given(method("GET"))
        .and(path(format!("/v2/{order_id}/status")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": state["status_code"],
            "order_id": order_id,
            "transaction_status": state["transaction_status"],
            "fraud_status": state["fraud_status"],
            "gross_amount": state["gross_amount"],
            "transaction_id": state["transaction_id"]
        })))
        .up_to_n_times(1)
        .mount(gateway)
        .await;
}

async fn send_webhook(
    app: &mut TestApp,
    gateway: &MockServer,
    body: &Value,
) -> TestResult<StatusCode> {
    mirror_gateway_status(gateway, body).await;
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
        &scenario.midtrans,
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
            "external:gateway".to_owned(),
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
        send_webhook(&mut scenario.visitor, &scenario.midtrans, &old_scheme).await?,
        StatusCode::UNAUTHORIZED
    );
    let unknown = notification("PBT-000000-XXXXXX-1", "settlement", total, SIGNATURE_SECRET);
    assert_eq!(
        send_webhook(&mut scenario.visitor, &scenario.midtrans, &unknown).await?,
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
        send_webhook(&mut scenario.visitor, &scenario.midtrans, &wrong).await?,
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
        &scenario.midtrans,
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

const PDF_BYTES: &[u8] = b"%PDF-1.7 bukti";
fn proof_png() -> TestResult<Vec<u8>> {
    let image = image::RgbImage::from_pixel(4, 4, image::Rgb([20, 120, 60]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

impl Scenario {
    async fn paid_order(&mut self) -> TestResult<String> {
        let code = self.create_order().await?;
        self.mock_charge().await;
        let midtrans_id = self.charge(&code).await?;
        let total = self.total(&code).await?;
        send_webhook(
            &mut self.visitor,
            &self.midtrans,
            &notification(&midtrans_id, "settlement", total, SIGNATURE_SECRET),
        )
        .await?;
        assert_eq!(self.order_status(&code).await?, "paid_escrow");
        Ok(code)
    }

    async fn admin(&self) -> TestResult<TestApp> {
        let mut admin = TestApp::new_from(&self.visitor);
        admin
            .login(testkit::ADMIN_EMAIL, testkit::ADMIN_PASSWORD)
            .await?;
        Ok(admin)
    }

    async fn open_dispute(&mut self, code: &str) -> TestResult<i64> {
        let response = self
            .visitor
            .post_multipart(
                &format!("/pesanan/{code}/dispute"),
                &[(
                    "complaint",
                    "Tenaga kerja tidak datang selama tiga hari berturut-turut",
                )],
                Some(("evidence", PDF_BYTES)),
            )
            .await?;
        assert_eq!(
            response.location(),
            Some(format!("/pesanan/{code}").as_str())
        );
        Ok(
            sqlx::query_scalar("SELECT id FROM disputes ORDER BY id DESC LIMIT 1")
                .fetch_one(&self.pool)
                .await?,
        )
    }

    async fn verified_visitor_bank(&mut self, admin: &mut TestApp) -> TestResult {
        self.visitor
            .post_form(
                "/rekening-bank",
                &[
                    ("bank_code", "bca"),
                    ("account_no", "1234567890"),
                    ("account_name", "Budi Santoso"),
                ],
            )
            .await?;
        let id: i64 =
            sqlx::query_scalar("SELECT id FROM bank_accounts WHERE account_name = 'Budi Santoso'")
                .fetch_one(&self.pool)
                .await?;
        admin
            .post_form(
                &format!("/admin/bank-accounts/{id}/review"),
                &[("decision", "approve")],
            )
            .await?;
        self.visitor
            .post_form(&format!("/rekening-bank/{id}/primary"), &[])
            .await?;
        Ok(())
    }
}

async fn pay_transfer(
    admin: &mut TestApp,
    kind: &str,
    id: i64,
) -> TestResult<testkit::TestResponse> {
    let proof = proof_png()?;
    admin
        .post_multipart(
            &format!("/admin/{kind}/{id}/paid"),
            &[("transfer_ref", "TRX-001"), ("note", "")],
            Some(("proof", &proof)),
        )
        .await
}

async fn balance(pool: &PgPool, account: &str) -> TestResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE WHEN credit_account = $1 THEN amount_idr ELSE 0 END), 0)::bigint
              - COALESCE(SUM(CASE WHEN debit_account = $1 THEN amount_idr ELSE 0 END), 0)::bigint
         FROM wallet_ledgers",
    )
    .bind(account)
    .fetch_one(pool)
    .await?)
}

async fn assert_ledger_invariants(pool: &PgPool) -> TestResult {
    let accounts: Vec<String> = sqlx::query_scalar(
        "SELECT debit_account FROM wallet_ledgers UNION SELECT credit_account FROM wallet_ledgers",
    )
    .fetch_all(pool)
    .await?;
    let mut sum = 0;
    for account in &accounts {
        sum += balance(pool, account).await?;
    }
    assert_eq!(sum, 0, "jumlah saldo semua akun harus nol");
    let held: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount_idr), 0)::bigint FROM escrow_holds WHERE status = 'hold'",
    )
    .fetch_one(pool)
    .await?;
    assert_eq!(
        balance(pool, "escrow:hold").await?,
        held,
        "saldo escrow harus sama dengan escrow yang ditahan"
    );
    Ok(())
}

async fn agency_id(pool: &PgPool) -> TestResult<i64> {
    Ok(
        sqlx::query_scalar("SELECT id FROM agencies WHERE company_name = 'Amanah Jaya Mandiri'")
            .fetch_one(pool)
            .await?,
    )
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn lifecycle_auto_release_and_payout_reach_released(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/start"), &[])
        .await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/finish"), &[])
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "completed_by_agency");
    scenario
        .visitor
        .post_form(&format!("/pesanan/{code}/confirm"), &[])
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "completed");

    web::jobs::run_once(&scenario.visitor.state()?).await?;
    assert_eq!(
        scenario.order_status(&code).await?,
        "completed",
        "belum lewat masa dispute"
    );

    sqlx::query("UPDATE orders SET completed_at = now() - interval '25 hours'")
        .execute(&pool)
        .await?;
    web::jobs::run_once(&scenario.visitor.state()?).await?;
    assert_eq!(scenario.order_status(&code).await?, "payout_pending");

    let (subtotal, fee): (i64, i64) =
        sqlx::query_as("SELECT subtotal_idr, platform_fee_idr FROM orders WHERE code = $1")
            .bind(&code)
            .fetch_one(&pool)
            .await?;
    let agency = agency_id(&pool).await?;
    assert_eq!(
        balance(&pool, &format!("agency:{agency}:payable")).await?,
        subtotal
    );
    assert_eq!(balance(&pool, "platform:revenue").await?, fee);

    let payout_id: i64 = sqlx::query_scalar("SELECT id FROM payouts")
        .fetch_one(&pool)
        .await?;
    let mut admin = scenario.admin().await?;
    pay_transfer(&mut admin, "payouts", payout_id).await?;
    assert_eq!(scenario.order_status(&code).await?, "released");
    assert_eq!(
        balance(&pool, &format!("agency:{agency}:payable")).await?,
        0
    );
    assert_eq!(balance(&pool, "external:bank_out").await?, subtotal);
    assert_ledger_invariants(&pool).await?;

    let detail = scenario
        .agency
        .get(&format!("/agency/orders/{code}"))
        .await?;
    assert!(detail.body.contains("Sudah Ditransfer"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn silent_visitor_is_auto_confirmed(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/start"), &[])
        .await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/finish"), &[])
        .await?;
    sqlx::query("UPDATE orders SET completed_by_agency_at = now() - interval '73 hours'")
        .execute(&pool)
        .await?;
    web::jobs::run_once(&scenario.visitor.state()?).await?;
    assert_eq!(scenario.order_status(&code).await?, "completed");
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn full_refund_requires_verified_bank_and_settles(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/start"), &[])
        .await?;
    let dispute = scenario.open_dispute(&code).await?;
    assert_eq!(scenario.order_status(&code).await?, "disputed");

    let evidence: String = sqlx::query_scalar("SELECT file_path FROM dispute_evidences")
        .fetch_one(&pool)
        .await?;
    let own = scenario
        .visitor
        .get(&format!("/media/private/{evidence}"))
        .await?;
    assert_eq!(own.status, StatusCode::OK);
    let mut agency_view = TestApp::new_from(&scenario.visitor);
    agency_view.login(DEMO_AGENCY_EMAIL, DEMO_PASSWORD).await?;
    assert_eq!(
        agency_view
            .get(&format!("/media/private/{evidence}"))
            .await?
            .status,
        StatusCode::NOT_FOUND
    );

    let mut admin = scenario.admin().await?;
    assert_eq!(
        admin
            .get(&format!("/media/private/{evidence}"))
            .await?
            .status,
        StatusCode::OK
    );
    admin
        .post_form(
            &format!("/admin/disputes/{dispute}/decide"),
            &[
                ("decision", "full_refund"),
                ("note", "Pekerjaan tidak dilakukan"),
            ],
        )
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "refund_pending");
    let refund_id: i64 = sqlx::query_scalar("SELECT id FROM refunds")
        .fetch_one(&pool)
        .await?;

    pay_transfer(&mut admin, "refunds", refund_id).await?;
    let queue = admin.get("/admin/refunds").await?;
    assert!(
        queue
            .body
            .contains("Pengunjung belum memiliki rekening utama yang terverifikasi")
    );
    assert_eq!(scenario.order_status(&code).await?, "refund_pending");

    scenario.verified_visitor_bank(&mut admin).await?;
    pay_transfer(&mut admin, "refunds", refund_id).await?;
    assert_eq!(scenario.order_status(&code).await?, "refunded");
    let visitor_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'budi@contoh.id'")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        balance(&pool, &format!("customer:{visitor_id}:refundable")).await?,
        0
    );
    assert_eq!(
        balance(&pool, "platform:revenue").await?,
        0,
        "fee ikut dikembalikan pada refund penuh"
    );
    assert_ledger_invariants(&pool).await?;
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn partial_resolution_finishes_after_both_transfers(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    let total = scenario.total(&code).await?;
    let dispute = scenario.open_dispute(&code).await?;
    let mut admin = scenario.admin().await?;
    scenario.verified_visitor_bank(&mut admin).await?;
    let refund = total / 4;
    admin
        .post_form(
            &format!("/admin/disputes/{dispute}/decide"),
            &[
                ("decision", "partial"),
                ("refund_amount", &refund.to_string()),
                ("note", "Dibagi sesuai hari kerja"),
            ],
        )
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "refund_pending");

    let release = total - refund;
    let fee = release * 500 / 10_000;
    assert_eq!(balance(&pool, "platform:revenue").await?, fee);
    let agency = agency_id(&pool).await?;
    assert_eq!(
        balance(&pool, &format!("agency:{agency}:payable")).await?,
        release - fee
    );

    let payout_id: i64 = sqlx::query_scalar("SELECT id FROM payouts")
        .fetch_one(&pool)
        .await?;
    pay_transfer(&mut admin, "payouts", payout_id).await?;
    assert_eq!(scenario.order_status(&code).await?, "refund_pending");
    let refund_id: i64 = sqlx::query_scalar("SELECT id FROM refunds")
        .fetch_one(&pool)
        .await?;
    pay_transfer(&mut admin, "refunds", refund_id).await?;
    assert_eq!(scenario.order_status(&code).await?, "partially_refunded");
    assert_ledger_invariants(&pool).await?;
    for kind in ["refund_ready", "payout_ready"] {
        let queued: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM notifications n JOIN user_roles ur ON ur.user_id = n.user_id
             JOIN roles r ON r.id = ur.role_id WHERE r.code = 'admin' AND n.kind = $1",
        )
        .bind(kind)
        .fetch_one(&pool)
        .await?;
        assert_eq!(queued, 1, "{kind}");
    }
    let decided: i64 = sqlx::query_scalar(
        "SELECT (data->>'refund')::bigint FROM notifications WHERE kind = 'dispute_decided' LIMIT 1",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(decided, refund);
    let inbox = scenario.visitor.get("/notifikasi").await?;
    assert!(inbox.body.contains("diputuskan sebagian"));
    assert!(inbox.body.contains("sudah ditransfer ke rekening Anda"));
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn rejected_dispute_restores_previous_status(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/start"), &[])
        .await?;
    let dispute = scenario.open_dispute(&code).await?;
    let mut admin = scenario.admin().await?;
    admin
        .post_form(&format!("/admin/disputes/{dispute}/investigate"), &[])
        .await?;
    admin
        .post_form(
            &format!("/admin/disputes/{dispute}/decide"),
            &[("decision", "reject"), ("note", "Bukti tidak cukup")],
        )
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "in_progress");
    let again = scenario.open_dispute(&code).await?;
    assert_ne!(
        again, dispute,
        "dispute baru boleh dibuka setelah yang lama ditolak"
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn cancelling_full_refund_reopens_dispute_and_escrow(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    let dispute = scenario.open_dispute(&code).await?;
    let mut admin = scenario.admin().await?;
    admin
        .post_form(
            &format!("/admin/disputes/{dispute}/decide"),
            &[("decision", "full_refund"), ("note", "Refund penuh")],
        )
        .await?;
    let refund_id: i64 = sqlx::query_scalar("SELECT id FROM refunds")
        .fetch_one(&pool)
        .await?;
    admin
        .post_form(
            &format!("/admin/refunds/{refund_id}/cancel"),
            &[("reason", "Salah keputusan")],
        )
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "disputed");
    let (dispute_status, escrow_status): (String, String) = sqlx::query_as(
        "SELECT d.status, e.status FROM disputes d JOIN escrow_holds e ON e.order_id = d.order_id WHERE d.id = $1",
    )
    .bind(dispute)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        (dispute_status.as_str(), escrow_status.as_str()),
        ("investigating", "hold")
    );
    assert_ledger_invariants(&pool).await?;

    admin
        .post_form(
            &format!("/admin/disputes/{dispute}/decide"),
            &[
                ("decision", "full_release"),
                ("note", "Pekerjaan sudah dilakukan"),
            ],
        )
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "payout_pending");
    assert_ledger_invariants(&pool).await?;
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn dispute_window_closes_after_completion(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.paid_order().await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/start"), &[])
        .await?;
    scenario
        .agency
        .post_form(&format!("/agency/orders/{code}/finish"), &[])
        .await?;
    scenario
        .visitor
        .post_form(&format!("/pesanan/{code}/confirm"), &[])
        .await?;
    sqlx::query("UPDATE orders SET completed_at = now() - interval '25 hours'")
        .execute(&pool)
        .await?;
    scenario
        .visitor
        .post_multipart(
            &format!("/pesanan/{code}/dispute"),
            &[(
                "complaint",
                "Hasil pekerjaan tidak sesuai dengan kontrak yang disepakati",
            )],
            None,
        )
        .await?;
    assert_eq!(scenario.order_status(&code).await?, "completed");
    assert_eq!(count(&pool, "SELECT count(*) FROM disputes").await?, 0);
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn notifications_reach_visitor_and_reset_after_reading(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    let orders = scenario.visitor.get("/pesanan").await?;
    assert!(orders.body.contains("aria-label=\"Notifikasi\""));
    assert!(
        orders.body.contains(">1</span>"),
        "badge notifikasi belum dibaca harus tampil"
    );
    let page = scenario.visitor.get("/notifikasi").await?;
    assert!(page.body.contains("Kontrak disetujui"));
    assert!(page.body.contains(&format!("/pembayaran/{code}")));
    let unread: i64 = sqlx::query_scalar("SELECT count(*) FROM notifications n JOIN users u ON u.id = n.user_id WHERE u.email = 'budi@contoh.id' AND read_at IS NULL")
        .fetch_one(&pool)
        .await?;
    assert_eq!(unread, 0);
    let agency_page = scenario.agency.get("/notifikasi").await?;
    assert!(
        agency_page
            .body
            .contains("Kontrak baru menunggu persetujuan")
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn tampered_status_is_overridden_by_gateway_status(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let total = scenario.total(&code).await?;
    let mut tampered = notification(&midtrans_id, "pending", total, SIGNATURE_SECRET);
    gateway_status(&scenario.midtrans, &midtrans_id, &tampered).await;
    tampered["transaction_status"] = json!("settlement");
    let status = scenario
        .visitor
        .post_json("/api/payment/notification", &tampered)
        .await?
        .status;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scenario.order_status(&code).await?, "pending_payment");
    assert_eq!(
        count(&pool, "SELECT count(*) FROM wallet_ledgers").await?,
        0
    );
    Ok(())
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn webhook_asks_for_retry_when_gateway_status_is_unavailable(pool: PgPool) -> TestResult {
    let mut scenario = Scenario::start(pool.clone()).await?;
    let code = scenario.create_order().await?;
    scenario.mock_charge().await;
    let midtrans_id = scenario.charge(&code).await?;
    let total = scenario.total(&code).await?;
    Mock::given(method("GET"))
        .and(path_regex(r"^/v2/.+/status$"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&scenario.midtrans)
        .await;
    let status = scenario
        .visitor
        .post_json(
            "/api/payment/notification",
            &notification(&midtrans_id, "settlement", total, SIGNATURE_SECRET),
        )
        .await?
        .status;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(scenario.order_status(&code).await?, "pending_payment");
    Ok(())
}
