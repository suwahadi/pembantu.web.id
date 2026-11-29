use domain::money::MoneyIdr;
use domain::status::PaymentStatus;
use midtrans::{
    ChargeRequest, Customer, MidtransClient, MidtransConfig, MidtransError, PaymentInstruction,
    PaymentMethod,
};
use serde_json::json;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const BASIC_AUTH_FOR_SERVER_KEY: &str = "Basic c2VydmVyLWtleTo=";

fn config(server: &MockServer) -> MidtransConfig {
    MidtransConfig {
        is_production: false,
        merchant_id: Some("G000000".into()),
        client_key: Some("client-key".into()),
        server_key: "server-key".into(),
        signature_secret_key: Some("signature-secret".into()),
        sanitize: true,
        three_ds: true,
        api_url_override: Some(server.uri()),
    }
}

fn request(method: PaymentMethod) -> Result<ChargeRequest, Box<dyn std::error::Error>> {
    Ok(ChargeRequest {
        order_id: "PBT-261129-ABCDEF-1".into(),
        gross_amount: MoneyIdr::new(3_500_000)?,
        item_id: "PBT-261129-ABCDEF".into(),
        item_name: "Layanan ART / PRT - Siti Aminah untuk kontrak bulanan panjang sekali".into(),
        customer: Customer {
            first_name: "Budi Santoso Wirawan Pratama".into(),
            email: "budi@contoh.id".into(),
            phone: "0812-3456-7890".into(),
        },
        method,
        expiry_minutes: 1440,
    })
}

#[tokio::test]
async fn charges_bca_virtual_account_with_sanitized_payload() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/charge"))
        .and(header("authorization", BASIC_AUTH_FOR_SERVER_KEY))
        .and(body_partial_json(json!({
            "payment_type": "bank_transfer",
            "bank_transfer": { "bank": "bca" },
            "transaction_details": { "order_id": "PBT-261129-ABCDEF-1", "gross_amount": 3500000 },
            "customer_details": { "first_name": "Budi Santoso Wirawan", "phone": "081234567890" },
            "custom_expiry": { "expiry_duration": 1440, "unit": "minute" }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "201",
            "status_message": "Success, Bank Transfer transaction is created",
            "transaction_id": "tx-123",
            "transaction_status": "pending",
            "va_numbers": [{ "bank": "bca", "va_number": "12345678901" }],
            "expiry_time": "2026-11-30 18:00:00"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let client = MidtransClient::new(config(&server))?;
    let response = client.charge(&request(PaymentMethod::Bca)?).await?;
    assert_eq!(response.status, PaymentStatus::Pending);
    assert_eq!(response.transaction_id.as_deref(), Some("tx-123"));
    assert_eq!(
        response.instruction,
        PaymentInstruction::VirtualAccount {
            bank: "bca".into(),
            number: "12345678901".into()
        }
    );
    Ok(())
}

#[tokio::test]
async fn reads_mandiri_and_gopay_instructions() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/charge"))
        .and(body_partial_json(json!({ "payment_type": "echannel" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "201", "transaction_status": "pending", "biller_code": "70012", "bill_key": "990000000001"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v2/charge"))
        .and(body_partial_json(json!({ "payment_type": "gopay" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "201", "transaction_status": "pending",
            "actions": [
                { "name": "generate-qr-code", "method": "GET", "url": "https://api.sandbox.midtrans.com/qr" },
                { "name": "deeplink-redirect", "method": "GET", "url": "gojek://gopay/pay" }
            ]
        })))
        .mount(&server)
        .await;
    let client = MidtransClient::new(config(&server))?;
    let mandiri = client.charge(&request(PaymentMethod::Mandiri)?).await?;
    assert_eq!(
        mandiri.instruction,
        PaymentInstruction::BillPayment {
            biller_code: "70012".into(),
            bill_key: "990000000001".into()
        }
    );
    let gopay = client.charge(&request(PaymentMethod::Gopay)?).await?;
    assert!(matches!(
        gopay.instruction,
        PaymentInstruction::Qris {
            qr_url: Some(_),
            deeplink_url: Some(_)
        }
    ));
    Ok(())
}

#[tokio::test]
async fn rejected_charge_returns_error() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/charge"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "406", "status_message": "The request could not be completed due to a conflict"
        })))
        .mount(&server)
        .await;
    let client = MidtransClient::new(config(&server))?;
    let error = client.charge(&request(PaymentMethod::Bni)?).await.err();
    assert!(
        matches!(error, Some(MidtransError::Rejected { ref status_code, .. }) if status_code == "406")
    );
    Ok(())
}

#[tokio::test]
async fn status_retries_server_errors_and_maps_settlement() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v2/PBT-1-1/status"))
        .respond_with(ResponseTemplate::new(503).set_body_json(json!({ "status_code": "503" })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v2/PBT-1-1/status"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status_code": "200", "order_id": "PBT-1-1", "transaction_status": "settlement",
            "gross_amount": "3500000.00", "transaction_id": "tx-9"
        })))
        .mount(&server)
        .await;
    let client = MidtransClient::new(config(&server))?;
    let status = client.status("PBT-1-1").await?;
    assert_eq!(status.status, Some(PaymentStatus::Settlement));
    assert_eq!(status.gross_amount, Some(MoneyIdr::new(3_500_000)?));
    Ok(())
}

#[tokio::test]
async fn refuses_to_call_without_server_key() -> TestResult {
    let server = MockServer::start().await;
    let mut unconfigured = config(&server);
    unconfigured.server_key = String::new();
    let client = MidtransClient::new(unconfigured)?;
    assert!(matches!(
        client.status("x").await,
        Err(MidtransError::NotConfigured)
    ));
    Ok(())
}
