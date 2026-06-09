//! Captcha solver interfaces.

use regex::Regex;
use serde_json::{json, Value};
use tokio::time::{sleep, Duration};

use crate::client::{Client, RequestBody};
use crate::constants::DOMAIN;
use crate::error::{Error, Result};

/// Parsed unlock HTML.
#[derive(Debug, Clone, Default)]
pub struct UnlockHTML {
    /// Authenticity token.
    pub authenticity_token: Option<String>,
    /// Assignment token.
    pub assignment_token: Option<String>,
    /// Needs unlock.
    pub needs_unlock: bool,
    /// Start button present.
    pub start_button: bool,
    /// Finish button present.
    pub finish_button: bool,
    /// Delete button present.
    pub delete_button: bool,
    /// Arkose blob.
    pub blob: Option<String>,
}

/// Captcha solver trait object replacement.
#[derive(Debug, Clone, Default)]
pub struct CaptchaSolver {
    /// Maximum attempts.
    pub max_attempts: usize,
    /// Optional client used by Python-style no-argument methods.
    pub client: Option<Client>,
}

impl CaptchaSolver {
    /// Create a base captcha solver.
    pub fn new(max_attempts: usize) -> Self {
        Self {
            max_attempts,
            client: None,
        }
    }

    /// Attach a client so Python-style no-argument methods can perform IO.
    pub fn with_client(mut self, client: Client) -> Self {
        self.client = Some(client);
        self
    }

    /// Get unlock HTML.
    pub async fn get_unlock_html(&self) -> Result<UnlockHTML> {
        let client = self.client()?;
        self.get_unlock_html_for(client).await
    }

    /// UI metrics.
    pub async fn ui_metrix(&self) -> Result<String> {
        self.client()?._ui_metrics().await
    }

    /// Confirm unlock.
    pub async fn confirm_unlock(&self) -> Result<UnlockHTML> {
        let client = self.client()?;
        let html = self.get_unlock_html_for(client).await?;
        self.confirm_unlock_for(client, &html, None, true).await
    }

    /// Fetch and parse account unlock HTML for an explicit client.
    pub async fn get_unlock_html_for(&self, client: &Client) -> Result<UnlockHTML> {
        get_unlock_html_for_client(client).await
    }

    /// Confirm one unlock step for an explicit client.
    pub async fn confirm_unlock_for(
        &self,
        client: &Client,
        html: &UnlockHTML,
        verification_string: Option<&str>,
        ui_metrics: bool,
    ) -> Result<UnlockHTML> {
        confirm_unlock_for_client(client, html, verification_string, ui_metrics).await
    }

    fn client(&self) -> Result<&Client> {
        self.client
            .as_ref()
            .ok_or_else(|| Error::Interactive("CaptchaSolver has no attached Client".into()))
    }
}

/// Capsolver client.
#[derive(Debug, Clone)]
pub struct Capsolver {
    /// API key.
    pub api_key: String,
    /// Max attempts.
    pub max_attempts: usize,
    /// Poll interval seconds.
    pub get_result_interval: f64,
    /// Whether blob data is sent.
    pub use_blob_data: bool,
}

impl Capsolver {
    /// Maximum unlock attempts, defaulting to Python twikit's 3 when unset.
    pub fn attempts(&self) -> usize {
        self.max_attempts.max(3)
    }

    /// Fetch and parse account unlock HTML.
    pub async fn get_unlock_html_for(&self, client: &Client) -> Result<UnlockHTML> {
        get_unlock_html_for_client(client).await
    }

    /// Confirm one unlock step.
    pub async fn confirm_unlock_for(
        &self,
        client: &Client,
        html: &UnlockHTML,
        verification_string: Option<&str>,
        ui_metrics: bool,
    ) -> Result<UnlockHTML> {
        confirm_unlock_for_client(client, html, verification_string, ui_metrics).await
    }

    /// Fetch account-access ui_metrics object.
    pub async fn ui_metrix_for(&self, client: &Client) -> Result<String> {
        client._ui_metrics().await
    }

    /// Create task.
    pub async fn create_task(&self, task_data: Value) -> Result<Value> {
        Ok(reqwest::Client::new()
            .post(format!("{}/createTask", capsolver_url()))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(&json!({"clientKey": self.api_key, "task": task_data}))
            .send()
            .await?
            .json()
            .await?)
    }

    /// Get task result.
    pub async fn get_task_result(&self, task_id: &str) -> Result<Value> {
        Ok(reqwest::Client::new()
            .post(format!("{}/getTaskResult", capsolver_url()))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .json(&json!({"clientKey": self.api_key, "taskId": task_id}))
            .send()
            .await?
            .json()
            .await?)
    }

