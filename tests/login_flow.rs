use httpmock::prelude::*;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use twikit::ui_metrics::solve_ui_metrics;
use twikit::{Capsolver, CaptchaSolver, Client, Error};

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .expect("env lock")
}

async fn spawn_capsolver_sequence(get_results: Vec<serde_json::Value>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("capsolver test listener");
    let addr = listener.local_addr().expect("capsolver test addr");
    let results = Arc::new(get_results);
    let result_index = Arc::new(AtomicUsize::new(0));

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let results = results.clone();
            let result_index = result_index.clone();
            tokio::spawn(async move {
                let mut buffer = vec![0; 8192];
                let Ok(read) = stream.read(&mut buffer).await else {
                    return;
                };
                let request = String::from_utf8_lossy(&buffer[..read]);
                let body = if request.starts_with("POST /createTask ") {
                    json!({"errorId": 0, "taskId": "task-1"})
                } else if request.starts_with("POST /getTaskResult ") {
                    let index = result_index.fetch_add(1, Ordering::SeqCst);
                    results
                        .get(index)
                        .or_else(|| results.last())
                        .cloned()
                        .unwrap_or_else(|| json!({"errorId": 0, "status": "ready", "solution": {"token": "token-1"}}))
                } else {
                    json!({"errorId": 1, "status": "failed"})
                };
                let body = body.to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes()).await;
            });
        }
    });

    format!("http://{addr}")
}

#[test]
fn solve_ui_metrics_returns_object_without_unsupported() {
    let result = solve_ui_metrics("function abcde() { return ({'rf':{}, 's':'ok'}); }")
        .expect("ui_metrics object");
    assert_eq!(result, r#"{"rf":{}, "s":"ok"}"#);
}

#[tokio::test(flavor = "current_thread")]
async fn login_unlock_and_ui_metrics_do_not_return_unsupported() {
    let _guard = env_lock();
    let server = MockServer::start();
    std::env::set_var("TWIKIT_RS_WEB_BASE", server.base_url());
    let _metrics = server.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("var x = 1;");
    });

    let client = Client::new(Some("en-US".to_string())).expect("client");

    let login_error = client
        .login("user", None, "password")
        .await
        .expect_err("mockless login must fail before success");
    assert!(!matches!(login_error, Error::Unsupported(_)));

    let unlock_error = client
        .unlock()
        .await
        .expect_err("solverless unlock must fail");
    assert!(!matches!(unlock_error, Error::Unsupported(_)));

    let metrics_error = client
        ._ui_metrics()
        .await
        .expect_err("unsupported ui_metrics shape must fail");
    assert!(!matches!(metrics_error, Error::Unsupported(_)));

    std::env::remove_var("TWIKIT_RS_WEB_BASE");
}

#[test]
fn client_builder_accepts_http_and_socks_proxies() {
    for proxy in [
        "http://127.0.0.1:8080",
        "https://127.0.0.1:8443",
        "socks4://127.0.0.1:1080",
        "socks4a://proxy.example:1080",
        "socks5://127.0.0.1:1080",
        "socks5h://proxy.example:1080",
    ] {
        let client = Client::builder()
            .proxy(proxy)
            .build()
            .expect("proxy client");
        assert_eq!(client.proxy().as_deref(), Some(proxy));

        let guest = Client::builder()
            .proxy(proxy)
            .build_guest()
            .expect("proxy guest client");
        assert_eq!(guest.proxy().as_deref(), Some(proxy));
    }
}

#[test]
fn client_builder_rejects_invalid_proxy_scheme() {
    let error = Client::builder()
        .proxy("ftp://127.0.0.1:21")
        .build()
        .expect_err("invalid proxy scheme must fail");

    assert!(matches!(error, Error::Unsupported(_)));
}

