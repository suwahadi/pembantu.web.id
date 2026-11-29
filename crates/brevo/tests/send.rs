use brevo::{BrevoClient, BrevoError, EmailMessage, Mailbox};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn message() -> EmailMessage {
    EmailMessage {
        sender: Mailbox {
            email: "noreply@pembantu.web.id".to_owned(),
            name: Some("Pembantu".to_owned()),
        },
        to: Mailbox {
            email: "budi@contoh.id".to_owned(),
            name: Some("Budi".to_owned()),
        },
        reply_to: Some("halo@pembantu.web.id".to_owned()),
        subject: "Pembayaran diterima".to_owned(),
        html: "<p>Halo</p>".to_owned(),
        text: "Halo".to_owned(),
    }
}

#[tokio::test]
async fn sends_transactional_email() -> Result<(), Box<dyn std::error::Error>> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/smtp/email"))
        .and(header("api-key", "xkeysib-test"))
        .and(body_partial_json(serde_json::json!({
            "sender": { "email": "noreply@pembantu.web.id", "name": "Pembantu" },
            "to": [{ "email": "budi@contoh.id", "name": "Budi" }],
            "replyTo": { "email": "halo@pembantu.web.id" },
            "subject": "Pembayaran diterima",
            "htmlContent": "<p>Halo</p>",
            "textContent": "Halo"
        })))
        .respond_with(
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({ "messageId": "<abc@smtp-relay>" })),
        )
        .expect(1)
        .mount(&server)
        .await;
    let client = BrevoClient::new("xkeysib-test", Some(&server.uri()))?;
    let id = client.send(&message()).await?;
    assert_eq!(id.as_deref(), Some("<abc@smtp-relay>"));
    Ok(())
}

#[tokio::test]
async fn classifies_failures() -> Result<(), Box<dyn std::error::Error>> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_json(
            serde_json::json!({ "code": "unauthorized", "message": "Key not found" }),
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let client = BrevoClient::new("salah", Some(&server.uri()))?;
    let rejected = client.send(&message()).await;
    assert!(
        matches!(&rejected, Err(BrevoError::Rejected { status: 401, message }) if message == "Key not found")
    );
    assert!(
        rejected
            .as_ref()
            .err()
            .is_some_and(|error| !error.is_retryable())
    );
    let unavailable = client.send(&message()).await;
    assert!(
        unavailable
            .as_ref()
            .err()
            .is_some_and(BrevoError::is_retryable)
    );
    Ok(())
}
