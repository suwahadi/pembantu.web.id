use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use sqlx::PgPool;
use tower::ServiceExt;
use web::{AppConfig, AppState};

pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Debug)]
pub struct TestApp {
    router: Router,
    cookie: Option<String>,
    state: Option<AppState>,
}

#[derive(Debug)]
pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
}

impl TestResponse {
    pub fn location(&self) -> Option<&str> {
        self.headers
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
    }
}

impl TestApp {
    pub async fn new(pool: PgPool) -> TestResult<Self> {
        Self::with_config(pool, |_| {}).await
    }

    pub async fn with_config(
        pool: PgPool,
        adjust: impl FnOnce(&mut AppConfig),
    ) -> TestResult<Self> {
        db::seed::master_data(&pool).await?;
        web::content_seed::ensure_content(&pool).await?;
        let storage_dir =
            std::env::temp_dir().join(format!("pembantu-test-{}", uuid::Uuid::new_v4()));
        let mut config = AppConfig::for_tests(String::new(), storage_dir);
        adjust(&mut config);
        let store = web::session_store(pool.clone())?;
        let state = AppState::new(pool, config)?;
        state.load_settings().await?;
        Ok(Self {
            router: web::build_router(state.clone(), store),
            cookie: None,
            state: Some(state),
        })
    }

    pub fn new_from(other: &TestApp) -> Self {
        Self {
            router: other.router.clone(),
            cookie: None,
            state: other.state.clone(),
        }
    }

    pub fn state(&self) -> TestResult<AppState> {
        self.state
            .clone()
            .ok_or_else(|| "state tidak tersedia".into())
    }

    pub async fn get(&mut self, path: &str) -> TestResult<TestResponse> {
        let request = self.request("GET", path).body(Body::empty())?;
        self.send(request).await
    }

    pub async fn post_form(
        &mut self,
        path: &str,
        form: &[(&str, &str)],
    ) -> TestResult<TestResponse> {
        let body = encode_form(form);
        let request = self
            .request("POST", path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(body))?;
        self.send(request).await
    }

    pub async fn post_form_with_headers(
        &mut self,
        path: &str,
        form: &[(&str, &str)],
        headers: &[(&str, &str)],
    ) -> TestResult<TestResponse> {
        let mut builder = self
            .request("POST", path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let request = builder.body(Body::from(encode_form(form)))?;
        self.send(request).await
    }

    pub async fn post_multipart(
        &mut self,
        path: &str,
        fields: &[(&str, &str)],
        file: Option<(&str, &[u8])>,
    ) -> TestResult<TestResponse> {
        let boundary = "pembantu-test-boundary";
        let mut body = Vec::new();
        for (name, value) in fields {
            body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
        }
        if let Some((name, bytes)) = file {
            body.extend_from_slice(
                format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"upload.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
            );
            body.extend_from_slice(bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        let request = self
            .request("POST", path)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(body))?;
        self.send(request).await
    }

    pub async fn post_json(
        &mut self,
        path: &str,
        body: &serde_json::Value,
    ) -> TestResult<TestResponse> {
        let request = self
            .request("POST", path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(body)?))?;
        self.send(request).await
    }

    pub async fn login(&mut self, email: &str, password: &str) -> TestResult<TestResponse> {
        self.post_form("/login", &[("email", email), ("password", password)])
            .await
    }

    fn request(&self, method: &str, path: &str) -> axum::http::request::Builder {
        let builder = Request::builder().method(method).uri(path);
        match &self.cookie {
            Some(cookie) => builder.header(header::COOKIE, cookie),
            None => builder,
        }
    }

    async fn send(&mut self, request: Request<Body>) -> TestResult<TestResponse> {
        let response = self.router.clone().oneshot(request).await?;
        let status = response.status();
        let headers = response.headers().clone();
        if let Some(cookie) = headers
            .get(header::SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
        {
            self.cookie = Some(cookie.to_owned());
        }
        let bytes = response.into_body().collect().await?.to_bytes();
        Ok(TestResponse {
            status,
            headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        })
    }
}

fn encode_form(form: &[(&str, &str)]) -> String {
    form.iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            b' ' => "+".to_owned(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

pub fn visitor_registration<'a>(email: &'a str, phone: &'a str) -> Vec<(&'static str, &'a str)> {
    vec![
        ("name", "Budi Santoso"),
        ("email", email),
        ("phone", phone),
        ("password", "rahasia123"),
        ("password_confirmation", "rahasia123"),
        ("role", "visitor"),
        ("terms", "1"),
    ]
}

pub const ADMIN_EMAIL: &str = "admin@contoh.id";
pub const ADMIN_PASSWORD: &str = "admin12345";
pub const DEMO_AGENCY_EMAIL: &str = "agency@demo.pembantu.web.id";
pub const DEMO_PASSWORD: &str = "demo12345";

pub async fn seed_admin_and_demo(pool: &PgPool) -> TestResult {
    let admin_hash = domain::password::hash(ADMIN_PASSWORD)?;
    db::users::create_with_role(
        pool,
        "Admin",
        ADMIN_EMAIL,
        "081200000009",
        &admin_hash,
        domain::role::Role::Admin,
    )
    .await?;
    let demo_hash = domain::password::hash(DEMO_PASSWORD)?;
    db::seed::demo_data(pool, &demo_hash).await?;
    Ok(())
}
