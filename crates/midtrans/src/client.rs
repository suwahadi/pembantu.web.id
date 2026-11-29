use std::time::Duration;

use domain::money::MoneyIdr;
use domain::status::PaymentStatus;
use reqwest::{Method, RequestBuilder};
use serde::Serialize;
use serde_json::{Value, json};

use crate::config::MidtransConfig;
use crate::error::MidtransError;
use crate::method::PaymentMethod;
use crate::notification::{outcome, parse_amount};
use crate::sanitize;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ATTEMPTS: u32 = 3;
const BACKOFF_BASE: Duration = Duration::from_millis(200);
const EXPIRY_UNIT: &str = "minute";
const MANDIRI_BILL_INFO_LABEL: &str = "Pembayaran";
const MANDIRI_BILL_INFO_VALUE: &str = "Pembantu.web.id";
const QR_ACTION: &str = "generate-qr-code";
const DEEPLINK_ACTION: &str = "deeplink-redirect";

#[derive(Debug, Clone)]
pub struct Customer {
    pub first_name: String,
    pub email: String,
    pub phone: String,
}

#[derive(Debug, Clone)]
pub struct ChargeRequest {
    pub order_id: String,
    pub gross_amount: MoneyIdr,
    pub item_id: String,
    pub item_name: String,
    pub customer: Customer,
    pub method: PaymentMethod,
    pub expiry_minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PaymentInstruction {
    VirtualAccount {
        bank: String,
        number: String,
    },
    BillPayment {
        biller_code: String,
        bill_key: String,
    },
    Qris {
        qr_url: Option<String>,
        deeplink_url: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct ChargeResponse {
    pub transaction_id: Option<String>,
    pub status: PaymentStatus,
    pub instruction: PaymentInstruction,
    pub expiry_time: Option<String>,
    pub raw: Value,
}

#[derive(Debug, Clone)]
pub struct StatusResponse {
    pub order_id: String,
    pub status_code: String,
    pub gross_amount: Option<MoneyIdr>,
    pub transaction_id: Option<String>,
    pub status: Option<PaymentStatus>,
    pub raw: Value,
}

#[derive(Debug, Clone)]
pub struct MidtransClient {
    http: reqwest::Client,
    config: MidtransConfig,
}

impl MidtransClient {
    pub fn new(config: MidtransConfig) -> Result<Self, MidtransError> {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self { http, config })
    }

    pub fn config(&self) -> &MidtransConfig {
        &self.config
    }

    pub async fn charge(&self, request: &ChargeRequest) -> Result<ChargeResponse, MidtransError> {
        let body = self.charge_body(request);
        let raw = self
            .send(
                Method::POST,
                "/v2/charge",
                Some(&body),
                RetryPolicy::ConnectOnly,
            )
            .await?;
        let status = raw
            .get("transaction_status")
            .and_then(Value::as_str)
            .and_then(|value| outcome(value, None))
            .unwrap_or(PaymentStatus::Pending);
        Ok(ChargeResponse {
            transaction_id: string_field(&raw, "transaction_id"),
            status,
            instruction: instruction(request.method, &raw)?,
            expiry_time: string_field(&raw, "expiry_time"),
            raw,
        })
    }

    pub async fn status(&self, order_id: &str) -> Result<StatusResponse, MidtransError> {
        let path = format!("/v2/{order_id}/status");
        let raw = self
            .send(Method::GET, &path, None, RetryPolicy::Always)
            .await?;
        Ok(status_response(raw))
    }

    pub async fn cancel(&self, order_id: &str) -> Result<StatusResponse, MidtransError> {
        let path = format!("/v2/{order_id}/cancel");
        let raw = self
            .send(Method::POST, &path, None, RetryPolicy::Always)
            .await?;
        Ok(status_response(raw))
    }

    fn charge_body(&self, request: &ChargeRequest) -> Value {
        let customer = self.customer(&request.customer);
        let item_name = if self.config.sanitize {
            sanitize::truncate(&request.item_name, sanitize::ITEM_NAME_MAX)
        } else {
            request.item_name.clone()
        };
        let mut body = json!({
            "payment_type": request.method.payment_type(),
            "transaction_details": {
                "order_id": request.order_id,
                "gross_amount": request.gross_amount.amount(),
            },
            "customer_details": customer,
            "item_details": [{
                "id": request.item_id,
                "price": request.gross_amount.amount(),
                "quantity": 1,
                "name": item_name,
            }],
            "custom_expiry": {
                "expiry_duration": request.expiry_minutes,
                "unit": EXPIRY_UNIT,
            },
        });
        if let Some(object) = body.as_object_mut() {
            let (key, value) = method_options(request.method);
            object.insert(key.to_owned(), value);
        }
        body
    }

    fn customer(&self, customer: &Customer) -> Value {
        if !self.config.sanitize {
            return json!({ "first_name": customer.first_name, "email": customer.email, "phone": customer.phone });
        }
        json!({
            "first_name": sanitize::truncate(&customer.first_name, sanitize::FIRST_NAME_MAX),
            "email": sanitize::truncate(&customer.email, sanitize::EMAIL_MAX),
            "phone": sanitize::phone(&customer.phone),
        })
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        policy: RetryPolicy,
    ) -> Result<Value, MidtransError> {
        if !self.config.is_configured() {
            return Err(MidtransError::NotConfigured);
        }
        let url = format!("{}{path}", self.config.api_url());
        let mut attempt = 0;
        loop {
            attempt += 1;
            let request = self.request(method.clone(), &url, body);
            match request.send().await {
                Ok(response)
                    if response.status().is_server_error()
                        && policy.retries_server_errors()
                        && attempt < MAX_ATTEMPTS =>
                {
                    tracing::warn!(status = %response.status(), attempt, "Midtrans membalas error server, mencoba lagi");
                }
                Ok(response) => return parse(response).await,
                Err(error) if policy.should_retry(&error) && attempt < MAX_ATTEMPTS => {
                    tracing::warn!(%error, attempt, "koneksi Midtrans gagal, mencoba lagi");
                }
                Err(error) => return Err(error.into()),
            }
            tokio::time::sleep(BACKOFF_BASE * 2_u32.pow(attempt - 1)).await;
        }
    }

    fn request(&self, method: Method, url: &str, body: Option<&Value>) -> RequestBuilder {
        let builder = self
            .http
            .request(method, url)
            .basic_auth(&self.config.server_key, Some(""))
            .header(reqwest::header::ACCEPT, "application/json");
        match body {
            Some(body) => builder.json(body),
            None => builder,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetryPolicy {
    ConnectOnly,
    Always,
}

impl RetryPolicy {
    fn should_retry(self, error: &reqwest::Error) -> bool {
        match self {
            RetryPolicy::ConnectOnly => error.is_connect(),
            RetryPolicy::Always => error.is_connect() || error.is_timeout(),
        }
    }

    fn retries_server_errors(self) -> bool {
        self == RetryPolicy::Always
    }
}

async fn parse(response: reqwest::Response) -> Result<Value, MidtransError> {
    let http_status = response.status();
    let raw: Value = response
        .json()
        .await
        .map_err(|error| MidtransError::InvalidResponse(error.to_string()))?;
    let status_code =
        string_field(&raw, "status_code").unwrap_or_else(|| http_status.as_u16().to_string());
    if !status_code.starts_with('2') {
        return Err(MidtransError::Rejected {
            message: string_field(&raw, "status_message").unwrap_or_default(),
            status_code,
        });
    }
    Ok(raw)
}

fn method_options(method: PaymentMethod) -> (&'static str, Value) {
    match method {
        PaymentMethod::Mandiri => (
            "echannel",
            json!({ "bill_info1": MANDIRI_BILL_INFO_LABEL, "bill_info2": MANDIRI_BILL_INFO_VALUE }),
        ),
        PaymentMethod::Gopay => ("gopay", json!({ "enable_callback": false })),
        bank => ("bank_transfer", json!({ "bank": bank.code() })),
    }
}

fn instruction(method: PaymentMethod, raw: &Value) -> Result<PaymentInstruction, MidtransError> {
    let missing = || {
        MidtransError::InvalidResponse(format!(
            "instruksi pembayaran {} tidak ditemukan",
            method.code()
        ))
    };
    match method {
        PaymentMethod::Mandiri => Ok(PaymentInstruction::BillPayment {
            biller_code: string_field(raw, "biller_code").ok_or_else(missing)?,
            bill_key: string_field(raw, "bill_key").ok_or_else(missing)?,
        }),
        PaymentMethod::Gopay => Ok(PaymentInstruction::Qris {
            qr_url: action_url(raw, QR_ACTION),
            deeplink_url: action_url(raw, DEEPLINK_ACTION),
        }),
        PaymentMethod::Permata => Ok(PaymentInstruction::VirtualAccount {
            bank: method.code().to_owned(),
            number: string_field(raw, "permata_va_number").ok_or_else(missing)?,
        }),
        bank => Ok(PaymentInstruction::VirtualAccount {
            bank: bank.code().to_owned(),
            number: raw
                .get("va_numbers")
                .and_then(Value::as_array)
                .and_then(|numbers| numbers.first())
                .and_then(|entry| string_field(entry, "va_number"))
                .ok_or_else(missing)?,
        }),
    }
}

fn action_url(raw: &Value, name: &str) -> Option<String> {
    raw.get("actions")?
        .as_array()?
        .iter()
        .find(|action| action.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|action| string_field(action, "url"))
}

fn status_response(raw: Value) -> StatusResponse {
    let status = raw
        .get("transaction_status")
        .and_then(Value::as_str)
        .and_then(|value| outcome(value, raw.get("fraud_status").and_then(Value::as_str)));
    StatusResponse {
        order_id: string_field(&raw, "order_id").unwrap_or_default(),
        status_code: string_field(&raw, "status_code").unwrap_or_default(),
        gross_amount: string_field(&raw, "gross_amount").and_then(|value| parse_amount(&value)),
        transaction_id: string_field(&raw, "transaction_id"),
        status,
        raw,
    }
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}