    /// Solve funcaptcha.
    pub async fn solve_funcaptcha(&self, blob: &str) -> Result<Value> {
        let mut task = json!({
            "type": "FunCaptchaTaskProxyLess",
            "websiteURL": "https://iframe.arkoselabs.com",
            "websitePublicKey": "0152B4EB-D2DC-460A-89A1-629838B529C9",
            "funcaptchaApiJSSubdomain": "https://client-api.arkoselabs.com"
        });
        if self.use_blob_data {
            task["data"] = json!(format!(r#"{{"blob":"{blob}"}}"#));
        }
        let created = self.create_task(task).await?;
        let task_id = created
            .get("taskId")
            .and_then(Value::as_str)
            .ok_or(Error::Missing("taskId"))?;

        loop {
            sleep(Duration::from_secs_f64(self.get_result_interval.max(0.0))).await;
            let result = self.get_task_result(task_id).await?;
            match result.get("status").and_then(Value::as_str) {
                Some("ready") | Some("failed") => return Ok(result),
                _ => {}
            }
        }
    }
}

async fn get_unlock_html_for_client(client: &Client) -> Result<UnlockHTML> {
    let url = captcha_url();
    let mut headers = client.base_headers();
    headers.insert(
        "Upgrade-Insecure-Requests",
        "1".parse().expect("valid header"),
    );
    let response = client
        .request_raw(reqwest::Method::GET, url, Some(headers), None, None, true)
        .await?;
    let html = response.as_str().unwrap_or("").to_string();
    parse_unlock_html(&html)
}

async fn confirm_unlock_for_client(
    client: &Client,
    html: &UnlockHTML,
    verification_string: Option<&str>,
    ui_metrics: bool,
) -> Result<UnlockHTML> {
    let authenticity_token = html
        .authenticity_token
        .as_deref()
        .ok_or(Error::Missing("authenticity_token"))?;
    let assignment_token = html
        .assignment_token
        .as_deref()
        .ok_or(Error::Missing("assignment_token"))?;

    let mut form = vec![
        ("authenticity_token".into(), authenticity_token.into()),
        ("assignment_token".into(), assignment_token.into()),
        ("lang".into(), "en".into()),
        ("flow".into(), String::new()),
    ];
    let mut params = Vec::new();
    if let Some(value) = verification_string {
        form.push(("verification_string".into(), value.into()));
        form.push(("language_code".into(), "en".into()));
        params.push(("lang".into(), "en".into()));
    }
    if ui_metrics {
        form.push(("ui_metrics".into(), client._ui_metrics().await?));
    }

    let mut headers = client.base_headers();
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        "application/x-www-form-urlencoded"
            .parse()
            .expect("valid header"),
    );
    headers.insert(
        "Upgrade-Insecure-Requests",
        "1".parse().expect("valid header"),
    );
    headers.insert("Referer", captcha_url().parse().expect("valid header"));

    let response = client
        .request_raw(
            reqwest::Method::POST,
            captcha_url(),
            Some(headers),
            if params.is_empty() {
                None
            } else {
                Some(params)
            },
            Some(RequestBody::Form(form)),
            true,
        )
        .await?;
    let html = response.as_str().unwrap_or("").to_string();
    parse_unlock_html(&html)
}

fn captcha_url() -> String {
    if let Ok(base) = std::env::var("TWIKIT_RS_WEB_BASE") {
        return format!("{}/account/access", base.trim_end_matches('/'));
    }
    format!("https://{DOMAIN}/account/access")
}

fn capsolver_url() -> String {
    std::env::var("TWIKIT_RS_CAPSOLVER_BASE")
        .unwrap_or_else(|_| "https://api.capsolver.com".to_string())
        .trim_end_matches('/')
        .to_string()
}

/// Parse account unlock HTML into the fields required by unlock flow.
pub fn parse_unlock_html(html: &str) -> Result<UnlockHTML> {
    Ok(UnlockHTML {
        authenticity_token: input_value(html, "authenticity_token"),
        assignment_token: input_value(html, "assignment_token"),
        needs_unlock: html.contains("id=\"verification_string\"")
            || html.contains("id='verification_string'"),
        start_button: input_value_present(html, "Start"),
        finish_button: input_value_present(html, "Continue to X"),
        delete_button: input_value_present(html, "Delete"),
        blob: arkose_blob(html),
    })
}

fn input_value(html: &str, name: &str) -> Option<String> {
    let pattern = format!(
        r#"(?is)<input\b[^>]*\bname=["']{}["'][^>]*\bvalue=["']([^"']*)["'][^>]*>"#,
        regex::escape(name)
    );
    Regex::new(&pattern)
        .ok()?
        .captures(html)
        .and_then(|captures| captures.get(1))
        .map(|value| value.as_str().to_string())
}

fn input_value_present(html: &str, value: &str) -> bool {
    let pattern = format!(
        r#"(?is)<input\b[^>]*\bvalue=["']{}["'][^>]*>"#,
        regex::escape(value)
    );
    Regex::new(&pattern)
        .map(|regex| regex.is_match(html))
        .unwrap_or(false)
}

fn arkose_blob(html: &str) -> Option<String> {
    let iframe = Regex::new(r#"(?is)<iframe\b[^>]*\bid=["']arkose_iframe["'][^>]*>"#)
        .ok()?
        .find(html)?
        .as_str()
        .to_string();
    let src = Regex::new(r#"\bsrc=["']([^"']+)["']"#)
        .ok()?
        .captures(&iframe)
        .and_then(|captures| captures.get(1))?
        .as_str()
        .to_string();
    src.split("data=").nth(1).map(ToOwned::to_owned)
}