#[tokio::test(flavor = "current_thread")]
async fn login_posts_expected_onboarding_sequence() {
    let _guard = env_lock();
    let server = MockServer::start();
    std::env::set_var("TWIKIT_RS_V11_API_BASE", server.base_url());
    std::env::set_var("TWIKIT_RS_WEB_BASE", server.base_url());

    let guest = server.mock(|when, then| {
        when.method(POST).path("/1.1/guest/activate.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"guest_token": "guest-1"}));
    });
    let start = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .query_param("flow_name", "login")
            .header("x-guest-token", "guest-1")
            .body_contains("input_flow_data");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-1", "subtasks": [{"subtask_id": "LoginJsInstrumentationSubtask"}]}));
    });
    let sso = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/sso_init.json")
            .header("x-guest-token", "guest-1")
            .json_body(json!({"provider": "apple"}));
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({}));
    });
    let metrics = server.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("function abcde() { return ({'rf':{}, 's':'ok'}); }");
    });
    let js = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginJsInstrumentationSubtask")
            .body_contains(r#""response":"#)
            .body_contains(r#"\"s\":\"ok\""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-2", "subtasks": [{"subtask_id": "LoginEnterUserIdentifierSSO"}]}));
    });
    let user = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterUserIdentifierSSO")
            .body_contains(r#""result":"user@example.com""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(
                json!({"flow_token": "flow-3", "subtasks": [{"subtask_id": "LoginEnterPassword"}]}),
            );
    });
    let password = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterPassword")
            .body_contains(r#""password":"secret""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-4", "subtasks": [{"subtask_id": "AccountDuplicationCheck"}]}));
    });
    let duplication = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains(r#""subtask_id":"AccountDuplicationCheck""#)
            .body_contains(r#""link":"AccountDuplicationCheck_false""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-5", "subtasks": []}));
    });

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .login("user@example.com", None, "secret")
        .await
        .expect("login sequence");

    guest.assert_hits(1);
    start.assert_hits(1);
    sso.assert_hits(1);
    metrics.assert_hits(1);
    js.assert_hits(1);
    user.assert_hits(1);
    password.assert_hits(1);
    duplication.assert_hits(1);

    std::env::remove_var("TWIKIT_RS_V11_API_BASE");
    std::env::remove_var("TWIKIT_RS_WEB_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn login_handles_alternate_identifier_acid_and_two_factor() {
    let _guard = env_lock();
    let server = MockServer::start();
    std::env::set_var("TWIKIT_RS_V11_API_BASE", server.base_url());
    std::env::set_var("TWIKIT_RS_WEB_BASE", server.base_url());

    let _guest = server.mock(|when, then| {
        when.method(POST).path("/1.1/guest/activate.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"guest_token": "guest-1"}));
    });
    let _start = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .query_param("flow_name", "login");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-1", "subtasks": [{"subtask_id": "LoginJsInstrumentationSubtask"}]}));
    });
    let _sso = server.mock(|when, then| {
        when.method(POST).path("/1.1/onboarding/sso_init.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({}));
    });
    let _metrics = server.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("function abcde() { return ({'rf':{}, 's':'ok'}); }");
    });
    let _js = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginJsInstrumentationSubtask");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-2", "subtasks": [{"subtask_id": "LoginEnterUserIdentifierSSO"}]}));
    });
    let _user = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterUserIdentifierSSO");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-3", "subtasks": [{"subtask_id": "LoginEnterAlternateIdentifierSubtask"}]}));
    });
    let alternate = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains(r#""subtask_id":"LoginEnterAlternateIdentifierSubtask""#)
            .body_contains(r#""text":"email@example.com""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(
                json!({"flow_token": "flow-4", "subtasks": [{"subtask_id": "LoginEnterPassword"}]}),
            );
    });
    let _password = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterPassword");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-5", "subtasks": [{"subtask_id": "LoginAcid"}]}));
    });
    let acid = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains(r#""subtask_id":"LoginAcid""#)
            .body_contains(r#""text":"email@example.com""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-6", "subtasks": [{"subtask_id": "LoginTwoFactorAuthChallenge"}]}));
    });
    let two_factor = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains(r#""subtask_id":"LoginTwoFactorAuthChallenge""#)
            .body_contains(r#""text":"email@example.com""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-7", "subtasks": [{"subtask_id": "AccountDuplicationCheck"}]}));
    });
    let duplication = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains(r#""subtask_id":"AccountDuplicationCheck""#)
            .body_contains(r#""link":"AccountDuplicationCheck_false""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-8", "subtasks": []}));
    });

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .login("user", Some("email@example.com"), "secret")
        .await
        .expect("challenge login sequence");

    alternate.assert_hits(1);
    acid.assert_hits(1);
    two_factor.assert_hits(1);
    duplication.assert_hits(1);

    std::env::remove_var("TWIKIT_RS_V11_API_BASE");
    std::env::remove_var("TWIKIT_RS_WEB_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn login_two_factor_prefers_explicit_verification_code() {
    let _guard = env_lock();
    let server = MockServer::start();
    std::env::set_var("TWIKIT_RS_V11_API_BASE", server.base_url());
    std::env::set_var("TWIKIT_RS_WEB_BASE", server.base_url());

    let _guest = server.mock(|when, then| {
        when.method(POST).path("/1.1/guest/activate.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"guest_token": "guest-1"}));
    });
    let _start = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .query_param("flow_name", "login");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-1", "subtasks": [{"subtask_id": "LoginJsInstrumentationSubtask"}]}));
    });
    let _sso = server.mock(|when, then| {
        when.method(POST).path("/1.1/onboarding/sso_init.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({}));
    });
    let _metrics = server.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("function abcde() { return ({'rf':{}, 's':'ok'}); }");
    });
    let _js = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginJsInstrumentationSubtask");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-2", "subtasks": [{"subtask_id": "LoginEnterUserIdentifierSSO"}]}));
    });
    let _user = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterUserIdentifierSSO");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(
                json!({"flow_token": "flow-3", "subtasks": [{"subtask_id": "LoginEnterPassword"}]}),
            );
    });
    let _password = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterPassword");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-4", "subtasks": [{"subtask_id": "LoginTwoFactorAuthChallenge"}]}));
    });
    let two_factor = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains(r#""subtask_id":"LoginTwoFactorAuthChallenge""#)
            .body_contains(r#""text":"123456""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-5", "subtasks": []}));
    });

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .login_with_verification_code("user", Some("email@example.com"), "secret", Some("123456"))
        .await
        .expect("2fa login sequence");

    two_factor.assert_hits(1);

    std::env::remove_var("TWIKIT_RS_V11_API_BASE");
    std::env::remove_var("TWIKIT_RS_WEB_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn login_acid_without_alternate_identifier_returns_missing_not_interactive() {
    let _guard = env_lock();
    let server = MockServer::start();
    std::env::set_var("TWIKIT_RS_V11_API_BASE", server.base_url());
    std::env::set_var("TWIKIT_RS_WEB_BASE", server.base_url());

    let _guest = server.mock(|when, then| {
        when.method(POST).path("/1.1/guest/activate.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"guest_token": "guest-1"}));
    });
    let _start = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .query_param("flow_name", "login");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-1", "subtasks": [{"subtask_id": "LoginJsInstrumentationSubtask"}]}));
    });
    let _sso = server.mock(|when, then| {
        when.method(POST).path("/1.1/onboarding/sso_init.json");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({}));
    });
    let _metrics = server.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("function abcde() { return ({'rf':{}, 's':'ok'}); }");
    });
    let _js = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginJsInstrumentationSubtask");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-2", "subtasks": [{"subtask_id": "LoginEnterUserIdentifierSSO"}]}));
    });
    let _user = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterUserIdentifierSSO");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(
                json!({"flow_token": "flow-3", "subtasks": [{"subtask_id": "LoginEnterPassword"}]}),
            );
    });
    let _password = server.mock(|when, then| {
        when.method(POST)
            .path("/1.1/onboarding/task.json")
            .body_contains("LoginEnterPassword");
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"flow_token": "flow-4", "subtasks": [{"subtask_id": "LoginAcid"}]}));
    });

    let client = Client::new(Some("en-US".to_string())).expect("client");
    let error = client
        .login("user", None, "secret")
        .await
        .expect_err("acid requires second identifier");
    assert!(matches!(error, Error::Missing("auth_info_2")));

    std::env::remove_var("TWIKIT_RS_V11_API_BASE");
    std::env::remove_var("TWIKIT_RS_WEB_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn base_captcha_solver_uses_attached_client() {
    let _guard = env_lock();
    let server = MockServer::start();
    std::env::set_var("TWIKIT_RS_WEB_BASE", server.base_url());

    let html = r#"
        <form>
          <input name="authenticity_token" value="auth-1">
          <input name="assignment_token" value="assign-1">
          <input value="Start">
        </form>
    "#;
    let get = server.mock(|when, then| {
        when.method(GET).path("/account/access");
        then.status(200)
            .header("content-type", "text/html")
            .body(html);
    });
    let metrics = server.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("function abcde() { return ({'rf':{}, 's':'ok'}); }");
    });
    let post = server.mock(|when, then| {
        when.method(POST)
            .path("/account/access")
            .body_contains("authenticity_token=auth-1")
            .body_contains("assignment_token=assign-1")
            .body_contains("ui_metrics=");
        then.status(200)
            .header("content-type", "text/html")
            .body("<input value=\"Continue to X\">");
    });

    let client = Client::new(Some("en-US".to_string())).expect("client");
    let solver = CaptchaSolver::new(3).with_client(client);
    let unlock_html = solver.get_unlock_html().await.expect("unlock html");
    assert_eq!(unlock_html.authenticity_token.as_deref(), Some("auth-1"));
    let confirmed = solver.confirm_unlock().await.expect("confirm unlock");
    assert!(confirmed.finish_button);

    get.assert_hits(2);
    metrics.assert_hits(1);
    post.assert_hits(1);

    std::env::remove_var("TWIKIT_RS_WEB_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn unlock_handles_delete_start_verification_and_finish_branches() {
    let _guard = env_lock();
    let web = MockServer::start();
    let capsolver = MockServer::start();
    std::env::set_var("TWIKIT_RS_WEB_BASE", web.base_url());
    std::env::set_var("TWIKIT_RS_CAPSOLVER_BASE", capsolver.base_url());

    let _get = web.mock(|when, then| {
        when.method(GET).path("/account/access");
        then.status(200).header("content-type", "text/html").body(
            r#"<input name="authenticity_token" value="auth-1">
               <input name="assignment_token" value="assign-1">
               <input value="Delete">"#,
        );
    });
    let metrics = web.mock(|when, then| {
        when.method(GET)
            .path("/i/js_inst")
            .query_param("c_name", "ui_metrics");
        then.status(200)
            .header("content-type", "text/plain")
            .body("function abcde() { return ({'rf':{}, 's':'ok'}); }");
    });
    let delete = web.mock(|when, then| {
        when.method(POST)
            .path("/account/access")
            .body_contains("assignment_token=assign-1")
            .body_contains("ui_metrics=");
        then.status(200).header("content-type", "text/html").body(
            r#"<input name="authenticity_token" value="auth-2">
               <input name="assignment_token" value="assign-2">
               <input value="Start">"#,
        );
    });
    let start = web.mock(|when, then| {
        when.method(POST)
            .path("/account/access")
            .body_contains("assignment_token=assign-2")
            .body_contains("ui_metrics=");
        then.status(200).header("content-type", "text/html").body(
            r#"<input name="authenticity_token" value="auth-3">
               <input name="assignment_token" value="assign-3">
               <input id="verification_string" value="">
               <iframe id="arkose_iframe" src="https://iframe.arkoselabs.com/?data=blob-1"></iframe>"#,
        );
    });
    let verify = web.mock(|when, then| {
        when.method(POST)
            .path("/account/access")
            .query_param("lang", "en")
            .body_contains("assignment_token=assign-3")
            .body_contains("verification_string=token-1")
            .body_contains("language_code=en");
        then.status(200).header("content-type", "text/html").body(
            r#"<input name="authenticity_token" value="auth-4">
               <input name="assignment_token" value="assign-4">
               <input value="Continue to X">"#,
        );
    });
    let finish = web.mock(|when, then| {
        when.method(POST)
            .path("/account/access")
            .body_contains("assignment_token=assign-4")
            .body_contains("ui_metrics=");
        then.status(200)
            .header("content-type", "text/html")
            .body("<html>home</html>");
    });
    let create_task = capsolver.mock(|when, then| {
        when.method(POST)
            .path("/createTask")
            .body_contains(r#""data":"{\"blob\":\"blob-1\"}""#);
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"errorId": 0, "taskId": "task-1"}));
    });
    let get_result = capsolver.mock(|when, then| {
        when.method(POST)
            .path("/getTaskResult")
            .json_body(json!({"clientKey": "key-1", "taskId": "task-1"}));
        then.status(200)
            .header("content-type", "application/json")
            .json_body(json!({"errorId": 0, "status": "ready", "solution": {"token": "token-1"}}));
    });

    let client = Client::builder()
        .captcha_solver(Capsolver {
            api_key: "key-1".into(),
            max_attempts: 1,
            get_result_interval: 0.0,
            use_blob_data: true,
        })
        .build()
        .expect("client");

    client.unlock().await.expect("unlock flow");

    metrics.assert_hits(3);
    delete.assert_hits(1);
    start.assert_hits(1);
    verify.assert_hits(1);
    finish.assert_hits(1);
    create_task.assert_hits(1);
    get_result.assert_hits(1);

    std::env::remove_var("TWIKIT_RS_WEB_BASE");
    std::env::remove_var("TWIKIT_RS_CAPSOLVER_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn capsolver_polls_pending_until_ready_and_returns_failed() {
    let _guard = env_lock();
    let capsolver_base = spawn_capsolver_sequence(vec![
        json!({"errorId": 0, "status": "processing"}),
        json!({"errorId": 0, "status": "ready", "solution": {"token": "token-1"}}),
    ])
    .await;
    std::env::set_var("TWIKIT_RS_CAPSOLVER_BASE", capsolver_base);

    let solver = Capsolver {
        api_key: "key-1".into(),
        max_attempts: 1,
        get_result_interval: 0.0,
        use_blob_data: false,
    };
    let result = solver
        .solve_funcaptcha("blob-1")
        .await
        .expect("ready result");
    assert_eq!(
        result.pointer("/solution/token").and_then(|v| v.as_str()),
        Some("token-1")
    );

    std::env::remove_var("TWIKIT_RS_CAPSOLVER_BASE");
}

