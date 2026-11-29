pub const PRODUCTION_API_URL: &str = "https://api.midtrans.com";
pub const SANDBOX_API_URL: &str = "https://api.sandbox.midtrans.com";

#[derive(Clone)]
pub struct MidtransConfig {
    pub is_production: bool,
    pub merchant_id: Option<String>,
    pub client_key: Option<String>,
    pub server_key: String,
    pub signature_secret_key: Option<String>,
    pub sanitize: bool,
    pub three_ds: bool,
    pub api_url_override: Option<String>,
}

impl std::fmt::Debug for MidtransConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MidtransConfig")
            .field("is_production", &self.is_production)
            .field("merchant_id", &self.merchant_id)
            .field("client_key_set", &self.client_key.is_some())
            .field("server_key_set", &!self.server_key.is_empty())
            .field(
                "signature_secret_key_set",
                &self.signature_secret_key.is_some(),
            )
            .field("sanitize", &self.sanitize)
            .field("three_ds", &self.three_ds)
            .field("api_url_override", &self.api_url_override)
            .finish()
    }
}

impl MidtransConfig {
    pub fn api_url(&self) -> &str {
        match &self.api_url_override {
            Some(url) => url,
            None if self.is_production => PRODUCTION_API_URL,
            None => SANDBOX_API_URL,
        }
    }

    pub fn signature_secret(&self) -> &str {
        self.signature_secret_key
            .as_deref()
            .filter(|key| !key.is_empty())
            .unwrap_or(&self.server_key)
    }

    pub fn is_configured(&self) -> bool {
        !self.server_key.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> MidtransConfig {
        MidtransConfig {
            is_production: false,
            merchant_id: None,
            client_key: None,
            server_key: "server".into(),
            signature_secret_key: None,
            sanitize: true,
            three_ds: true,
            api_url_override: None,
        }
    }

    #[test]
    fn falls_back_to_server_key_for_signatures() {
        let mut config = config();
        assert_eq!(config.signature_secret(), "server");
        config.signature_secret_key = Some("secret".into());
        assert_eq!(config.signature_secret(), "secret");
    }

    #[test]
    fn picks_api_url_by_environment() {
        let mut config = config();
        assert_eq!(config.api_url(), SANDBOX_API_URL);
        config.is_production = true;
        assert_eq!(config.api_url(), PRODUCTION_API_URL);
        config.api_url_override = Some("http://mock".into());
        assert_eq!(config.api_url(), "http://mock");
    }

    #[test]
    fn debug_output_hides_secrets() {
        let rendered = format!("{:?}", config());
        assert!(!rendered.contains("server\""));
    }
}