#[tokio::test(flavor = "current_thread")]
async fn unlock_retries_when_capsolver_reports_error_id() {
    let _guard = env_lock();
    let web = MockServer::start();
    std::env::set_var("TWIKIT_RS_WEB_BASE", web.base_url());

    let _get = web.mock(|when, then| {
        when.method(GET).path("/account/access");
        then.status(200).header("content-type", "text/html").body(
            r#"<input name="authenticity_token" value="auth-1">
               <input name="assignment_token" value="assign-1">
               <input id="verification_string" value="">
               <iframe id="arkose_iframe" src="https://iframe.arkoselabs.com/?data=blob-1"></iframe>"#,
        );
    });
    let verify = web.mock(|when, then| {
        when.method(POST)
            .path("/account/access")
            .query_param("lang", "en")
            .body_contains("verification_string=token-2");
        then.status(200)
            .header("content-type", "text/html")
            .body("<html>home</html>");
    });
    let capsolver_base = spawn_capsolver_sequence(vec![
        json!({"errorId": 1, "status": "failed"}),
        json!({"errorId": 0, "status": "ready", "solution": {"token": "token-2"}}),
    ])
    .await;
    std::env::set_var("TWIKIT_RS_CAPSOLVER_BASE", capsolver_base);

    let client = Client::builder()
        .captcha_solver(Capsolver {
            api_key: "key-1".into(),
            max_attempts: 2,
            get_result_interval: 0.0,
            use_blob_data: false,
        })
        .build()
        .expect("client");

    client.unlock().await.expect("unlock retries");

    verify.assert_hits(1);

    std::env::remove_var("TWIKIT_RS_WEB_BASE");
    std::env::remove_var("TWIKIT_RS_CAPSOLVER_BASE");
}
