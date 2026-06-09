//! Async clients for authenticated and guest Twitter/X web API access.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cookie_store::CookieStore;
use data_encoding::BASE32_NOPAD;
use futures_util::FutureExt;
use hmac::{Hmac, Mac};
use percent_encoding::percent_decode_str;
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_TYPE, REFERER, USER_AGENT,
};
use reqwest::{Method, Proxy};
use reqwest_cookie_store::CookieStoreMutex as ReqwestCookieStoreMutex;
use serde_json::{json, Value};
use sha1::Sha1;
use tokio::fs;
use tokio::sync::Mutex;
use tokio::time::sleep;
use url::Url;

use crate::captcha::Capsolver;
use crate::constants::{self, TOKEN};
use crate::endpoints::{self, GqlEndpoint};
use crate::error::{kind_for_status, ApiErrorKind, Error, Result};
use crate::flow::Flow;
use crate::models::{
    BookmarkFolder, Community, CommunityMember, CommunityNote, Group, GroupMessage, List, Location,
    Message, Notification, Place, PlaceTrends, Poll, ScheduledTweet, Trend, Tweet, User,
};
use crate::result::Timeline;
use crate::transaction::ClientTransaction;
use crate::ui_metrics::solve_ui_metrics;
use crate::utils::{build_user_data, find_first, find_values, flatten_params};

type TimelineParser<T> = Arc<dyn Fn(Value, &Client) -> Timeline<T> + Send + Sync>;

#[derive(Debug, Clone, Copy)]
enum GqlPageMethod {
    Get,
    Post,
}

/// Tweet search product.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TweetSearchProduct {
    /// Top search.
    Top,
    /// Latest search.
    Latest,
    /// Media search.
    Media,
}

impl TweetSearchProduct {
    fn as_str(self) -> &'static str {
        match self {
            Self::Top => "Top",
            Self::Latest => "Latest",
            Self::Media => "Media",
        }
    }
}

/// User timeline type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TweetType {
    /// User posts.
    Tweets,
    /// Tweets and replies.
    Replies,
    /// User media.
    Media,
    /// User likes.
    Likes,
}

fn search_tweet_variables(
    query: String,
    product: TweetSearchProduct,
    count: i64,
    cursor: Option<String>,
) -> Value {
    let mut variables = json!({
        "rawQuery": query,
        "count": count,
        "querySource": "typed_query",
        "product": product.as_str()
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn user_tweets_variables(user_id: String, count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({
        "userId": user_id,
        "count": count,
        "includePromotedContent": true,
        "withQuickPromoteEligibilityTweetFields": true,
        "withVoice": true,
        "withV2Timeline": true
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn user_highlights_variables(user_id: String, count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({
        "userId": user_id,
        "count": count,
        "includePromotedContent": true,
        "withVoice": true
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn home_timeline_variables(
    count: i64,
    seen_tweet_ids: Vec<String>,
    cursor: Option<String>,
) -> Value {
    let mut variables = json!({
        "count": count,
        "includePromotedContent": true,
        "latestControlAvailable": true,
        "requestContext": "launch",
        "withCommunity": true,
        "seenTweetIds": seen_tweet_ids
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn search_user_variables(query: String, count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({
        "rawQuery": query,
        "count": count,
        "querySource": "typed_query",
        "product": "People"
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn bookmarks_variables(count: i64, folder_id: Option<String>, cursor: Option<String>) -> Value {
    let mut variables = json!({"count": count, "includePromotedContent": false});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    if let Some(folder_id) = folder_id {
        variables["bookmark_collection_id"] = folder_id.into();
    }
    variables
}

fn id_count_variables(
    id_key: &'static str,
    id: String,
    count: i64,
    cursor: Option<String>,
) -> Value {
    let mut variables = json!({id_key: id, "count": count});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn friendship_variables(user_id: String, count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({"userId": user_id, "count": count, "includePromotedContent": false});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn tweet_engagement_variables(tweet_id: String, count: i64, cursor: Option<String>) -> Value {
    let mut variables =
        json!({"tweetId": tweet_id, "count": count, "includePromotedContent": true});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn tweet_detail_variables(tweet_id: String, cursor: Option<String>) -> Value {
    let mut variables = json!({
        "focalTweetId": tweet_id,
        "with_rux_injections": false,
        "includePromotedContent": true,
        "withCommunity": true,
        "withQuickPromoteEligibilityTweetFields": true,
        "withBirdwatchNotes": true,
        "withVoice": true,
        "withV2Timeline": true
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn count_variables(count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({"count": count});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn communities_variables(count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({"count": count, "withCommunity": true});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn community_tweets_variables(
    community_id: String,
    ranking_mode: String,
    count: i64,
    cursor: Option<String>,
) -> Value {
    let mut variables = json!({
        "communityId": community_id,
        "count": count,
        "withCommunity": true,
        "rankingMode": ranking_mode
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn community_search_tweet_variables(
    community_id: String,
    query: String,
    count: i64,
    cursor: Option<String>,
) -> Value {
    let mut variables = json!({
        "count": count,
        "query": query,
        "communityId": community_id,
        "includePromotedContent": false,
        "withBirdwatchNotes": true,
        "withVoice": false,
        "isListMemberTargetUserId": "0",
        "withCommunity": false,
        "withSafetyModeUserFields": true
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn search_list_variables(query: String, count: i64, cursor: Option<String>) -> Value {
    let mut variables = json!({
        "rawQuery": query,
        "count": count,
        "querySource": "typed_query",
        "product": "Lists"
    });
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn search_community_variables(query: String, cursor: Option<String>) -> Value {
    let mut variables = json!({"query": query});
    if let Some(cursor) = cursor {
        variables["cursor"] = cursor.into();
    }
    variables
}

fn friendship_params(
    user_id: Option<String>,
    screen_name: Option<String>,
    count: i64,
    cursor: Option<String>,
) -> Vec<(String, String)> {
    let mut params = vec![("count".into(), count.to_string())];
    if let Some(user_id) = user_id {
        params.push(("user_id".into(), user_id));
    }
    if let Some(screen_name) = screen_name {
        params.push(("screen_name".into(), screen_name));
    }
    if let Some(cursor) = cursor {
        params.push(("cursor".into(), cursor));
    }
    params
}

fn create_tweet_variables(
    text: String,
    media_entities: Vec<Value>,
    options: CreateTweetOptions,
) -> Value {
    let mut variables = json!({
        "tweet_text": text,
        "dark_request": false,
        "media": {"media_entities": media_entities, "possibly_sensitive": false},
        "semantic_annotation_ids": []
    });
    if let Some(poll_uri) = options.poll_uri {
        variables["card_uri"] = poll_uri.into();
    }
    if let Some(reply_to) = options.reply_to {
        variables["reply"] =
            json!({"in_reply_to_tweet_id": reply_to, "exclude_reply_user_ids": []});
    }
    if let Some(conversation_control) = options.conversation_control {
        variables["conversation_control"] = json!({"mode": conversation_control.limit_mode()});
    }
    if let Some(attachment_url) = options.attachment_url {
        variables["attachment_url"] = attachment_url.into();
    }
    if let Some(community_id) = options.community_id {
        variables["semantic_annotation_ids"] =
            json!([{"entity_id": community_id, "group_id": "8", "domain_id": "31"}]);
        variables["broadcast"] = options.share_with_followers.into();
    }
    if let Some(richtext_options) = options.richtext_options {
        variables["richtext_options"] = json!({"richtext_tags": richtext_options});
    }
    if let Some(edit_tweet_id) = options.edit_tweet_id {
        variables["edit_options"] = json!({"previous_tweet_id": edit_tweet_id});
    }
    variables
}

/// Media source for upload.
#[derive(Debug, Clone)]
pub enum MediaSource {
    /// Read bytes from a file path.
    Path(std::path::PathBuf),
    /// Upload in-memory bytes.
    Bytes(Vec<u8>),
}

impl From<Vec<u8>> for MediaSource {
    fn from(value: Vec<u8>) -> Self {
        Self::Bytes(value)
    }
}

impl From<&[u8]> for MediaSource {
    fn from(value: &[u8]) -> Self {
        Self::Bytes(value.to_vec())
    }
}

impl From<std::path::PathBuf> for MediaSource {
    fn from(value: std::path::PathBuf) -> Self {
        Self::Path(value)
    }
}

impl From<&Path> for MediaSource {
    fn from(value: &Path) -> Self {
        Self::Path(value.to_path_buf())
    }
}

/// Options for media upload.
#[derive(Debug, Clone, Default)]
pub struct UploadMediaOptions {
    /// Wait for async processing completion.
    pub wait_for_completion: bool,
    /// Status check interval. If absent, X-provided `check_after_secs` is used.
    pub status_check_interval: Option<Duration>,
    /// MIME type override.
    pub media_type: Option<String>,
    /// Media category such as `tweet_image`, `tweet_video`, `tweet_gif`.
    pub media_category: Option<String>,
    /// Use upload2 endpoint for long videos.
    pub is_long_video: bool,
}

/// Conversation reply controls for tweet creation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationControl {
    /// Limit replies to followers.
    Followers,
    /// Limit replies to verified users.
    Verified,
    /// Limit replies to mentioned users.
    Mentioned,
}

impl ConversationControl {
    fn limit_mode(self) -> &'static str {
        match self {
            Self::Followers => "Community",
            Self::Verified => "Verified",
            Self::Mentioned => "ByInvitation",
        }
    }
}

/// Options for creating a tweet.
#[derive(Debug, Clone, Default)]
pub struct CreateTweetOptions {
    /// Uploaded media ids to attach.
    pub media_ids: Vec<String>,
    /// Poll card URI from `create_poll`.
    pub poll_uri: Option<String>,
    /// Tweet id to reply to.
    pub reply_to: Option<String>,
    /// Reply control mode.
    pub conversation_control: Option<ConversationControl>,
    /// Tweet URL to quote.
    pub attachment_url: Option<String>,
    /// Community id to post into.
    pub community_id: Option<String>,
    /// Broadcast community tweet to followers.
    pub share_with_followers: bool,
    /// Use note tweet creation endpoint.
    pub is_note_tweet: bool,
    /// Rich text tags payload.
    pub richtext_options: Option<Value>,
    /// Previous tweet id for edit.
    pub edit_tweet_id: Option<String>,
}

/// Options matching Python twikit login keyword arguments.
#[derive(Debug, Clone)]
pub struct LoginOptions {
    /// TOTP secret used to compute a 2FA code automatically.
    pub totp_secret: Option<String>,
    /// Cookie file to load before login and save after successful login.
    pub cookies_file: Option<std::path::PathBuf>,
    /// Submit ui_metrics instrumentation during login.
    pub enable_ui_metrics: bool,
    /// Explicit verification/challenge code. Takes precedence over TOTP.
    pub verification_code: Option<String>,
}

impl LoginOptions {
    fn ui_metrics_enabled(&self) -> bool {
        self.enable_ui_metrics
    }
}

impl Default for LoginOptions {
    fn default() -> Self {
        Self {
            totp_secret: None,
            cookies_file: None,
            enable_ui_metrics: true,
            verification_code: None,
        }
    }
}

/// Raw request options for Python parity.
pub struct RequestOptions {
    /// Extra request headers.
    pub headers: Option<HeaderMap>,
    /// Query parameters.
    pub params: Option<Vec<(String, String)>>,
    /// Request body.
    pub body: Option<RequestBody>,
    /// Retry once via `unlock` when account locked and a captcha solver exists.
    pub auto_unlock: bool,
    /// Raise mapped API errors.
    pub raise_exception: bool,
}

impl Default for RequestOptions {
    fn default() -> Self {
        Self {
            headers: None,
            params: None,
            body: None,
            auto_unlock: true,
            raise_exception: true,
        }
    }
}

/// Options for geo search.
#[derive(Debug, Clone, Default)]
pub struct SearchGeoOptions {
    /// Free-form query.
    pub query: Option<String>,
    /// Latitude.
    pub lat: Option<f64>,
    /// Longitude.
    pub long: Option<f64>,
    /// IP address fallback.
    pub ip: Option<String>,
    /// Minimum place granularity.
    pub granularity: Option<String>,
    /// Maximum results.
    pub max_results: Option<i64>,
}

/// Options for guide trends.
#[derive(Debug, Clone)]
pub struct TrendsOptions {
    /// Retry once when the guide response contains no trend entries.
    pub retry: bool,
    /// Additional v1.1 guide query parameters.
    pub additional_request_params: Vec<(String, String)>,
}

impl Default for TrendsOptions {
    fn default() -> Self {
        Self {
            retry: true,
            additional_request_params: Vec::new(),
        }
    }
}

/// Raw HTTP/API response for Python tuple-style parity.
#[derive(Debug, Clone)]
pub struct RawApiResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response headers.
    pub headers: HeaderMap,
    /// Raw response body.
    pub body: String,
    /// Parsed JSON when available.
    pub json: Option<Value>,
}

/// Rich TweetDetail result matching Python's local tweet thread assembly.
#[derive(Debug)]
pub struct TweetDetail {
    /// Focal tweet.
    pub tweet: Tweet,
    /// Tweets this tweet replies to, when present in detail response.
    pub reply_to: Vec<Tweet>,
    /// Direct replies to the focal tweet.
    pub replies: Timeline<Tweet>,
    /// Related tweets from TweetDetail.
    pub related_tweets: Vec<Tweet>,
    /// Self-thread tweets.
    pub thread: Vec<Tweet>,
    /// Raw response JSON.
    pub raw: Value,
}

/// Raw request body used by low-level clients.
pub enum RequestBody {
    /// JSON request body.
    Json(Value),
    /// Form-urlencoded request body.
    Form(Vec<(String, String)>),
    /// Multipart request body.
    Multipart(reqwest::multipart::Form),
}

impl RequestBody {
    fn try_clone_replayable(&self) -> Option<Self> {
        match self {
            Self::Json(value) => Some(Self::Json(value.clone())),
            Self::Form(values) => Some(Self::Form(values.clone())),
            Self::Multipart(_) => None,
        }
    }
}

/// Client builder.
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    language: Option<String>,
    proxy: Option<String>,
    user_agent: String,
    captcha_solver: Option<Capsolver>,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            language: Some("en-US".into()),
            proxy: None,
            user_agent: constants::DEFAULT_USER_AGENT.into(),
            captcha_solver: None,
        }
    }
}

impl ClientBuilder {
    /// Set language header.
    pub fn language(mut self, language: impl Into<Option<String>>) -> Self {
        self.language = language.into();
        self
    }

    /// Set HTTP/SOCKS proxy URL.
    pub fn proxy(mut self, proxy: impl Into<String>) -> Self {
        let proxy = proxy.into();
        self.proxy = (!proxy.trim().is_empty()).then_some(proxy);
        self
    }

    /// Set user agent.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Set captcha solver used by account unlock.
    pub fn captcha_solver(mut self, captcha_solver: Capsolver) -> Self {
        self.captcha_solver = Some(captcha_solver);
        self
    }

    /// Build authenticated client.
    pub fn build(self) -> Result<Client> {
        let inner = InnerClient::new(self.language, self.proxy, self.user_agent, None)?;
        Ok(Client {
            inner,
            captcha_solver: self.captcha_solver,
        })
    }

    /// Build guest client.
    pub fn build_guest(mut self) -> Result<GuestClient> {
        if self.user_agent == constants::DEFAULT_USER_AGENT {
            self.user_agent = constants::DEFAULT_GUEST_USER_AGENT.into();
        }
        let inner = InnerClient::new(self.language, self.proxy, self.user_agent, None)?;
        Ok(GuestClient { inner })
    }
}

#[derive(Clone)]
struct InnerClient {
    http: reqwest::Client,
    cookie_store: Arc<ReqwestCookieStoreMutex>,
    language: Option<String>,
    user_agent: String,
    token: String,
    proxy: Option<String>,
    guest_token: Option<String>,
    transaction: Arc<Mutex<ClientTransaction>>,
    act_as: Option<String>,
}

impl std::fmt::Debug for InnerClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InnerClient")
            .field("language", &self.language)
            .field("user_agent", &self.user_agent)
            .field("proxy", &self.proxy)
            .field("guest_token", &self.guest_token)
            .field("act_as", &self.act_as)
            .finish_non_exhaustive()
    }
}

fn validate_proxy_url(proxy: &str) -> Result<()> {
    if let Ok(url) = Url::parse(proxy) {
        match url.scheme() {
            "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h" => Ok(()),
            scheme => Err(Error::Unsupported(format!(
                "unsupported proxy scheme: {scheme}; expected http, https, socks4, socks4a, socks5, or socks5h"
            ))),
        }
    } else {
        // Match reqwest's host:port behavior: it treats a URL without a scheme
        // as an HTTP proxy by retrying with `http://`.
        Ok(())
    }
}

impl InnerClient {
    fn build_http(
        cookie_store: Arc<ReqwestCookieStoreMutex>,
        user_agent: &str,
        proxy: Option<&str>,
    ) -> Result<reqwest::Client> {
        if let Some(proxy) = proxy {
            validate_proxy_url(proxy)?;
        }
        let mut builder = reqwest::Client::builder()
            .cookie_provider(cookie_store)
            .user_agent(user_agent.to_owned());
        if let Some(proxy) = proxy {
            let parsed = Url::parse(proxy)?;
            let proxy_config = match parsed.scheme() {
                "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h" => {
                    Proxy::all(proxy)?
                }
                _ => Proxy::http(proxy)?,
            };
            builder = builder.proxy(proxy_config);
        }
        Ok(builder.build()?)
    }

    fn new(
        language: Option<String>,
        proxy: Option<String>,
        user_agent: String,
        guest_token: Option<String>,
    ) -> Result<Self> {
        let cookie_store = Arc::new(ReqwestCookieStoreMutex::new(CookieStore::default()));
        let http = Self::build_http(cookie_store.clone(), &user_agent, proxy.as_deref())?;
        Ok(Self {
            http,
            cookie_store,
            language,
            user_agent,
            token: TOKEN.into(),
            proxy,
            guest_token,
            transaction: Arc::new(Mutex::new(ClientTransaction::new())),
            act_as: None,
        })
    }

    fn set_proxy(&mut self, proxy: Option<String>) -> Result<()> {
        let http = Self::build_http(
            self.cookie_store.clone(),
            &self.user_agent,
            proxy.as_deref(),
        )?;
        self.http = http;
        self.proxy = proxy;
        Ok(())
    }

    pub(crate) fn base_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", self.token)).expect("valid bearer token"),
        );
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(REFERER, HeaderValue::from_static("https://x.com"));
        headers.insert(
            USER_AGENT,
            HeaderValue::from_str(&self.user_agent).expect("valid user agent"),
        );
        headers.insert("X-Twitter-Active-User", HeaderValue::from_static("yes"));

        if let Some(language) = &self.language {
            if let Ok(value) = HeaderValue::from_str(language) {
                headers.insert(ACCEPT_LANGUAGE, value.clone());
                headers.insert("X-Twitter-Client-Language", value);
            }
        }
        if let Some(token) = &self.guest_token {
            if let Ok(value) = HeaderValue::from_str(token) {
                headers.insert("X-Guest-Token", value);
            }
        }
        if let Ok(guard) = self.cookie_store.lock() {
            if let Some(token) = guard
                .iter_unexpired()
                .find(|cookie| cookie.name() == "ct0")
                .map(|cookie| cookie.value().to_string())
            {
                if let Ok(value) = HeaderValue::from_str(&token) {
                    headers.insert("X-Csrf-Token", value);
                }
            }
        }
        if let Some(act_as) = &self.act_as {
            if let Ok(value) = HeaderValue::from_str(act_as) {
                headers.insert(
                    "X-Twitter-Auth-Type",
                    HeaderValue::from_static("OAuth2Session"),
                );
                headers.insert("X-Act-As-User-Id", value);
            }
        }
        headers
    }

    fn remove_duplicate_ct0_cookie(&self) -> Result<()> {
        let mut guard = self
            .cookie_store
            .lock()
            .map_err(|e| Error::Cookie(e.to_string()))?;
        let duplicate_keys: Vec<(String, String)> = guard
            .iter_any()
            .filter(|cookie| cookie.name() == "ct0")
            .filter_map(|cookie| {
                Some((
                    cookie.domain.as_cow()?.into_owned(),
                    cookie.path.as_ref().to_owned(),
                ))
            })
            .skip(1)
            .collect();

        for (domain, path) in duplicate_keys {
            guard.remove(&domain, &path, "ct0");
        }
        Ok(())
    }

    fn twid_user_id(&self) -> Result<Option<String>> {
        let guard = self
            .cookie_store
            .lock()
            .map_err(|e| Error::Cookie(e.to_string()))?;
        let Some(twid) = guard
            .iter_unexpired()
            .find(|cookie| cookie.name() == "twid")
            .map(|cookie| cookie.value().to_string())
        else {
            return Ok(None);
        };
        let decoded = percent_decode_str(&twid).decode_utf8_lossy();
        Ok(decoded
            .strip_prefix("u=")
            .filter(|id| id.chars().all(|ch| ch.is_ascii_digit()))
            .map(ToOwned::to_owned))
    }

    pub(crate) async fn request(
        &self,
        method: Method,
        url: String,
        headers: Option<HeaderMap>,
        params: Option<Vec<(String, String)>>,
        body: Option<RequestBody>,
        raise_exception: bool,
    ) -> Result<Value> {
        let parsed = Url::parse(&url)?;
        let mut merged = self.base_headers();
        if let Some(extra) = headers {
            merged.extend(extra);
        }
        let tid = {
            let mut transaction = self.transaction.lock().await;
            let path = parsed.path().to_owned();
            if !transaction.is_initialized() {
                let init_headers = merged.clone();
                let http = self.http.clone();
                let _ = transaction.init(&http, init_headers).await;
            }
            transaction.generate(method.as_str(), &path)
        };
        merged.insert(
            "X-Client-Transaction-Id",
            HeaderValue::from_str(&tid).expect("transaction id is header-safe"),
        );

        let mut req = self.http.request(method, parsed).headers(merged);
        if let Some(params) = params {
            req = req.query(&params);
        }
        if let Some(body) = body {
            req = match body {
                RequestBody::Json(json_body) => req.json(&json_body),
                RequestBody::Form(form) => req.form(&form),
                RequestBody::Multipart(multipart) => req.multipart(multipart),
            };
        }

        let response = req.send().await?;
        let _ = self.remove_duplicate_ct0_cookie();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let text = response.text().await?;
        let json = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text.clone()));

        if let Some(kind) = api_error_from_json(&json) {
            if raise_exception {
                return Err(Error::Api {
                    kind,
                    status,
                    headers: Box::new(headers),
                    body: text,
                    json: Some(json),
                });
            }
        }

        if status >= 400 && raise_exception {
            return Err(Error::Api {
                kind: kind_for_status(status),
                status,
                headers: Box::new(headers),
                body: text,
                json: if json.is_string() { None } else { Some(json) },
            });
        }

        Ok(json)
    }

    pub(crate) async fn request_response(
        &self,
        method: Method,
        url: String,
        headers: Option<HeaderMap>,
        params: Option<Vec<(String, String)>>,
        body: Option<RequestBody>,
    ) -> Result<RawApiResponse> {
        let parsed = Url::parse(&url)?;
        let mut merged = self.base_headers();
        if let Some(extra) = headers {
            merged.extend(extra);
        }
        let tid = {
            let mut transaction = self.transaction.lock().await;
            let path = parsed.path().to_owned();
            if !transaction.is_initialized() {
                let init_headers = merged.clone();
                let http = self.http.clone();
                let _ = transaction.init(&http, init_headers).await;
            }
            transaction.generate(method.as_str(), &path)
        };
        merged.insert(
            "X-Client-Transaction-Id",
            HeaderValue::from_str(&tid).expect("transaction id is header-safe"),
        );

        let mut req = self.http.request(method, parsed).headers(merged);
        if let Some(params) = params {
            req = req.query(&params);
        }
        if let Some(body) = body {
            req = match body {
                RequestBody::Json(json_body) => req.json(&json_body),
                RequestBody::Form(form) => req.form(&form),
                RequestBody::Multipart(multipart) => req.multipart(multipart),
            };
        }

        let response = req.send().await?;
        let _ = self.remove_duplicate_ct0_cookie();
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response.text().await?;
        let json = serde_json::from_str::<Value>(&body).ok();
        Ok(RawApiResponse {
            status,
            headers,
            body,
            json,
        })
    }

    async fn gql_get(
        &self,
        endpoint: GqlEndpoint,
        variables: Value,
        features: Option<Value>,
        extra_params: Option<Value>,
    ) -> Result<Value> {
        let mut params = vec![("variables".to_string(), variables)];
        if let Some(features) = features {
            params.push(("features".to_string(), features));
        }
        if let Some(Value::Object(map)) = extra_params {
            for (k, v) in map {
                params.push((k, v));
            }
        }
        let params = flatten_params(&params)?;
        let json = self
            .request(Method::GET, endpoint.url(), None, Some(params), None, true)
            .await?;
        Ok(json)
    }

    async fn gql_post(
        &self,
        endpoint: GqlEndpoint,
        variables: Value,
        features: Option<Value>,
        extra_data: Option<Value>,
    ) -> Result<Value> {
        let mut body = json!({
            "variables": variables,
            "queryId": endpoint.query_id
        });
        if let Some(features) = features {
            body["features"] = features;
        }
        if let (Some(obj), Some(extra)) = (
            body.as_object_mut(),
            extra_data.and_then(|v| v.as_object().cloned()),
        ) {
            obj.extend(extra);
        }
        let json = self
            .request(
                Method::POST,
                endpoint.url(),
                None,
                None,
                Some(RequestBody::Json(body)),
                true,
            )
            .await?;
        Ok(json)
    }
}

fn api_error_from_json(json: &Value) -> Option<ApiErrorKind> {
    let first_error = json
        .get("errors")
        .and_then(Value::as_array)
        .and_then(|errors| errors.first())?;
    let code = first_error.get("code").and_then(Value::as_i64)?;
    let message = first_error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    match code {
        37 | 64 if message.contains("suspend") => Some(ApiErrorKind::AccountSuspended),
        50 => Some(ApiErrorKind::UserNotFound),
        63 => Some(ApiErrorKind::UserUnavailable),
        144 => Some(ApiErrorKind::TweetNotAvailable),
        187 => Some(ApiErrorKind::DuplicateTweet),
        324 => Some(ApiErrorKind::InvalidMedia),
        326 => Some(ApiErrorKind::AccountLocked),
        _ => None,
    }
}

fn login_start_data() -> Value {
    serde_json::from_str(
        r#"{
            "input_flow_data": {
                "flow_context": {
                    "debug_overrides": {},
                    "start_location": {"location": "splash_screen"}
                }
            },
            "subtask_versions": {
                "action_list": 2,
                "alert_dialog": 1,
                "app_download_cta": 1,
                "check_logged_in_account": 1,
                "choice_selection": 3,
                "contacts_live_sync_permission_prompt": 0,
                "cta": 7,
                "email_verification": 2,
                "end_flow": 1,
                "enter_date": 1,
                "enter_email": 2,
                "enter_password": 5,
                "enter_phone": 2,
                "enter_recaptcha": 1,
                "enter_text": 5,
                "enter_username": 2,
                "generic_urt": 3,
                "in_app_notification": 1,
                "interest_picker": 3,
                "js_instrumentation": 1,
                "menu_dialog": 1,
                "notifications_permission_prompt": 2,
                "open_account": 2,
                "open_home_timeline": 1,
                "open_link": 1,
                "phone_verification": 4,
                "privacy_options": 1,
                "security_key": 3,
                "select_avatar": 4,
                "select_banner": 2,
                "settings_list": 7,
                "show_code": 1,
                "sign_up": 2,
                "sign_up_review": 4,
                "tweet_selection_urt": 1,
                "update_users": 1,
                "upload_media": 1,
                "user_recommendations_list": 4,
                "user_recommendations_urt": 1,
                "wait_spinner": 3,
                "web_modal": 1
            }
        }"#,
    )
    .expect("valid login start data")
}

fn ensure_login_not_denied(flow: &Flow) -> Result<()> {
    if flow.task_id() == Some("DenyLoginSubtask") {
        return Err(Error::Interactive(
            flow_secondary_text(flow).unwrap_or("login denied").into(),
        ));
    }
    Ok(())
}

fn flow_secondary_text(flow: &Flow) -> Option<&str> {
    fn walk(value: &Value) -> Option<&str> {
        match value {
            Value::Object(map) => {
                if let Some(text) = map
                    .get("secondary_text")
                    .and_then(|value| value.get("text"))
                    .and_then(Value::as_str)
                {
                    return Some(text);
                }
                map.values().find_map(walk)
            }
            Value::Array(values) => values.iter().find_map(walk),
            _ => None,
        }
    }
    flow.response.as_ref().and_then(walk)
}

async fn submit_login_text(
    flow: &mut Flow,
    client: &Client,
    subtask_id: &str,
    text: &str,
) -> Result<()> {
    flow.execute_task(
        client,
        Some(json!({
            "subtask_id": subtask_id,
            "enter_text": {
                "text": text,
                "link": "next_link"
            }
        })),
        None,
        None,
    )
    .await
}

async fn complete_account_duplication_check(flow: &mut Flow, client: &Client) -> Result<()> {
    if flow.task_id() == Some("AccountDuplicationCheck") {
        flow.execute_task(
            client,
            Some(json!({
                "subtask_id": "AccountDuplicationCheck",
                "check_logged_in_account": {
                    "link": "AccountDuplicationCheck_false"
                }
            })),
            None,
            None,
        )
        .await?;
    }
    Ok(())
}

/// Authenticated Twitter/X client.
#[derive(Debug, Clone)]
pub struct Client {
    inner: InnerClient,
    captcha_solver: Option<Capsolver>,
}

impl Client {
    fn pageable_gql_timeline<T, F>(
        &self,
        raw: Value,
        method: GqlPageMethod,
        endpoint: GqlEndpoint,
        features: Option<Value>,
        build_variables: F,
        parse: fn(Value, &Client) -> Timeline<T>,
    ) -> Timeline<T>
    where
        T: 'static,
        F: Fn(String) -> Value + Clone + Send + Sync + 'static,
    {
        let parser: TimelineParser<T> = Arc::new(parse);
        let build_variables: Arc<dyn Fn(String) -> Value + Send + Sync> = Arc::new(build_variables);
        self.pageable_gql_timeline_from_parser(
            raw,
            method,
            endpoint,
            features,
            build_variables,
            parser,
        )
    }

    fn pageable_gql_timeline_from_parser<T>(
        &self,
        raw: Value,
        method: GqlPageMethod,
        endpoint: GqlEndpoint,
        features: Option<Value>,
        build_variables: Arc<dyn Fn(String) -> Value + Send + Sync>,
        parse: TimelineParser<T>,
    ) -> Timeline<T>
    where
        T: 'static,
    {
        let fetch = {
            let client = self.clone();
            let parser = parse.clone();
            let build_variables = build_variables.clone();
            let features = features.clone();
            Arc::new(move |cursor: String| {
                let client = client.clone();
                let parser = parser.clone();
                let build_variables = build_variables.clone();
                let features = features.clone();
                async move {
                    let raw = match method {
                        GqlPageMethod::Get => {
                            client
                                .inner
                                .gql_get(endpoint, build_variables(cursor), features.clone(), None)
                                .await?
                        }
                        GqlPageMethod::Post => {
                            client
                                .inner
                                .gql_post(endpoint, build_variables(cursor), features.clone(), None)
                                .await?
                        }
                    };
                    Ok(client.pageable_gql_timeline_from_parser(
                        raw,
                        method,
                        endpoint,
                        features,
                        build_variables,
                        parser,
                    ))
                }
                .boxed()
            })
        };
        parse(raw, self).with_page_fetchers(Some(fetch.clone()), Some(fetch))
    }

    async fn search_timeline_raw(
        &self,
        variables: Value,
        features: Option<Value>,
    ) -> Result<(Value, GqlEndpoint)> {
        match self
            .inner
            .gql_post(
                endpoints::SEARCH_TIMELINE,
                variables.clone(),
                features.clone(),
                None,
            )
            .await
        {
            Ok(raw) => Ok((raw, endpoints::SEARCH_TIMELINE)),
            Err(Error::Api {
                kind: ApiErrorKind::NotFound,
                ..
            }) => self
                .inner
                .gql_post(endpoints::SEARCH_TIMELINE_ALT, variables, features, None)
                .await
                .map(|raw| (raw, endpoints::SEARCH_TIMELINE_ALT)),
            Err(err) => Err(err),
        }
    }

    fn pageable_v11_timeline<T, F>(
        &self,
        raw: Value,
        build_url_params: F,
        parse: fn(Value, &Client) -> Timeline<T>,
    ) -> Timeline<T>
    where
        T: 'static,
        F: Fn(String) -> (String, Vec<(String, String)>) + Send + Sync + 'static,
    {
        let build_url_params: Arc<dyn Fn(String) -> (String, Vec<(String, String)>) + Send + Sync> =
            Arc::new(build_url_params);
        let parser: TimelineParser<T> = Arc::new(parse);
        self.pageable_v11_timeline_from_parser(raw, build_url_params, parser)
    }

    fn pageable_v11_timeline_from_parser<T>(
        &self,
        raw: Value,
        build_url_params: Arc<dyn Fn(String) -> (String, Vec<(String, String)>) + Send + Sync>,
        parse: TimelineParser<T>,
    ) -> Timeline<T>
    where
        T: 'static,
    {
        let fetch = {
            let client = self.clone();
            let build_url_params = build_url_params.clone();
            let parser = parse.clone();
            Arc::new(move |cursor: String| {
                let client = client.clone();
                let build_url_params = build_url_params.clone();
                let parser = parser.clone();
                async move {
                    let (url, params) = build_url_params(cursor);
                    let raw = client
                        .inner
                        .request(Method::GET, url, None, Some(params), None, true)
                        .await?;
                    Ok(client.pageable_v11_timeline_from_parser(raw, build_url_params, parser))
                }
                .boxed()
            })
        };
        parse(raw, self).with_page_fetchers(Some(fetch.clone()), Some(fetch))
    }

    /// Start building a client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Create a client with default settings.
    pub fn new(language: impl Into<Option<String>>) -> Result<Self> {
        ClientBuilder::default().language(language).build()
    }

    /// Low-level GraphQL GET for wrappers.
    pub async fn gql_get_raw(
        &self,
        endpoint: GqlEndpoint,
        variables: Value,
        features: Option<Value>,
        extra_params: Option<Value>,
    ) -> Result<Value> {
        self.inner
            .gql_get(endpoint, variables, features, extra_params)
            .await
    }

    /// Low-level GraphQL POST for wrappers.
    pub async fn gql_post_raw(
        &self,
        endpoint: GqlEndpoint,
        variables: Value,
        features: Option<Value>,
        extra_data: Option<Value>,
    ) -> Result<Value> {
        self.inner
            .gql_post(endpoint, variables, features, extra_data)
            .await
    }

    /// Base headers for low-level wrappers.
    pub fn base_headers(&self) -> HeaderMap {
        self.inner.base_headers()
    }

    /// Python parity alias for base headers.
    pub fn _base_headers(&self) -> HeaderMap {
        self.base_headers()
    }

    /// Python parity CSRF helper.
    pub fn _get_csrf_token(&self) -> Option<String> {
        let guard = self.inner.cookie_store.lock().ok()?;
        let token = guard
            .iter_unexpired()
            .find(|cookie| cookie.name() == "ct0")
            .map(|cookie| cookie.value().to_string());
        token
    }

    /// Python parity duplicate-cookie cleanup helper.
    pub fn _remove_duplicate_ct0_cookie(&self) {
        let _ = self.inner.remove_duplicate_ct0_cookie();
    }

    /// Set captcha solver used by account unlock.
    pub fn set_captcha_solver(&mut self, captcha_solver: Option<Capsolver>) {
        self.captcha_solver = captcha_solver;
    }

    /// Clear all stored cookies.
    pub fn clear_cookies(&self) -> Result<()> {
        let mut guard = self
            .inner
            .cookie_store
            .lock()
            .map_err(|e| Error::Cookie(e.to_string()))?;
        guard.clear();
        Ok(())
    }

    /// Raw request for low-level wrappers.
    pub async fn request_raw(
        &self,
        method: Method,
        url: impl Into<String>,
        headers: Option<HeaderMap>,
        params: Option<Vec<(String, String)>>,
        body: Option<RequestBody>,
        raise_exception: bool,
    ) -> Result<Value> {
        self.inner
            .request(method, url.into(), headers, params, body, raise_exception)
            .await
    }

    /// Python parity raw request with options, including auto-unlock retry.
    pub async fn request_with_options(
        &self,
        method: Method,
        url: impl Into<String>,
        options: RequestOptions,
    ) -> Result<Value> {
        let url = url.into();
        let body_was_some = options.body.is_some();
        let retry_body = options
            .body
            .as_ref()
            .and_then(RequestBody::try_clone_replayable);
        let retry_headers = options.headers.clone();
        let retry_params = options.params.clone();
        let cookies_backup = self.cookie_store_snapshot()?;
        let result = self
            .inner
            .request(
                method.clone(),
                url.clone(),
                options.headers,
                options.params,
                options.body,
                options.raise_exception,
            )
            .await;

        match result {
            Err(Error::Api {
                kind: ApiErrorKind::AccountLocked,
                ..
            }) if options.auto_unlock => {
                if body_was_some && retry_body.is_none() {
                    return Err(Error::Unsupported(
                        "cannot auto-unlock retry non-replayable multipart request".into(),
                    ));
                }
                self.unlock().await?;
                self.restore_cookie_store(cookies_backup)?;
                self.inner
                    .request(
                        method,
                        url,
                        retry_headers,
                        retry_params,
                        retry_body,
                        options.raise_exception,
                    )
                    .await
            }
            other => other,
        }
    }

    /// Raw request returning response metadata and body.
    pub async fn request_response(
        &self,
        method: Method,
        url: impl Into<String>,
        options: RequestOptions,
    ) -> Result<RawApiResponse> {
        self.inner
            .request_response(
                method,
                url.into(),
                options.headers,
                options.params,
                options.body,
            )
            .await
    }

    /// Python parity guest token helper.
    pub async fn _get_guest_token(&self) -> Result<String> {
        let mut guest = GuestClient {
            inner: self.inner.clone(),
        };
        guest.activate().await
    }

    /// Python parity ui_metrics helper.
    pub async fn _ui_metrics(&self) -> Result<String> {
        let endpoint = if let Ok(base) = std::env::var("TWIKIT_RS_WEB_BASE") {
            format!("{}/i/js_inst?c_name=ui_metrics", base.trim_end_matches('/'))
        } else {
            "https://twitter.com/i/js_inst?c_name=ui_metrics".to_string()
        };
        let response = self.get(endpoint).await?;
        match response {
            Value::String(script) => solve_ui_metrics(&script),
            Value::Object(_) => Ok(response.to_string()),
            other => Err(Error::Interactive(format!(
                "unexpected ui_metrics response: {other}"
            ))),
        }
    }

    /// Raw GET request.
    pub async fn get(&self, url: impl Into<String>) -> Result<Value> {
        self.inner
            .request(Method::GET, url.into(), None, None, None, true)
            .await
    }

    /// Python parity raw request.
    pub async fn request(&self, method: Method, url: impl Into<String>) -> Result<Value> {
        self.inner
            .request(method, url.into(), None, None, None, true)
            .await
    }

    /// Python parity raw POST alias.
    pub async fn post(&self, url: impl Into<String>, body: Option<Value>) -> Result<Value> {
        self.inner
            .request(
                Method::POST,
                url.into(),
                None,
                None,
                body.map(RequestBody::Json),
                true,
            )
            .await
    }

    /// Current proxy URL if configured.
    pub fn proxy(&self) -> Option<String> {
        self.inner.proxy.clone()
    }

    /// Set or clear proxy, preserving cookies and guest token.
    pub fn set_proxy(&mut self, proxy: Option<String>) -> Result<()> {
        self.inner.set_proxy(proxy)
    }

    /// Raw POST JSON request.
    pub async fn post_json(&self, url: impl Into<String>, body: Value) -> Result<Value> {
        self.inner
            .request(
                Method::POST,
                url.into(),
                None,
                None,
                Some(RequestBody::Json(body)),
                true,
            )
            .await
    }

    /// Raw POST form request.
    pub async fn post_form(
        &self,
        url: impl Into<String>,
        form: Vec<(String, String)>,
    ) -> Result<Value> {
        self.inner
            .request(
                Method::POST,
                url.into(),
                None,
                None,
                Some(RequestBody::Form(form)),
                true,
            )
            .await
    }

    /// Load cookies from a JSON file produced by twikit or this crate.
    pub async fn load_cookies(&self, path: impl AsRef<Path>) -> Result<()> {
        load_cookies(self.inner.cookie_store.clone(), path.as_ref()).await
    }

    /// Load browser-exported cookies shaped as `{ "cookies": [{ "name", "value", ... }] }`.
    pub async fn load_browser_cookies(&self, path: impl AsRef<Path>) -> Result<()> {
        let bytes = fs::read(path).await?;
        self.set_browser_cookies(parse_browser_cookies_json(&bytes)?)
    }

    /// Save cookies to JSON.
    pub async fn save_cookies(&self, path: impl AsRef<Path>) -> Result<()> {
        save_cookies(self.inner.cookie_store.clone(), path.as_ref()).await
    }

    /// Return cookies as a JSON-compatible object.
    pub fn get_cookies(&self) -> Result<Value> {
        let mut bytes = Vec::new();
        {
            let guard = self
                .inner
                .cookie_store
                .lock()
                .map_err(|e| Error::Cookie(e.to_string()))?;
            #[allow(deprecated)]
            guard
                .save_json(&mut bytes)
                .map_err(|e| Error::Cookie(e.to_string()))?;
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Replace cookies from a JSON-compatible cookie-store value.
    pub fn set_cookies(&self, cookies: Value) -> Result<()> {
        let bytes = serde_json::to_vec(&cookies)?;
        #[allow(deprecated)]
        let loaded = CookieStore::load_json(std::io::Cursor::new(bytes))
            .map_err(|e| Error::Cookie(e.to_string()))?;
        let mut guard = self
            .inner
            .cookie_store
            .lock()
            .map_err(|e| Error::Cookie(e.to_string()))?;
        *guard = loaded;
        Ok(())
    }

    /// Replace cookies from a browser-style cookie export.
    pub fn set_browser_cookies(&self, cookies: Value) -> Result<()> {
        let loaded = browser_cookie_store(&cookies)?;
        let mut guard = self
            .inner
            .cookie_store
            .lock()
            .map_err(|e| Error::Cookie(e.to_string()))?;
        *guard = loaded;
        Ok(())
    }

    /// Set delegated account id for subsequent requests.
    pub fn set_delegate_account(&mut self, user_id: Option<String>) {
        self.inner.act_as = user_id;
    }

    /// Logout authenticated account.
    pub async fn logout(&self) -> Result<Value> {
        self.post_json(endpoints::v11::account_logout(), json!({}))
            .await
    }

    /// Login through onboarding flow.
    ///
    /// This is the Rust entrypoint matching Python's method name. The complete
    /// interactive subtasks are exposed through `V11Client::onboarding_task`;
    /// callers can persist cookies with `save_cookies` after successful login.
    pub async fn login(
        &self,
        auth_info_1: &str,
        auth_info_2: Option<&str>,
        password: &str,
    ) -> Result<()> {
        self.login_with_options(auth_info_1, auth_info_2, password, LoginOptions::default())
            .await
    }

    /// Login through onboarding flow with an explicit 2FA/challenge code.
    ///
    /// Python twikit can prompt for 2FA or derive it from `totp_secret`. This
    /// non-interactive variant lets Rust callers provide the already computed
    /// verification code while preserving the existing `login` signature.
    pub async fn login_with_verification_code(
        &self,
        auth_info_1: &str,
        auth_info_2: Option<&str>,
        password: &str,
        verification_code: Option<&str>,
    ) -> Result<()> {
        self.login_with_options(
            auth_info_1,
            auth_info_2,
            password,
            LoginOptions {
                verification_code: verification_code.map(ToOwned::to_owned),
                ..Default::default()
            },
        )
        .await
    }

    /// Login through onboarding flow with Python twikit-style options.
    pub async fn login_with_options(
        &self,
        auth_info_1: &str,
        auth_info_2: Option<&str>,
        password: &str,
        options: LoginOptions,
    ) -> Result<()> {
        self.clear_cookies()?;
        if let Some(path) = options.cookies_file.as_deref() {
            if fs::try_exists(path).await? {
                self.load_cookies(path).await?;
                return Ok(());
            }
        }

        let guest_token = self._get_guest_token().await?;
        let mut flow = Flow::new(guest_token);

        flow.execute_task(
            self,
            None,
            Some(vec![("flow_name".into(), "login".into())]),
            Some(login_start_data()),
        )
        .await?;
        flow.sso_init(self, "apple").await?;

        let ui_metrics_response = if options.ui_metrics_enabled() {
            self._ui_metrics().await.unwrap_or_default()
        } else {
            String::new()
        };
        flow.execute_task(
            self,
            Some(json!({
                "subtask_id": "LoginJsInstrumentationSubtask",
                "js_instrumentation": {
                    "response": ui_metrics_response,
                    "link": "next_link"
                }
            })),
            None,
            None,
        )
        .await?;

        flow.execute_task(
            self,
            Some(json!({
                "subtask_id": "LoginEnterUserIdentifierSSO",
                "settings_list": {
                    "setting_responses": [{
                        "key": "user_identifier",
                        "response_data": {
                            "text_data": {"result": auth_info_1}
                        }
                    }],
                    "link": "next_link"
                }
            })),
            None,
            None,
        )
        .await?;

        if flow.task_id() == Some("LoginEnterAlternateIdentifierSubtask") {
            let auth_info_2 = auth_info_2.ok_or(Error::Missing("auth_info_2"))?;
            flow.execute_task(
                self,
                Some(json!({
                    "subtask_id": "LoginEnterAlternateIdentifierSubtask",
                    "enter_text": {
                        "text": auth_info_2,
                        "link": "next_link"
                    }
                })),
                None,
                None,
            )
            .await?;
        }

        ensure_login_not_denied(&flow)?;

        flow.execute_task(
            self,
            Some(json!({
                "subtask_id": "LoginEnterPassword",
                "enter_password": {
                    "password": password,
                    "link": "next_link"
                }
            })),
            None,
            None,
        )
        .await?;

        ensure_login_not_denied(&flow)?;

        if flow.task_id() == Some("LoginAcid") {
            let auth_info_2 = auth_info_2.ok_or(Error::Missing("auth_info_2"))?;
            submit_login_text(&mut flow, self, "LoginAcid", auth_info_2).await?;
            ensure_login_not_denied(&flow)?;
        }

        if flow.task_id() == Some("LoginTwoFactorAuthChallenge") {
            let computed_totp = if let Some(secret) = options.totp_secret.as_deref() {
                Some(current_totp(secret)?)
            } else {
                None
            };
            let code = options
                .verification_code
                .as_deref()
                .or(computed_totp.as_deref())
                .or(auth_info_2)
                .ok_or(Error::Missing("verification_code"))?;
            submit_login_text(&mut flow, self, "LoginTwoFactorAuthChallenge", code).await?;
            ensure_login_not_denied(&flow)?;
        }

        complete_account_duplication_check(&mut flow, self).await?;
        if let Some(path) = options.cookies_file.as_deref() {
            self.save_cookies(path).await?;
        }

        Ok(())
    }

    /// Unlock account through configured captcha solver.
    pub async fn unlock(&self) -> Result<()> {
        let solver = self
            .captcha_solver
            .as_ref()
            .ok_or_else(|| Error::Interactive("captcha solver is not provided".into()))?;
        let mut html = solver.get_unlock_html_for(self).await?;

        if html.delete_button {
            html = solver.confirm_unlock_for(self, &html, None, true).await?;
        }

        if html.start_button || html.finish_button {
            html = solver.confirm_unlock_for(self, &html, None, true).await?;
        }

        let cookies_backup = self.cookie_store_snapshot()?;
        for _ in 0..solver.max_attempts.max(1) {
            if html.authenticity_token.is_none() {
                html = solver.get_unlock_html_for(self).await?;
            }

            let blob = html.blob.clone().unwrap_or_default();
            let result = solver.solve_funcaptcha(&blob).await?;
            if result.get("errorId").and_then(Value::as_i64) == Some(1) {
                continue;
            }
            let token = result
                .pointer("/solution/token")
                .and_then(Value::as_str)
                .ok_or(Error::Missing("solution.token"))?;

            self.restore_cookie_store(cookies_backup.clone())?;
            html = solver
                .confirm_unlock_for(self, &html, Some(token), false)
                .await?;

            if html.finish_button {
                html = solver.confirm_unlock_for(self, &html, None, true).await?;
            }
            if !html.needs_unlock && !html.start_button && !html.finish_button {
                return Ok(());
            }
        }

        Err(Error::Interactive("could not unlock the account".into()))
    }

    fn cookie_store_snapshot(&self) -> Result<CookieStore> {
        self.inner
            .cookie_store
            .lock()
            .map(|guard| guard.clone())
            .map_err(|e| Error::Cookie(e.to_string()))
    }

    fn restore_cookie_store(&self, cookies: CookieStore) -> Result<()> {
        let mut guard = self
            .inner
            .cookie_store
            .lock()
            .map_err(|e| Error::Cookie(e.to_string()))?;
        *guard = cookies;
        Ok(())
    }

    /// Search tweets.
    pub async fn search_tweet(
        &self,
        query: impl Into<String>,
        product: TweetSearchProduct,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let query = query.into();
        let features = Some(constants::features());
        let (raw, endpoint) = self
            .search_timeline_raw(
                search_tweet_variables(query.clone(), product, count, cursor.clone()),
                features.clone(),
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Post,
            endpoint,
            features,
            move |cursor| search_tweet_variables(query.clone(), product, count, Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Get user by screen name.
    pub async fn get_user_by_screen_name(&self, screen_name: impl Into<String>) -> Result<User> {
        let screen_name = screen_name.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::USER_BY_SCREEN_NAME,
                json!({
                    "screen_name": screen_name.clone(),
                    "withGrokTranslatedBio": false,
                    "withSafetyModeUserFields": true
                }),
                Some(constants::user_features()),
                None,
            )
            .await?;
        let result = match raw.pointer("/data/user/result").cloned() {
            Some(result) => result,
            None => {
                let raw = self
                    .inner
                    .request(
                        Method::GET,
                        endpoints::v11::users_show(),
                        None,
                        Some(vec![("screen_name".to_string(), screen_name)]),
                        None,
                        true,
                    )
                    .await?;
                build_user_data(&raw)
            }
        };
        User::from_value_with_client(result, Some(self.clone()))
    }

    /// Get user by id.
    pub async fn get_user_by_id(&self, user_id: impl Into<String>) -> Result<User> {
        let raw = self
            .inner
            .gql_get(
                endpoints::USER_BY_REST_ID,
                json!({"userId": user_id.into(), "withSafetyModeUserFields": true}),
                Some(constants::user_features()),
                None,
            )
            .await?;
        let result = raw
            .pointer("/data/user/result")
            .cloned()
            .ok_or(Error::Missing("data.user.result"))?;
        User::from_value_with_client(result, Some(self.clone()))
    }

    /// Get a tweet by id.
    pub async fn get_tweet_by_id(&self, tweet_id: impl Into<String>) -> Result<Tweet> {
        self.get_tweet_by_id_with_cursor(tweet_id, None).await
    }

    /// Get a tweet by id through TweetDetail, optionally with a cursor.
    pub async fn get_tweet_by_id_with_cursor(
        &self,
        tweet_id: impl Into<String>,
        cursor: Option<String>,
    ) -> Result<Tweet> {
        Ok(self.get_tweet_detail(tweet_id, cursor).await?.tweet)
    }

    /// Get rich TweetDetail data assembled similarly to Python twikit.
    pub async fn get_tweet_detail(
        &self,
        tweet_id: impl Into<String>,
        cursor: Option<String>,
    ) -> Result<TweetDetail> {
        let tweet_id = tweet_id.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::TWEET_DETAIL,
                tweet_detail_variables(tweet_id.clone(), cursor),
                Some(constants::features()),
                Some(json!({"fieldToggles": {"withAuxiliaryUserLabels": false}})),
            )
            .await?;
        self.parse_tweet_detail(tweet_id, raw)
    }

    /// Get user tweets.
    pub async fn get_user_tweets(
        &self,
        user_id: impl Into<String>,
        tweet_type: TweetType,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let user_id = user_id.into();
        let endpoint = match tweet_type {
            TweetType::Tweets => endpoints::USER_TWEETS,
            TweetType::Replies => endpoints::USER_TWEETS_AND_REPLIES,
            TweetType::Media => endpoints::USER_MEDIA,
            TweetType::Likes => endpoints::USER_LIKES,
        };
        let raw = self
            .inner
            .gql_get(
                endpoint,
                user_tweets_variables(user_id.clone(), count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoint,
            Some(constants::features()),
            move |cursor| user_tweets_variables(user_id.clone(), count, Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Create a tweet.
    pub async fn create_tweet(
        &self,
        text: impl Into<String>,
        media_ids: &[String],
    ) -> Result<Tweet> {
        self.create_tweet_with_options(
            text,
            CreateTweetOptions {
                media_ids: media_ids.to_vec(),
                ..Default::default()
            },
        )
        .await
    }

    /// Create a tweet with the extended options supported by Python twikit.
    pub async fn create_tweet_with_options(
        &self,
        text: impl Into<String>,
        options: CreateTweetOptions,
    ) -> Result<Tweet> {
        let media_entities: Vec<Value> = options
            .media_ids
            .iter()
            .map(|id| json!({"media_id": id, "tagged_users": []}))
            .collect();
        let raw = self
            .inner
            .gql_post(
                if options.is_note_tweet || options.richtext_options.is_some() {
                    endpoints::CREATE_NOTE_TWEET
                } else {
                    endpoints::CREATE_TWEET
                },
                create_tweet_variables(text.into(), media_entities, options.clone()),
                Some(
                    if options.is_note_tweet || options.richtext_options.is_some() {
                        constants::note_tweet_features()
                    } else {
                        constants::features()
                    },
                ),
                None,
            )
            .await?;
        let result = created_tweet_result(&raw).ok_or(Error::Missing("tweet_results.result"))?;
        Tweet::from_value_with_client(result, Some(self.clone()))
    }

    /// Create a reply tweet.
    pub async fn create_tweet_reply(
        &self,
        text: impl Into<String>,
        in_reply_to_tweet_id: impl Into<String>,
        media_ids: &[String],
    ) -> Result<Tweet> {
        let media_entities: Vec<Value> = media_ids
            .iter()
            .map(|id| json!({"media_id": id, "tagged_users": []}))
            .collect();
        let raw = self
            .inner
            .gql_post(
                endpoints::CREATE_TWEET,
                json!({
                    "tweet_text": text.into(),
                    "dark_request": false,
                    "media": {"media_entities": media_entities, "possibly_sensitive": false},
                    "reply": {
                        "in_reply_to_tweet_id": in_reply_to_tweet_id.into(),
                        "exclude_reply_user_ids": []
                    },
                    "semantic_annotation_ids": []
                }),
                Some(constants::features()),
                None,
            )
            .await?;
        let result = find_first(&raw, "tweet_results")
            .and_then(|v| v.get("result"))
            .cloned()
            .ok_or(Error::Missing("tweet_results.result"))?;
        Tweet::from_value_with_client(result, Some(self.clone()))
    }

    /// Favorite a tweet.
    pub async fn favorite_tweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::FAVORITE_TWEET,
                json!({"tweet_id": tweet_id.into()}),
                None,
                None,
            )
            .await
    }

    /// Remove favorite from a tweet.
    pub async fn unfavorite_tweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::UNFAVORITE_TWEET,
                json!({"tweet_id": tweet_id.into()}),
                None,
                None,
            )
            .await
    }

    /// Retweet.
    pub async fn retweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::CREATE_RETWEET,
                json!({"tweet_id": tweet_id.into(), "dark_request": false}),
                None,
                None,
            )
            .await
    }

    /// Delete retweet.
    pub async fn delete_retweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DELETE_RETWEET,
                json!({"source_tweet_id": tweet_id.into(), "dark_request": false}),
                None,
                None,
            )
            .await
    }

    /// Delete tweet.
    pub async fn delete_tweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DELETE_TWEET,
                json!({"tweet_id": tweet_id.into(), "dark_request": false}),
                None,
                None,
            )
            .await
    }

    /// Upload media and return the media id.
    pub async fn upload_media(
        &self,
        source: impl Into<MediaSource>,
        options: UploadMediaOptions,
    ) -> Result<String> {
        let source = source.into();
        let source_path = match &source {
            MediaSource::Path(path) => Some(path.clone()),
            MediaSource::Bytes(_) => None,
        };
        let bytes = match source {
            MediaSource::Path(path) => fs::read(path).await?,
            MediaSource::Bytes(bytes) => bytes,
        };
        let media_type = options
            .media_type
            .clone()
            .or_else(|| guess_media_type(source_path.as_deref()))
            .unwrap_or_else(|| "application/octet-stream".into());
        let total_bytes = bytes.len().to_string();
        let endpoint = if options.is_long_video {
            endpoints::v11::upload_media_2()
        } else {
            endpoints::v11::upload_media()
        };

        let mut init = vec![
            ("command".into(), "INIT".into()),
            ("total_bytes".into(), total_bytes),
            ("media_type".into(), media_type.clone()),
        ];
        if let Some(category) = &options.media_category {
            init.push(("media_category".into(), category.clone()));
        }
        let init = self
            .inner
            .request(Method::POST, endpoint.clone(), None, Some(init), None, true)
            .await?;
        let media_id = init
            .get("media_id_string")
            .or_else(|| init.get("media_id"))
            .and_then(|v| {
                v.as_str()
                    .map(ToOwned::to_owned)
                    .or_else(|| v.as_i64().map(|i| i.to_string()))
            })
            .ok_or(Error::Missing("media_id"))?;

        const MAX_SEGMENT_SIZE: usize = 8 * 1024 * 1024;
        for (segment_index, chunk) in bytes.chunks(MAX_SEGMENT_SIZE).enumerate() {
            let form = reqwest::multipart::Form::new().part(
                "media",
                reqwest::multipart::Part::bytes(chunk.to_vec())
                    .file_name("blob")
                    .mime_str("application/octet-stream")
                    .map_err(|e| Error::Unsupported(e.to_string()))?,
            );
            let params = vec![
                ("command".into(), "APPEND".into()),
                ("media_id".into(), media_id.clone()),
                ("segment_index".into(), segment_index.to_string()),
            ];
            self.inner
                .request(
                    Method::POST,
                    endpoint.clone(),
                    None,
                    Some(params),
                    Some(RequestBody::Multipart(form)),
                    true,
                )
                .await?;
        }

        self.inner
            .request(
                Method::POST,
                endpoint.clone(),
                None,
                Some(vec![
                    ("command".into(), "FINALIZE".into()),
                    ("media_id".into(), media_id.clone()),
                ]),
                None,
                true,
            )
            .await?;

        if options.wait_for_completion && !media_type.starts_with("image/") {
            loop {
                let status = self
                    .check_media_status(&media_id, options.is_long_video)
                    .await?;
                let state = status
                    .pointer("/processing_info/state")
                    .and_then(Value::as_str)
                    .unwrap_or("succeeded");
                if status.pointer("/processing_info/error").is_some() {
                    return Err(Error::Unsupported(format!("invalid media: {status}")));
                }
                if state == "succeeded" {
                    break;
                }
                let delay = options.status_check_interval.unwrap_or_else(|| {
                    Duration::from_secs(
                        status
                            .pointer("/processing_info/check_after_secs")
                            .and_then(Value::as_u64)
                            .unwrap_or(1),
                    )
                });
                sleep(delay).await;
            }
        }

        Ok(media_id)
    }

    /// Check uploaded media status.
    pub async fn check_media_status(&self, media_id: &str, is_long_video: bool) -> Result<Value> {
        let endpoint = if is_long_video {
            endpoints::v11::upload_media_2()
        } else {
            endpoints::v11::upload_media()
        };
        self.inner
            .request(
                Method::GET,
                endpoint,
                None,
                Some(vec![
                    ("command".into(), "STATUS".into()),
                    ("media_id".into(), media_id.into()),
                ]),
                None,
                true,
            )
            .await
    }

    /// Create media metadata.
    pub async fn create_media_metadata(
        &self,
        media_id: impl Into<String>,
        alt_text: Option<String>,
        sensitive_warning: Option<Vec<String>>,
    ) -> Result<Value> {
        let mut body = json!({"media_id": media_id.into()});
        if let Some(text) = alt_text {
            body["alt_text"] = json!({"text": text});
        }
        if let Some(warning) = sensitive_warning {
            body["sensitive_media_warning"] = json!(warning);
        }
        self.inner
            .request(
                Method::POST,
                endpoints::v11::create_media_metadata(),
                None,
                None,
                Some(RequestBody::Json(body)),
                true,
            )
            .await
    }

    /// Create a poll card and return the card URI.
    pub async fn create_poll(&self, choices: &[String], duration_minutes: i64) -> Result<String> {
        let mut card_data = serde_json::Map::new();
        card_data.insert(
            "twitter:card".into(),
            json!(format!("poll{}choice_text_only", choices.len())),
        );
        card_data.insert("twitter:api:api:endpoint".into(), json!("1"));
        card_data.insert(
            "twitter:long:duration_minutes".into(),
            json!(duration_minutes),
        );
        for (index, choice) in choices.iter().enumerate() {
            card_data.insert(
                format!("twitter:string:choice{}_label", index + 1),
                json!(choice),
            );
        }
        let raw = self
            .inner
            .request(
                Method::POST,
                endpoints::v11::create_card(),
                None,
                None,
                Some(RequestBody::Form(vec![(
                    "card_data".into(),
                    serde_json::to_string(&card_data)?,
                )])),
                true,
            )
            .await?;
        raw.get("card_uri")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .ok_or(Error::Missing("card_uri"))
    }

    /// Vote on a poll and return raw poll payload.
    pub async fn vote(
        &self,
        selected_choice: impl Into<String>,
        card_uri: impl Into<String>,
        tweet_id: impl Into<String>,
        card_name: impl Into<String>,
    ) -> Result<Poll> {
        let raw = self
            .inner
            .request(
                Method::POST,
                endpoints::v11::vote(),
                None,
                None,
                Some(RequestBody::Form(vec![
                    ("twitter:string:card_uri".into(), card_uri.into()),
                    ("twitter:long:original_tweet_id".into(), tweet_id.into()),
                    ("twitter:string:response_card_name".into(), card_name.into()),
                    ("twitter:string:cards_platform".into(), "Web-12".into()),
                    (
                        "twitter:string:selected_choice".into(),
                        selected_choice.into(),
                    ),
                ])),
                true,
            )
            .await?;
        Ok(Poll::from_value_with_client(raw, Some(self.clone())))
    }

    /// Bookmark a tweet, optionally into a folder.
    pub async fn bookmark_tweet(
        &self,
        tweet_id: impl Into<String>,
        folder_id: Option<String>,
    ) -> Result<Value> {
        let tweet_id = tweet_id.into();
        if let Some(folder_id) = folder_id {
            self.inner
                .gql_post(
                    endpoints::BOOKMARK_TO_FOLDER,
                    json!({"tweet_id": tweet_id, "bookmark_collection_id": folder_id}),
                    None,
                    None,
                )
                .await
        } else {
            self.inner
                .gql_post(
                    endpoints::CREATE_BOOKMARK,
                    json!({"tweet_id": tweet_id}),
                    None,
                    None,
                )
                .await
        }
    }

    /// Delete bookmark.
    pub async fn delete_bookmark(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DELETE_BOOKMARK,
                json!({"tweet_id": tweet_id.into()}),
                None,
                None,
            )
            .await
    }

    /// Get bookmarks.
    pub async fn get_bookmarks(
        &self,
        count: i64,
        cursor: Option<String>,
        folder_id: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let folder_id_for_endpoint = folder_id.clone();
        let endpoint = if folder_id.is_some() {
            endpoints::BOOKMARK_FOLDER_TIMELINE
        } else {
            endpoints::BOOKMARKS
        };
        let raw = self
            .inner
            .gql_get(
                endpoint,
                bookmarks_variables(count, folder_id_for_endpoint.clone(), cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoint,
            Some(constants::features()),
            move |cursor| bookmarks_variables(count, folder_id_for_endpoint.clone(), Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Delete all bookmarks.
    pub async fn delete_all_bookmarks(&self) -> Result<Value> {
        self.inner
            .gql_post(endpoints::BOOKMARKS_ALL_DELETE, json!({}), None, None)
            .await
    }

    /// Get bookmark folders.
    pub async fn get_bookmark_folders(
        &self,
        cursor: Option<String>,
    ) -> Result<Timeline<BookmarkFolder>> {
        let mut variables = json!({"first": 100});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        let raw = self
            .inner
            .gql_get(endpoints::BOOKMARK_FOLDERS_SLICE, variables, None, None)
            .await?;
        let mut items = Vec::new();
        let mut values = Vec::new();
        find_values(&raw, "bookmark_collections_slice", &mut values);
        for value in values {
            if let Some(slice_items) = value.get("items").and_then(Value::as_array) {
                items.extend(slice_items.iter().cloned().map(|value| {
                    BookmarkFolder::from_value_with_client(value, Some(self.clone()))
                }));
            }
        }
        Ok(Timeline::new(items, None, None, raw))
    }

    /// Create bookmark folder.
    pub async fn create_bookmark_folder(&self, name: impl Into<String>) -> Result<BookmarkFolder> {
        let raw = self
            .inner
            .gql_post(
                endpoints::CREATE_BOOKMARK_FOLDER,
                json!({"name": name.into()}),
                None,
                None,
            )
            .await?;
        Ok(BookmarkFolder::from_value_with_client(
            raw.pointer("/data/bookmark_collection_create")
                .cloned()
                .unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Edit bookmark folder.
    pub async fn edit_bookmark_folder(
        &self,
        folder_id: impl Into<String>,
        name: impl Into<String>,
    ) -> Result<BookmarkFolder> {
        let raw = self
            .inner
            .gql_post(
                endpoints::EDIT_BOOKMARK_FOLDER,
                json!({"bookmark_collection_id": folder_id.into(), "name": name.into()}),
                None,
                None,
            )
            .await?;
        Ok(BookmarkFolder::from_value_with_client(
            raw.pointer("/data/bookmark_collection_update")
                .cloned()
                .unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Delete bookmark folder.
    pub async fn delete_bookmark_folder(&self, folder_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DELETE_BOOKMARK_FOLDER,
                json!({"bookmark_collection_id": folder_id.into()}),
                None,
                None,
            )
            .await
    }

    /// Follow user and return updated user when present.
    pub async fn follow_user(&self, user_id: impl Into<String>) -> Result<User> {
        self.v11_user_form(endpoints::v11::create_friendships(), user_id.into())
            .await
    }

    /// Unfollow user.
    pub async fn unfollow_user(&self, user_id: impl Into<String>) -> Result<User> {
        self.v11_user_form(endpoints::v11::destroy_friendships(), user_id.into())
            .await
    }

    /// Block user.
    pub async fn block_user(&self, user_id: impl Into<String>) -> Result<User> {
        self.v11_user_form(endpoints::v11::create_blocks(), user_id.into())
            .await
    }

    /// Unblock user.
    pub async fn unblock_user(&self, user_id: impl Into<String>) -> Result<User> {
        self.v11_user_form(endpoints::v11::destroy_blocks(), user_id.into())
            .await
    }

    /// Mute user.
    pub async fn mute_user(&self, user_id: impl Into<String>) -> Result<User> {
        self.v11_user_form(endpoints::v11::create_mutes(), user_id.into())
            .await
    }

    /// Unmute user.
    pub async fn unmute_user(&self, user_id: impl Into<String>) -> Result<User> {
        self.v11_user_form(endpoints::v11::destroy_mutes(), user_id.into())
            .await
    }

    async fn v11_user_form(&self, endpoint: String, user_id: String) -> Result<User> {
        let raw = self
            .inner
            .request(
                Method::POST,
                endpoint,
                None,
                None,
                Some(RequestBody::Form(vec![("user_id".into(), user_id)])),
                true,
            )
            .await?;
        User::from_value_with_client(crate::utils::build_user_data(&raw), Some(self.clone()))
    }

    /// Get available trend locations.
    pub async fn get_available_locations(&self) -> Result<Vec<Location>> {
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoints::v11::available_trends(),
                None,
                None,
                None,
                true,
            )
            .await?;
        Ok(raw
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|value| Location::from_value_with_client(value, Some(self.clone())))
            .collect())
    }

    /// Get place trends.
    pub async fn get_place_trends(&self, woeid: i64) -> Result<PlaceTrends> {
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoints::v11::trends_place(),
                None,
                Some(vec![("id".into(), woeid.to_string())]),
                None,
                true,
            )
            .await?;
        Ok(PlaceTrends::from_value_with_client(
            raw.as_array()
                .and_then(|a| a.first())
                .cloned()
                .unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Get guide trends. Returns raw-backed trend items when parseable.
    pub async fn get_trends(&self, category: impl Into<String>, count: i64) -> Result<Vec<Trend>> {
        self.get_trends_with_options(category, count, TrendsOptions::default())
            .await
    }

    /// Get guide trends with Python twikit-style options.
    pub async fn get_trends_with_options(
        &self,
        category: impl Into<String>,
        count: i64,
        options: TrendsOptions,
    ) -> Result<Vec<Trend>> {
        let category = category.into();
        let category = match category.to_ascii_lowercase().as_str() {
            "news" => "news_unified".to_string(),
            "sports" => "sports_unified".to_string(),
            "entertainment" => "entertainment_unified".to_string(),
            other => other.to_string(),
        };
        for attempt in 0..=usize::from(options.retry) {
            let mut params = vec![
                ("count".into(), count.to_string()),
                ("include_page_configuration".into(), "true".into()),
                ("initial_tab_id".into(), category.clone()),
            ];
            params.extend(options.additional_request_params.clone());
            let raw = self
                .inner
                .request(
                    Method::GET,
                    endpoints::v11::guide(),
                    None,
                    Some(params),
                    None,
                    true,
                )
                .await?;
            let trends = parse_guide_trends(&raw, &category, self);
            if !trends.is_empty() || attempt == usize::from(options.retry) {
                return Ok(trends);
            }
        }
        Ok(Vec::new())
    }

    /// Reverse geocode.
    pub async fn reverse_geocode(
        &self,
        lat: f64,
        long: f64,
        accuracy: Option<String>,
        granularity: Option<String>,
        max_results: Option<i64>,
    ) -> Result<Vec<Place>> {
        let mut params = vec![
            ("lat".into(), lat.to_string()),
            ("long".into(), long.to_string()),
        ];
        if let Some(v) = accuracy {
            params.push(("accuracy".into(), v));
        }
        if let Some(v) = granularity {
            params.push(("granularity".into(), v));
        }
        if let Some(v) = max_results {
            params.push(("max_results".into(), v.to_string()));
        }
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoints::v11::reverse_geocode(),
                None,
                Some(params),
                None,
                true,
            )
            .await?;
        Ok(parse_places(raw, self))
    }

    /// Search geo.
    pub async fn search_geo(
        &self,
        query: Option<String>,
        lat: Option<f64>,
        long: Option<f64>,
    ) -> Result<Vec<Place>> {
        self.search_geo_with_options(SearchGeoOptions {
            query,
            lat,
            long,
            ..Default::default()
        })
        .await
    }

    /// Search geo with Python twikit-style options.
    pub async fn search_geo_with_options(&self, options: SearchGeoOptions) -> Result<Vec<Place>> {
        let mut params = Vec::new();
        if let Some(v) = options.query {
            params.push(("query".into(), v));
        }
        if let Some(v) = options.lat {
            params.push(("lat".into(), v.to_string()));
        }
        if let Some(v) = options.long {
            params.push(("long".into(), v.to_string()));
        }
        if let Some(v) = options.ip {
            params.push(("ip".into(), v));
        }
        if let Some(v) = options.granularity {
            params.push(("granularity".into(), v));
        }
        if let Some(v) = options.max_results {
            params.push(("max_results".into(), v.to_string()));
        }
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoints::v11::search_geo(),
                None,
                Some(params),
                None,
                true,
            )
            .await?;
        Ok(parse_places(raw, self))
    }

    /// Get place by id.
    pub async fn get_place(&self, id: &str) -> Result<Place> {
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoints::v11::get_place(id),
                None,
                None,
                None,
                true,
            )
            .await?;
        Ok(Place::from_value_with_client(raw, Some(self.clone())))
    }

    /// Send DM to user conversation id.
    pub async fn send_dm(
        &self,
        user_id: impl Into<String>,
        text: impl Into<String>,
        media_id: Option<String>,
        reply_to: Option<String>,
    ) -> Result<Message> {
        let conversation_id = user_id.into();
        let mut body = json!({
            "cards_platform": "Web-12",
            "conversation_id": conversation_id,
            "dm_users": false,
            "include_cards": 1,
            "include_quote_count": true,
            "recipient_ids": false,
            "text": text.into()
        });
        if let Some(media_id) = media_id {
            body["media_id"] = media_id.into();
        }
        if let Some(reply_to) = reply_to {
            body["reply_to_dm_id"] = reply_to.into();
        }
        let raw = self
            .inner
            .request(
                Method::POST,
                endpoints::v11::dm_new(),
                None,
                None,
                Some(RequestBody::Json(body)),
                true,
            )
            .await?;
        let message = find_first(&raw, "message_data").cloned().unwrap_or(raw);
        Ok(Message::from_value_with_client(message, Some(self.clone())))
    }

    /// Get DM conversation raw-backed messages.
    pub async fn get_dm_history(
        &self,
        conversation_id: impl Into<String>,
        max_id: Option<String>,
    ) -> Result<Timeline<Message>> {
        let mut params = vec![
            ("context".into(), "FETCH_DM_CONVERSATION_HISTORY".into()),
            ("include_conversation_info".into(), "true".into()),
        ];
        if let Some(max_id) = max_id {
            params.push(("max_id".into(), max_id));
        }
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoints::v11::dm_conversation(&conversation_id.into()),
                None,
                Some(params),
                None,
                true,
            )
            .await?;
        let mut values = Vec::new();
        find_values(&raw, "message_data", &mut values);
        let messages = values
            .into_iter()
            .cloned()
            .map(|value| Message::from_value_with_client(value, Some(self.clone())))
            .collect();
        Ok(Timeline::new(messages, None, None, raw))
    }

    /// Python parity helper for send DM.
    pub async fn _send_dm(
        &self,
        conversation_id: impl Into<String>,
        text: impl Into<String>,
        media_id: Option<String>,
        reply_to: Option<String>,
    ) -> Result<Message> {
        self.send_dm(conversation_id, text, media_id, reply_to)
            .await
    }

    /// Python parity helper for DM history.
    pub async fn _get_dm_history(
        &self,
        conversation_id: impl Into<String>,
        max_id: Option<String>,
    ) -> Result<Timeline<Message>> {
        self.get_dm_history(conversation_id, max_id).await
    }

    /// Send DM to a group.
    pub async fn send_dm_to_group(
        &self,
        group_id: impl Into<String>,
        text: impl Into<String>,
        media_id: Option<String>,
        reply_to: Option<String>,
    ) -> Result<GroupMessage> {
        Ok(GroupMessage::from_value_with_client(
            self.send_dm(group_id, text, media_id, reply_to).await?.raw,
            Some(self.clone()),
        ))
    }

    /// Get group DM history.
    pub async fn get_group_dm_history(
        &self,
        group_id: impl Into<String>,
        max_id: Option<String>,
    ) -> Result<Timeline<GroupMessage>> {
        let timeline = self.get_dm_history(group_id, max_id).await?;
        Ok(Timeline::new(
            timeline
                .items
                .into_iter()
                .map(|message| {
                    GroupMessage::from_value_with_client(message.raw, Some(self.clone()))
                })
                .collect(),
            timeline.next_cursor,
            timeline.previous_cursor,
            timeline.raw,
        ))
    }

    /// Get group raw model.
    pub async fn get_group(&self, group_id: impl Into<String>) -> Result<Group> {
        let timeline = self.get_dm_history(group_id, None).await?;
        Ok(Group::from_value_with_client(
            timeline.raw,
            Some(self.clone()),
        ))
    }

    /// Add members to a group.
    pub async fn add_members_to_group(
        &self,
        group_id: impl Into<String>,
        user_ids: Vec<String>,
    ) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::ADD_PARTICIPANTS_MUTATION,
                json!({"conversation_id": group_id.into(), "participants": user_ids}),
                None,
                None,
            )
            .await
    }

    /// Change group name.
    pub async fn change_group_name(
        &self,
        group_id: impl Into<String>,
        name: impl Into<String>,
    ) -> Result<Value> {
        self.inner
            .request(
                Method::POST,
                endpoints::v11::conversation_update_name(&group_id.into()),
                None,
                None,
                Some(RequestBody::Form(vec![("name".into(), name.into())])),
                true,
            )
            .await
    }

    /// Add reaction to a DM.
    pub async fn add_reaction_to_message(
        &self,
        message_id: impl Into<String>,
        conversation_id: impl Into<String>,
        emoji: impl Into<String>,
    ) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::USER_DM_REACTION_MUTATION_ADD_MUTATION,
                json!({"message_id": message_id.into(), "conversation_id": conversation_id.into(), "reaction_types": [emoji.into()]}),
                None,
                None,
            )
            .await
    }

    /// Remove reaction from a DM.
    pub async fn remove_reaction_from_message(
        &self,
        message_id: impl Into<String>,
        conversation_id: impl Into<String>,
        emoji: impl Into<String>,
    ) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::USER_DM_REACTION_MUTATION_REMOVE_MUTATION,
                json!({"message_id": message_id.into(), "conversation_id": conversation_id.into(), "reaction_types": [emoji.into()]}),
                None,
                None,
            )
            .await
    }

    /// Delete DM.
    pub async fn delete_dm(&self, message_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DM_MESSAGE_DELETE_MUTATION,
                json!({"message_id": message_id.into()}),
                None,
                None,
            )
            .await
    }

    /// Create list.
    pub async fn create_list(
        &self,
        name: impl Into<String>,
        description: impl Into<String>,
        is_private: bool,
    ) -> Result<List> {
        let raw = self
            .inner
            .gql_post(
                endpoints::CREATE_LIST,
                json!({"name": name.into(), "description": description.into(), "isPrivate": is_private}),
                None,
                None,
            )
            .await?;
        Ok(List::from_value_with_client(
            find_first(&raw, "list").cloned().unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Get list by id.
    pub async fn get_list(&self, list_id: impl Into<String>) -> Result<List> {
        let raw = self
            .inner
            .gql_get(
                endpoints::LIST_BY_REST_ID,
                json!({"listId": list_id.into()}),
                Some(constants::list_features()),
                None,
            )
            .await?;
        Ok(List::from_value_with_client(
            find_first(&raw, "list").cloned().unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Get list tweets.
    pub async fn get_list_tweets(
        &self,
        list_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let list_id = list_id.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::LIST_LATEST_TWEETS_TIMELINE,
                id_count_variables("listId", list_id.clone(), count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::LIST_LATEST_TWEETS_TIMELINE,
            Some(constants::features()),
            move |cursor| id_count_variables("listId", list_id.clone(), count, Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Edit list banner.
    pub async fn edit_list_banner(
        &self,
        list_id: impl Into<String>,
        media_id: impl Into<String>,
    ) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::EDIT_LIST_BANNER,
                json!({"listId": list_id.into(), "mediaId": media_id.into()}),
                Some(constants::list_features()),
                None,
            )
            .await
    }

    /// Delete list banner.
    pub async fn delete_list_banner(&self, list_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DELETE_LIST_BANNER,
                json!({"listId": list_id.into()}),
                Some(constants::list_features()),
                None,
            )
            .await
    }

    /// Edit list metadata.
    pub async fn edit_list(
        &self,
        list_id: impl Into<String>,
        name: Option<String>,
        description: Option<String>,
        is_private: Option<bool>,
    ) -> Result<List> {
        let mut variables = json!({"listId": list_id.into()});
        if let Some(name) = name {
            variables["name"] = name.into();
        }
        if let Some(description) = description {
            variables["description"] = description.into();
        }
        if let Some(is_private) = is_private {
            variables["isPrivate"] = is_private.into();
        }
        let raw = self
            .inner
            .gql_post(
                endpoints::UPDATE_LIST,
                variables,
                Some(constants::list_features()),
                None,
            )
            .await?;
        Ok(List::from_value_with_client(
            find_first(&raw, "list").cloned().unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Add list member.
    pub async fn add_list_member(
        &self,
        list_id: impl Into<String>,
        user_id: impl Into<String>,
    ) -> Result<List> {
        let raw = self
            .inner
            .gql_post(
                endpoints::LIST_ADD_MEMBER,
                json!({"listId": list_id.into(), "userId": user_id.into()}),
                Some(constants::list_features()),
                None,
            )
            .await?;
        Ok(List::from_value_with_client(
            find_first(&raw, "list").cloned().unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Remove list member.
    pub async fn remove_list_member(
        &self,
        list_id: impl Into<String>,
        user_id: impl Into<String>,
    ) -> Result<List> {
        let raw = self
            .inner
            .gql_post(
                endpoints::LIST_REMOVE_MEMBER,
                json!({"listId": list_id.into(), "userId": user_id.into()}),
                Some(constants::list_features()),
                None,
            )
            .await?;
        Ok(List::from_value_with_client(
            find_first(&raw, "list").cloned().unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Get current user's lists.
    pub async fn get_lists(&self, count: i64, cursor: Option<String>) -> Result<Timeline<List>> {
        let raw = self
            .inner
            .gql_get(
                endpoints::LIST_MANAGEMENT_PAGE_TIMELINE,
                count_variables(count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::LIST_MANAGEMENT_PAGE_TIMELINE,
            Some(constants::features()),
            move |cursor| count_variables(count, Some(cursor)),
            parse_list_timeline,
        ))
    }

    /// Get list members.
    pub async fn get_list_members(
        &self,
        list_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.list_users(endpoints::LIST_MEMBERS, list_id.into(), count, cursor)
            .await
    }

    /// Get list subscribers.
    pub async fn get_list_subscribers(
        &self,
        list_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.list_users(endpoints::LIST_SUBSCRIBERS, list_id.into(), count, cursor)
            .await
    }

    async fn list_users(
        &self,
        endpoint: GqlEndpoint,
        list_id: String,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        let raw = self
            .inner
            .gql_get(
                endpoint,
                id_count_variables("listId", list_id.clone(), count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoint,
            Some(constants::features()),
            move |cursor| id_count_variables("listId", list_id.clone(), count, Some(cursor)),
            parse_user_timeline,
        ))
    }

    /// Python parity helper for list users.
    pub async fn _get_list_users(
        &self,
        endpoint: GqlEndpoint,
        list_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.list_users(endpoint, list_id.into(), count, cursor)
            .await
    }

    /// Get notifications as raw-backed models.
    pub async fn get_notifications(
        &self,
        notification_type: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Notification>> {
        let endpoint = match notification_type.to_ascii_lowercase().as_str() {
            "verified" => endpoints::v11::notifications_verified(),
            "mentions" => endpoints::v11::notifications_mentions(),
            _ => endpoints::v11::notifications_all(),
        };
        let mut params = vec![("count".into(), count.to_string())];
        if let Some(cursor) = cursor {
            params.push(("cursor".into(), cursor));
        }
        let raw = self
            .inner
            .request(Method::GET, endpoint, None, Some(params), None, true)
            .await?;
        let notification_type = notification_type.to_ascii_lowercase();
        Ok(self.pageable_v11_timeline(
            raw,
            move |cursor| {
                let endpoint = match notification_type.as_str() {
                    "verified" => endpoints::v11::notifications_verified(),
                    "mentions" => endpoints::v11::notifications_mentions(),
                    _ => endpoints::v11::notifications_all(),
                };
                (
                    endpoint,
                    vec![
                        ("count".into(), count.to_string()),
                        ("cursor".into(), cursor),
                    ],
                )
            },
            parse_notification_timeline,
        ))
    }

    /// Get community.
    pub async fn get_community(&self, community_id: impl Into<String>) -> Result<Community> {
        let raw = self
            .inner
            .gql_get(
                endpoints::COMMUNITY_QUERY,
                json!({"communityId": community_id.into()}),
                None,
                None,
            )
            .await?;
        Ok(Community::from_value_with_client(
            find_first(&raw, "community").cloned().unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// Get community tweets.
    pub async fn get_community_tweets(
        &self,
        community_id: impl Into<String>,
        ranking_mode: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let community_id = community_id.into();
        let ranking_mode = ranking_mode.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::COMMUNITY_TWEETS_TIMELINE,
                community_tweets_variables(
                    community_id.clone(),
                    ranking_mode.clone(),
                    count,
                    cursor.clone(),
                ),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::COMMUNITY_TWEETS_TIMELINE,
            Some(constants::features()),
            move |cursor| {
                community_tweets_variables(
                    community_id.clone(),
                    ranking_mode.clone(),
                    count,
                    Some(cursor),
                )
            },
            parse_tweet_timeline,
        ))
    }

    /// Get communities timeline.
    pub async fn get_communities_timeline(
        &self,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Community>> {
        let raw = self
            .inner
            .gql_get(
                endpoints::COMMUNITIES_MAIN_PAGE_TIMELINE,
                communities_variables(count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::COMMUNITIES_MAIN_PAGE_TIMELINE,
            Some(constants::features()),
            move |cursor| communities_variables(count, Some(cursor)),
            parse_community_timeline,
        ))
    }

    /// Get community members.
    pub async fn get_community_members(
        &self,
        community_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<CommunityMember>> {
        self.community_users(
            endpoints::MEMBERS_SLICE_TIMELINE_QUERY,
            community_id.into(),
            count,
            cursor,
        )
        .await
    }

    /// Get community moderators.
    pub async fn get_community_moderators(
        &self,
        community_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<CommunityMember>> {
        self.community_users(
            endpoints::MODERATORS_SLICE_TIMELINE_QUERY,
            community_id.into(),
            count,
            cursor,
        )
        .await
    }

    async fn community_users(
        &self,
        endpoint: GqlEndpoint,
        community_id: String,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<CommunityMember>> {
        let raw = self
            .inner
            .gql_get(
                endpoint,
                id_count_variables("communityId", community_id.clone(), count, cursor.clone()),
                Some(json!({"responsive_web_graphql_timeline_navigation_enabled": true})),
                None,
            )
            .await?;
        let features = Some(json!({"responsive_web_graphql_timeline_navigation_enabled": true}));
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Post,
            endpoint,
            features,
            move |cursor| {
                id_count_variables("communityId", community_id.clone(), count, Some(cursor))
            },
            parse_community_member_timeline,
        ))
    }

    /// Python parity helper for community users.
    pub async fn _get_community_users(
        &self,
        endpoint: GqlEndpoint,
        community_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<CommunityMember>> {
        self.community_users(endpoint, community_id.into(), count, cursor)
            .await
    }

    /// Search community tweets.
    pub async fn search_community_tweet(
        &self,
        community_id: impl Into<String>,
        query: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let community_id = community_id.into();
        let query = query.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::COMMUNITY_TWEET_SEARCH_MODULE_QUERY,
                community_search_tweet_variables(
                    community_id.clone(),
                    query.clone(),
                    count,
                    cursor.clone(),
                ),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::COMMUNITY_TWEET_SEARCH_MODULE_QUERY,
            Some(constants::features()),
            move |cursor| {
                community_search_tweet_variables(
                    community_id.clone(),
                    query.clone(),
                    count,
                    Some(cursor),
                )
            },
            parse_tweet_timeline,
        ))
    }

    /// Join community.
    pub async fn join_community(&self, community_id: impl Into<String>) -> Result<Community> {
        let raw = self
            .inner
            .gql_post(
                endpoints::JOIN_COMMUNITY,
                json!({"community_id": community_id.into()}),
                None,
                None,
            )
            .await?;
        Ok(Community::from_value_with_client(raw, Some(self.clone())))
    }

    /// Leave community.
    pub async fn leave_community(&self, community_id: impl Into<String>) -> Result<Community> {
        let raw = self
            .inner
            .gql_post(
                endpoints::LEAVE_COMMUNITY,
                json!({"community_id": community_id.into()}),
                None,
                None,
            )
            .await?;
        Ok(Community::from_value_with_client(raw, Some(self.clone())))
    }

    /// Get raw scheduled tweets.
    pub async fn get_scheduled_tweets(&self) -> Result<Vec<ScheduledTweet>> {
        let raw = self
            .inner
            .gql_get(
                endpoints::FETCH_SCHEDULED_TWEETS,
                json!({"ascending": true}),
                None,
                None,
            )
            .await?;
        let mut values = Vec::new();
        find_values(&raw, "scheduled_tweets", &mut values);
        Ok(values
            .into_iter()
            .flat_map(|v| v.as_array().cloned().unwrap_or_default())
            .map(|value| ScheduledTweet::from_value_with_client(value, Some(self.clone())))
            .collect())
    }

    /// Delete scheduled tweet.
    pub async fn delete_scheduled_tweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::DELETE_SCHEDULED_TWEET,
                json!({"scheduled_tweet_id": tweet_id.into()}),
                None,
                None,
            )
            .await
    }

    /// Create scheduled tweet.
    pub async fn create_scheduled_tweet(
        &self,
        scheduled_at: impl Into<String>,
        text: impl Into<String>,
        media_ids: Vec<String>,
    ) -> Result<Value> {
        self.inner
            .gql_post(
                endpoints::CREATE_SCHEDULED_TWEET,
                json!({
                    "post_tweet_request": {
                        "auto_populate_reply_metadata": false,
                        "status": text.into(),
                        "exclude_reply_user_ids": [],
                        "media_ids": media_ids
                    },
                    "execute_at": scheduled_at.into()
                }),
                None,
                None,
            )
            .await
    }

    /// Authenticated account user id.
    pub async fn user_id(&self) -> Result<String> {
        let settings = match self.get(endpoints::v11::settings()).await {
            Ok(settings) => settings,
            Err(err) => {
                if let Some(user_id) = self.inner.twid_user_id()? {
                    return Ok(user_id);
                }
                return Err(err);
            }
        };
        let screen_name = settings
            .get("screen_name")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let Some(screen_name) = screen_name else {
            if let Some(user_id) = self.inner.twid_user_id()? {
                return Ok(user_id);
            }
            return Err(Error::Missing("screen_name"));
        };
        Ok(self.get_user_by_screen_name(screen_name).await?.id)
    }

    /// Authenticated user.
    pub async fn user(&self) -> Result<User> {
        let id = self.user_id().await?;
        self.get_user_by_id(id).await
    }

    /// Search users.
    pub async fn search_user(
        &self,
        query: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        let query = query.into();
        let features = Some(constants::user_features());
        let (raw, endpoint) = self
            .search_timeline_raw(
                search_user_variables(query.clone(), count, cursor.clone()),
                features.clone(),
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Post,
            endpoint,
            features,
            move |cursor| search_user_variables(query.clone(), count, Some(cursor)),
            parse_user_timeline,
        ))
    }

    /// Similar tweets.
    pub async fn get_similar_tweets(&self, tweet_id: impl Into<String>) -> Result<Vec<Tweet>> {
        let raw = self
            .inner
            .gql_get(
                endpoints::SIMILAR_POSTS,
                json!({"tweet_id": tweet_id.into()}),
                Some(constants::features()),
                None,
            )
            .await?;
        let mut values = Vec::new();
        find_values(&raw, "result", &mut values);
        Ok(values
            .into_iter()
            .filter_map(|v| Tweet::from_value_with_client(v.clone(), Some(self.clone())).ok())
            .collect())
    }

    /// User highlights tweets.
    pub async fn get_user_highlights_tweets(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let user_id = user_id.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::USER_HIGHLIGHTS_TWEETS,
                user_highlights_variables(user_id.clone(), count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::USER_HIGHLIGHTS_TWEETS,
            Some(constants::features()),
            move |cursor| user_highlights_variables(user_id.clone(), count, Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Home For You timeline.
    pub async fn get_timeline(
        &self,
        count: i64,
        seen_tweet_ids: Vec<String>,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let raw = self
            .inner
            .gql_post(
                endpoints::HOME_TIMELINE,
                home_timeline_variables(count, seen_tweet_ids.clone(), cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Post,
            endpoints::HOME_TIMELINE,
            Some(constants::features()),
            move |cursor| home_timeline_variables(count, seen_tweet_ids.clone(), Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Home Following timeline.
    pub async fn get_latest_timeline(
        &self,
        count: i64,
        seen_tweet_ids: Vec<String>,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        let raw = self
            .inner
            .gql_post(
                endpoints::HOME_LATEST_TIMELINE,
                home_timeline_variables(count, seen_tweet_ids.clone(), cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Post,
            endpoints::HOME_LATEST_TIMELINE,
            Some(constants::features()),
            move |cursor| home_timeline_variables(count, seen_tweet_ids.clone(), Some(cursor)),
            parse_tweet_timeline,
        ))
    }

    /// Multiple tweet lookup.
    pub async fn get_tweets_by_ids(&self, ids: Vec<String>) -> Result<Vec<Tweet>> {
        let raw = self
            .inner
            .gql_get(
                endpoints::TWEET_RESULTS_BY_REST_IDS,
                json!({"tweetIds": ids, "includePromotedContent": true, "withBirdwatchNotes": true, "withVoice": true, "withCommunity": true}),
                Some(constants::features()),
                None,
            )
            .await?;
        let mut values = Vec::new();
        find_values(&raw, "result", &mut values);
        Ok(values
            .into_iter()
            .filter_map(|v| Tweet::from_value_with_client(v.clone(), Some(self.clone())).ok())
            .collect())
    }

    /// Retweeters.
    pub async fn get_retweeters(
        &self,
        tweet_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.tweet_engagement_users(endpoints::RETWEETERS, tweet_id.into(), count, cursor)
            .await
    }

    /// Favoriters.
    pub async fn get_favoriters(
        &self,
        tweet_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.tweet_engagement_users(endpoints::FAVORITERS, tweet_id.into(), count, cursor)
            .await
    }

    async fn tweet_engagement_users(
        &self,
        endpoint: GqlEndpoint,
        tweet_id: String,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        let raw = self
            .inner
            .gql_get(
                endpoint,
                tweet_engagement_variables(tweet_id.clone(), count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoint,
            Some(constants::features()),
            move |cursor| tweet_engagement_variables(tweet_id.clone(), count, Some(cursor)),
            parse_user_timeline,
        ))
    }

    /// Python parity helper for tweet engagements.
    pub async fn _get_tweet_engagements(
        &self,
        tweet_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
        endpoint: GqlEndpoint,
    ) -> Result<Timeline<User>> {
        self.tweet_engagement_users(endpoint, tweet_id.into(), count, cursor)
            .await
    }

    /// Community note.
    pub async fn get_community_note(&self, note_id: impl Into<String>) -> Result<CommunityNote> {
        let raw = self
            .inner
            .gql_get(
                endpoints::FETCH_COMMUNITY_NOTE,
                json!({"note_id": note_id.into()}),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(CommunityNote::from_value_with_client(
            raw.pointer("/data/birdwatch_note_by_rest_id")
                .cloned()
                .unwrap_or(raw),
            Some(self.clone()),
        ))
    }

    /// User followers.
    pub async fn get_user_followers(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.user_friendship_users(endpoints::FOLLOWERS, user_id.into(), count, cursor)
            .await
    }

    /// User verified followers.
    pub async fn get_user_verified_followers(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.user_friendship_users(
            endpoints::BLUE_VERIFIED_FOLLOWERS,
            user_id.into(),
            count,
            cursor,
        )
        .await
    }

    /// Followers you know.
    pub async fn get_user_followers_you_know(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.user_friendship_users(endpoints::FOLLOWERS_YOU_KNOW, user_id.into(), count, cursor)
            .await
    }

    /// User following.
    pub async fn get_user_following(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.user_friendship_users(endpoints::FOLLOWING, user_id.into(), count, cursor)
            .await
    }

    /// User subscriptions.
    pub async fn get_user_subscriptions(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.user_friendship_users(
            endpoints::USER_CREATOR_SUBSCRIPTIONS,
            user_id.into(),
            count,
            cursor,
        )
        .await
    }

    async fn user_friendship_users(
        &self,
        endpoint: GqlEndpoint,
        user_id: String,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        let raw = self
            .inner
            .gql_get(
                endpoint,
                friendship_variables(user_id.clone(), count, cursor.clone()),
                Some(constants::features()),
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoint,
            Some(constants::features()),
            move |cursor| friendship_variables(user_id.clone(), count, Some(cursor)),
            parse_user_timeline,
        ))
    }

    /// Python parity helper for user friendship.
    pub async fn _get_user_friendship(
        &self,
        user_id: impl Into<String>,
        count: i64,
        endpoint: GqlEndpoint,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.user_friendship_users(endpoint, user_id.into(), count, cursor)
            .await
    }

    /// Followers ids via v1.1.
    pub async fn get_followers_ids(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<i64>> {
        self.friendship_ids(
            endpoints::v11::followers_ids(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }

    /// Friends ids via v1.1.
    pub async fn get_friends_ids(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<i64>> {
        self.friendship_ids(
            endpoints::v11::friends_ids(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }

    /// Latest followers via v1.1 list endpoint.
    pub async fn get_latest_followers(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.latest_friendship_users(
            endpoints::v11::followers_list(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }

    /// Latest friends via v1.1 list endpoint.
    pub async fn get_latest_friends(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.latest_friendship_users(
            endpoints::v11::friends_list(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }

    async fn latest_friendship_users(
        &self,
        endpoint: String,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        let params = friendship_params(user_id.clone(), screen_name.clone(), count, cursor);
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoint.clone(),
                None,
                Some(params),
                None,
                true,
            )
            .await?;
        Ok(self.pageable_v11_timeline(
            raw,
            move |cursor| {
                (
                    endpoint.clone(),
                    friendship_params(user_id.clone(), screen_name.clone(), count, Some(cursor)),
                )
            },
            parse_latest_friendship_users,
        ))
    }

    /// Python parity helper for v1.1 friendship users.
    pub async fn _get_user_friendship_2(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        endpoint: String,
        cursor: Option<String>,
    ) -> Result<Timeline<User>> {
        self.latest_friendship_users(endpoint, user_id, screen_name, count, cursor)
            .await
    }

    async fn friendship_ids(
        &self,
        endpoint: String,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<i64>> {
        let params = friendship_params(user_id.clone(), screen_name.clone(), count, cursor);
        let raw = self
            .inner
            .request(
                Method::GET,
                endpoint.clone(),
                None,
                Some(params),
                None,
                true,
            )
            .await?;
        Ok(self.pageable_v11_timeline(
            raw,
            move |cursor| {
                (
                    endpoint.clone(),
                    friendship_params(user_id.clone(), screen_name.clone(), count, Some(cursor)),
                )
            },
            parse_friendship_ids,
        ))
    }

    /// Python parity helper for friendship ids.
    pub async fn _get_friendship_ids(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        endpoint: String,
        cursor: Option<String>,
    ) -> Result<Timeline<i64>> {
        self.friendship_ids(endpoint, user_id, screen_name, count, cursor)
            .await
    }

    /// Search list.
    pub async fn search_list(
        &self,
        query: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<List>> {
        let query = query.into();
        let features = Some(constants::list_features());
        let (raw, endpoint) = self
            .search_timeline_raw(
                search_list_variables(query.clone(), count, cursor.clone()),
                features.clone(),
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoint,
            features,
            move |cursor| search_list_variables(query.clone(), count, Some(cursor)),
            parse_list_timeline,
        ))
    }

    /// Search community.
    pub async fn search_community(
        &self,
        query: impl Into<String>,
        cursor: Option<String>,
    ) -> Result<Timeline<Community>> {
        let query = query.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::SEARCH_COMMUNITY,
                search_community_variables(query.clone(), cursor.clone()),
                None,
                None,
            )
            .await?;
        Ok(self.pageable_gql_timeline(
            raw,
            GqlPageMethod::Get,
            endpoints::SEARCH_COMMUNITY,
            None,
            move |cursor| search_community_variables(query.clone(), Some(cursor)),
            parse_community_timeline,
        ))
    }

    /// Request to join community.
    pub async fn request_to_join_community(
        &self,
        community_id: impl Into<String>,
        answer: Option<String>,
    ) -> Result<Community> {
        let raw = self
            .inner
            .gql_post(
                endpoints::REQUEST_TO_JOIN_COMMUNITY,
                json!({"communityId": community_id.into(), "answer": answer.unwrap_or_default()}),
                None,
                None,
            )
            .await?;
        Ok(Community::from_value_with_client(raw, Some(self.clone())))
    }

    /// Get streaming session.
    pub async fn get_streaming_session(
        &self,
        topics: std::collections::BTreeSet<String>,
        auto_reconnect: bool,
    ) -> Result<crate::streaming::StreamingSession> {
        crate::streaming::StreamingSession::connect(
            self.inner.http.clone(),
            self.inner.base_headers(),
            topics,
            auto_reconnect,
        )
        .await
    }

    /// Python parity stream helper.
    pub async fn _stream(
        &self,
        topics: std::collections::BTreeSet<String>,
    ) -> Result<crate::streaming::StreamingSession> {
        self.get_streaming_session(topics, true).await
    }

    /// Python parity update-subscriptions helper.
    pub async fn _update_subscriptions(
        &self,
        session: &mut crate::streaming::StreamingSession,
        subscribe: Option<std::collections::BTreeSet<String>>,
        unsubscribe: Option<std::collections::BTreeSet<String>>,
    ) -> Result<crate::streaming::Payload> {
        session.update_subscriptions(subscribe, unsubscribe).await
    }

    fn more_replies_timeline(&self, tweet_id: String, raw: Value) -> Timeline<Tweet> {
        let entries = first_array_for_key(&raw, "entries");
        let tweets = entries
            .iter()
            .filter(|entry| {
                !entry
                    .get("entryId")
                    .and_then(Value::as_str)
                    .map(|id| id.starts_with("cursor") || id.starts_with("label"))
                    .unwrap_or(false)
            })
            .filter_map(|entry| tweet_from_entry(entry, self))
            .collect();
        let next_cursor = entries.last().and_then(cursor_value_from_entry);
        let fetch = {
            let client = self.clone();
            let tweet_id = tweet_id.clone();
            Arc::new(move |cursor: String| {
                let client = client.clone();
                let tweet_id = tweet_id.clone();
                async move {
                    let raw = client
                        .inner
                        .gql_get(
                            endpoints::TWEET_DETAIL,
                            tweet_detail_variables(tweet_id.clone(), Some(cursor)),
                            Some(constants::features()),
                            Some(json!({"fieldToggles": {"withAuxiliaryUserLabels": false}})),
                        )
                        .await?;
                    Ok(client.more_replies_timeline(tweet_id, raw))
                }
                .boxed()
            })
        };
        Timeline::new(tweets, next_cursor, None, raw).with_page_fetchers(Some(fetch), None)
    }

    fn parse_tweet_detail(&self, tweet_id: String, raw: Value) -> Result<TweetDetail> {
        let entries = first_array_for_key(&raw, "entries");
        let mut focal = None;
        let mut reply_to = Vec::new();
        let mut replies = Vec::new();
        let mut related_tweets = Vec::new();
        let mut thread = Vec::new();

        for entry in &entries {
            let entry_id = entry.get("entryId").and_then(Value::as_str).unwrap_or("");
            if entry_id.starts_with("cursor") {
                continue;
            }
            let Some(tweet) = tweet_from_entry(entry, self) else {
                continue;
            };
            if entry_id.starts_with("tweetdetailrelatedtweets") {
                related_tweets.push(tweet);
                continue;
            }
            if entry_id == format!("tweet-{tweet_id}") {
                focal = Some(tweet);
                continue;
            }
            if focal.is_none() {
                reply_to.push(tweet);
            } else {
                let nested = nested_reply_tweets(entry, self);
                if is_self_thread_entry(entry) {
                    thread.push(tweet.clone());
                    thread.extend(nested.clone());
                }
                replies.push(tweet);
                replies.extend(nested);
            }
        }

        let tweet = focal
            .or_else(|| {
                tweet_result_from_tweet_detail(&raw)
                    .and_then(|v| Tweet::from_value_with_client(v, Some(self.clone())).ok())
            })
            .ok_or(Error::Missing("tweet result"))?;
        let next_cursor = entries.last().and_then(cursor_value_from_entry);
        let replies = Timeline::new(replies, next_cursor.clone(), None, raw.clone());
        Ok(TweetDetail {
            tweet,
            reply_to,
            replies,
            related_tweets,
            thread,
            raw,
        })
    }

    /// Python parity more replies helper.
    pub async fn _get_more_replies(
        &self,
        tweet_id: impl Into<String>,
        cursor: impl Into<String>,
    ) -> Result<Timeline<Tweet>> {
        let tweet_id = tweet_id.into();
        let cursor = cursor.into();
        let raw = self
            .inner
            .gql_get(
                endpoints::TWEET_DETAIL,
                tweet_detail_variables(tweet_id.clone(), Some(cursor)),
                Some(constants::features()),
                Some(json!({"fieldToggles": {"withAuxiliaryUserLabels": false}})),
            )
            .await?;
        Ok(self.more_replies_timeline(tweet_id, raw))
    }

    /// Python parity show-more-replies helper.
    pub async fn _show_more_replies(
        &self,
        tweet_id: impl Into<String>,
        cursor: impl Into<String>,
    ) -> Result<Timeline<Tweet>> {
        let raw = self
            .inner
            .gql_get(
                endpoints::TWEET_DETAIL,
                tweet_detail_variables(tweet_id.into(), Some(cursor.into())),
                Some(constants::features()),
                Some(json!({"fieldToggles": {"withAuxiliaryUserLabels": false}})),
            )
            .await?;
        Ok(show_more_replies_timeline(raw, self))
    }

    /// Python parity user state helper.
    pub async fn _get_user_state(&self) -> Result<Value> {
        self.get(endpoints::v11::user_state()).await
    }
}

/// Guest Twitter/X client.
#[derive(Debug, Clone)]
pub struct GuestClient {
    inner: InnerClient,
}

impl GuestClient {
    fn as_client(&self) -> Client {
        Client {
            inner: self.inner.clone(),
            captcha_solver: None,
        }
    }

    /// Start building a guest client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Create a guest client.
    pub fn new(language: impl Into<Option<String>>) -> Result<Self> {
        ClientBuilder::default().language(language).build_guest()
    }

    /// Base headers.
    pub fn _base_headers(&self) -> HeaderMap {
        self.inner.base_headers()
    }

    /// Current proxy URL if configured.
    pub fn proxy(&self) -> Option<String> {
        self.inner.proxy.clone()
    }

    /// Set or clear proxy, preserving cookies and guest token.
    pub fn set_proxy(&mut self, proxy: Option<String>) -> Result<()> {
        self.inner.set_proxy(proxy)
    }

    /// Raw request.
    pub async fn request(&self, method: Method, url: impl Into<String>) -> Result<Value> {
        self.inner
            .request(method, url.into(), None, None, None, true)
            .await
    }

    /// Raw GET.
    pub async fn get(&self, url: impl Into<String>) -> Result<Value> {
        self.request(Method::GET, url).await
    }

    /// Raw POST JSON.
    pub async fn post(&self, url: impl Into<String>, body: Option<Value>) -> Result<Value> {
        self.inner
            .request(
                Method::POST,
                url.into(),
                None,
                None,
                body.map(RequestBody::Json),
                true,
            )
            .await
    }

    /// Activate guest session and return guest token.
    pub async fn activate(&mut self) -> Result<String> {
        let raw = self
            .inner
            .request(
                Method::POST,
                endpoints::v11::guest_activate(),
                None,
                None,
                None,
                true,
            )
            .await?;
        let token = raw
            .get("guest_token")
            .and_then(Value::as_str)
            .ok_or(Error::Missing("guest_token"))?
            .to_string();
        self.inner.guest_token = Some(token.clone());
        Ok(token)
    }

    /// Search tweets as guest.
    pub async fn search_tweet(
        &self,
        query: impl Into<String>,
        product: TweetSearchProduct,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        self.as_client()
            .search_tweet(query, product, count, cursor)
            .await
    }

    /// Get user by screen name as guest.
    pub async fn get_user_by_screen_name(&self, screen_name: impl Into<String>) -> Result<User> {
        self.as_client().get_user_by_screen_name(screen_name).await
    }

    /// Get user by id as guest.
    pub async fn get_user_by_id(&self, user_id: impl Into<String>) -> Result<User> {
        self.as_client().get_user_by_id(user_id).await
    }

    /// Get tweet by id as guest.
    pub async fn get_tweet_by_id(&self, tweet_id: impl Into<String>) -> Result<Tweet> {
        self.as_client().get_tweet_by_id(tweet_id).await
    }

    /// Get user tweets as guest.
    pub async fn get_user_tweets(
        &self,
        user_id: impl Into<String>,
        tweet_type: TweetType,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        self.as_client()
            .get_user_tweets(user_id, tweet_type, count, cursor)
            .await
    }

    /// Get user highlights as guest.
    pub async fn get_user_highlights_tweets(
        &self,
        user_id: impl Into<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Timeline<Tweet>> {
        self.as_client()
            .get_user_highlights_tweets(user_id, count, cursor)
            .await
    }
}

fn parse_tweet_timeline(raw: Value, client: &Client) -> Timeline<Tweet> {
    let mut result_values = Vec::new();
    find_values(&raw, "result", &mut result_values);
    let tweets = result_values
        .into_iter()
        .filter_map(|value| Tweet::from_value_with_client(value.clone(), Some(client.clone())).ok())
        .collect();
    let next_cursor = cursor_from_raw(&raw, "Bottom");
    let previous_cursor = cursor_from_raw(&raw, "Top");
    Timeline::new(tweets, next_cursor, previous_cursor, raw)
}

fn parse_user_timeline(raw: Value, client: &Client) -> Timeline<User> {
    let mut result_values = Vec::new();
    find_values(&raw, "result", &mut result_values);
    let users = result_values
        .into_iter()
        .filter_map(|value| {
            if value.get("__typename").and_then(Value::as_str) == Some("UserUnavailable") {
                return None;
            }
            User::from_value_with_client(value.clone(), Some(client.clone())).ok()
        })
        .collect();
    let next_cursor = cursor_from_raw(&raw, "Bottom");
    let previous_cursor = cursor_from_raw(&raw, "Top");
    Timeline::new(users, next_cursor, previous_cursor, raw)
}

fn parse_list_timeline(raw: Value, client: &Client) -> Timeline<List> {
    let mut values = Vec::new();
    find_values(&raw, "list", &mut values);
    Timeline::new(
        values
            .into_iter()
            .cloned()
            .map(|value| List::from_value_with_client(value, Some(client.clone())))
            .collect(),
        cursor_from_raw(&raw, "Bottom"),
        cursor_from_raw(&raw, "Top"),
        raw,
    )
}

fn parse_community_timeline(raw: Value, client: &Client) -> Timeline<Community> {
    let mut values = Vec::new();
    find_values(&raw, "community", &mut values);
    Timeline::new(
        values
            .into_iter()
            .cloned()
            .map(|value| Community::from_value_with_client(value, Some(client.clone())))
            .collect(),
        cursor_from_raw(&raw, "Bottom"),
        cursor_from_raw(&raw, "Top"),
        raw,
    )
}

fn parse_community_member_timeline(raw: Value, client: &Client) -> Timeline<CommunityMember> {
    let mut values = Vec::new();
    find_values(&raw, "member", &mut values);
    Timeline::new(
        values
            .into_iter()
            .cloned()
            .map(|value| CommunityMember::from_value_with_client(value, Some(client.clone())))
            .collect(),
        cursor_from_raw(&raw, "Bottom"),
        cursor_from_raw(&raw, "Top"),
        raw,
    )
}

fn parse_notification_timeline(raw: Value, client: &Client) -> Timeline<Notification> {
    let mut values = Vec::new();
    find_values(&raw, "notifications", &mut values);
    let notifications = values
        .into_iter()
        .flat_map(|v| {
            v.as_object()
                .map(|m| m.values().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        })
        .map(|value| Notification::from_value_with_client(value, Some(client.clone())))
        .collect();
    Timeline::new(notifications, cursor_from_raw(&raw, "Bottom"), None, raw)
}

fn parse_latest_friendship_users(raw: Value, client: &Client) -> Timeline<User> {
    let users = raw
        .get("users")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| {
            User::from_value_with_client(crate::utils::build_user_data(&v), Some(client.clone()))
                .ok()
        })
        .collect();
    let next_cursor = raw
        .get("next_cursor")
        .and_then(Value::as_i64)
        .map(|v| v.to_string());
    let previous_cursor = raw
        .get("previous_cursor")
        .and_then(Value::as_i64)
        .map(|v| v.to_string());
    Timeline::new(users, next_cursor, previous_cursor, raw)
}

fn parse_friendship_ids(raw: Value, _client: &Client) -> Timeline<i64> {
    let ids = raw
        .get("ids")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.as_i64())
        .collect();
    let next_cursor = raw
        .get("next_cursor")
        .and_then(Value::as_i64)
        .map(|v| v.to_string());
    let previous_cursor = raw
        .get("previous_cursor")
        .and_then(Value::as_i64)
        .map(|v| v.to_string());
    Timeline::new(ids, next_cursor, previous_cursor, raw)
}

fn parse_places(raw: Value, client: &Client) -> Vec<Place> {
    if let Some(places) = raw.pointer("/result/places").and_then(Value::as_array) {
        return places
            .iter()
            .cloned()
            .map(|value| Place::from_value_with_client(value, Some(client.clone())))
            .collect();
    }
    if let Some(places) = raw.get("places").and_then(Value::as_array) {
        return places
            .iter()
            .cloned()
            .map(|value| Place::from_value_with_client(value, Some(client.clone())))
            .collect();
    }
    raw.as_array()
        .cloned()
        .unwrap_or_else(|| vec![raw])
        .into_iter()
        .map(|value| Place::from_value_with_client(value, Some(client.clone())))
        .collect()
}

fn parse_guide_trends(raw: &Value, category: &str, client: &Client) -> Vec<Trend> {
    let entry_id_prefix = if category == "trending" {
        "trends"
    } else {
        "Guide"
    };
    let entries = first_array_for_key(raw, "entries");
    if let Some(entry) = entries.iter().rev().find(|entry| {
        entry
            .get("entryId")
            .and_then(Value::as_str)
            .map(|id| id.starts_with(entry_id_prefix))
            .unwrap_or(false)
    }) {
        if let Some(items) = entry
            .pointer("/content/timelineModule/items")
            .and_then(Value::as_array)
        {
            return items
                .iter()
                .filter_map(|item| item.pointer("/item/content/trend").cloned())
                .map(|value| Trend::from_value_with_client(value, Some(client.clone())))
                .collect();
        }
    }

    let mut values = Vec::new();
    find_values(raw, "trend", &mut values);
    values
        .into_iter()
        .cloned()
        .map(|value| Trend::from_value_with_client(value, Some(client.clone())))
        .collect()
}

fn created_tweet_result(raw: &Value) -> Option<Value> {
    raw.pointer("/data/create_tweet/tweet_results/result")
        .or_else(|| raw.pointer("/data/notetweet_create/tweet_results/result"))
        .cloned()
        .or_else(|| {
            find_first(raw, "tweet_results")
                .and_then(|v| v.get("result"))
                .cloned()
        })
}

fn first_array_for_key(raw: &Value, key: &str) -> Vec<Value> {
    let mut values = Vec::new();
    find_values(raw, key, &mut values);
    values
        .into_iter()
        .find_map(|value| value.as_array().cloned())
        .unwrap_or_default()
}

fn tweet_result_from_entry(entry: &Value) -> Option<Value> {
    entry
        .pointer("/content/itemContent/tweet_results/result")
        .or_else(|| entry.pointer("/item/itemContent/tweet_results/result"))
        .or_else(|| entry.pointer("/tweet_results/result"))
        .cloned()
        .or_else(|| {
            let mut values = Vec::new();
            find_values(entry, "tweet_results", &mut values);
            values
                .into_iter()
                .find_map(|value| value.get("result").cloned())
        })
}

fn tweet_result_from_tweet_detail(raw: &Value) -> Option<Value> {
    let entries = first_array_for_key(raw, "entries");
    entries
        .iter()
        .find(|entry| {
            entry
                .get("entryId")
                .and_then(Value::as_str)
                .map(|id| id.starts_with("tweet-") || id.starts_with("tweetdetail"))
                .unwrap_or(false)
        })
        .and_then(tweet_result_from_entry)
        .or_else(|| {
            let mut values = Vec::new();
            find_values(raw, "tweet_results", &mut values);
            values
                .into_iter()
                .find_map(|value| value.get("result").cloned())
        })
}

fn tweet_from_entry(entry: &Value, client: &Client) -> Option<Tweet> {
    tweet_result_from_entry(entry)
        .and_then(|value| Tweet::from_value_with_client(value, Some(client.clone())).ok())
}

fn nested_reply_tweets(entry: &Value, client: &Client) -> Vec<Tweet> {
    entry
        .pointer("/content/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .skip(1)
        .filter(|item| {
            item.get("entryId")
                .and_then(Value::as_str)
                .map(|id| id.contains("tweet") && !id.contains("tweetcomposer"))
                .unwrap_or(false)
        })
        .filter_map(|item| tweet_from_entry(item, client))
        .collect()
}

fn is_self_thread_entry(entry: &Value) -> bool {
    let mut values = Vec::new();
    find_values(entry, "tweetDisplayType", &mut values);
    values
        .into_iter()
        .any(|value| value.as_str() == Some("SelfThread"))
}

fn cursor_value_from_entry(entry: &Value) -> Option<String> {
    let entry_id = entry.get("entryId").and_then(Value::as_str)?;
    if !entry_id.starts_with("cursor") {
        return None;
    }
    entry
        .pointer("/content/itemContent/value")
        .or_else(|| entry.pointer("/content/value"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn show_more_replies_timeline(raw: Value, client: &Client) -> Timeline<Tweet> {
    let items = first_array_for_key(&raw, "moduleItems");
    let tweets = items
        .iter()
        .filter(|item| {
            item.get("entryId")
                .and_then(Value::as_str)
                .map(|id| id.contains("tweet"))
                .unwrap_or(false)
        })
        .filter_map(|item| tweet_from_entry(item, client))
        .collect();
    Timeline::new(tweets, None, None, raw)
}

fn guess_media_type(path: Option<&Path>) -> Option<String> {
    path.and_then(|path| mime_guess::from_path(path).first_raw())
        .map(ToOwned::to_owned)
}

fn current_totp(secret: &str) -> Result<String> {
    let normalized: String = secret
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect::<String>()
        .trim_end_matches('=')
        .to_string();
    let key = BASE32_NOPAD
        .decode(normalized.as_bytes())
        .map_err(|e| Error::Unsupported(format!("invalid TOTP secret: {e}")))?;
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Error::Unsupported(format!("system clock before UNIX epoch: {e}")))?;
    totp_at(&key, unix.as_secs())
}

fn totp_at(key: &[u8], unix_secs: u64) -> Result<String> {
    let counter = unix_secs / 30;
    let mut mac = Hmac::<Sha1>::new_from_slice(key)
        .map_err(|e| Error::Unsupported(format!("invalid TOTP key: {e}")))?;
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = (digest[19] & 0x0f) as usize;
    let binary = (((digest[offset] & 0x7f) as u32) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32);
    Ok(format!("{:06}", binary % 1_000_000))
}

fn cursor_from_raw(raw: &Value, cursor_type: &str) -> Option<String> {
    let mut values = Vec::new();
    find_values(raw, "content", &mut values);
    values.into_iter().find_map(|content| {
        let is_cursor = content.get("__typename").and_then(Value::as_str)
            == Some("TimelineTimelineCursor")
            || content.get("entryType").and_then(Value::as_str) == Some("TimelineTimelineCursor");
        if !is_cursor {
            return None;
        }
        let matches_type = content
            .get("cursorType")
            .and_then(Value::as_str)
            .map(|s| s == cursor_type)
            .unwrap_or(false);
        if matches_type {
            content
                .get("value")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        } else {
            None
        }
    })
}

async fn save_cookies(store: Arc<ReqwestCookieStoreMutex>, path: &Path) -> Result<()> {
    let mut bytes = Vec::new();
    {
        let guard = store.lock().map_err(|e| Error::Cookie(e.to_string()))?;
        #[allow(deprecated)]
        guard
            .save_json(&mut bytes)
            .map_err(|e| Error::Cookie(e.to_string()))?;
    }
    fs::write(path, bytes).await?;
    Ok(())
}

async fn load_cookies(store: Arc<ReqwestCookieStoreMutex>, path: &Path) -> Result<()> {
    let bytes = fs::read(path).await?;
    #[allow(deprecated)]
    let loaded = CookieStore::load_json(std::io::Cursor::new(bytes))
        .map_err(|e| Error::Cookie(e.to_string()))?;
    let mut guard = store.lock().map_err(|e| Error::Cookie(e.to_string()))?;
    *guard = loaded;
    Ok(())
}

fn browser_cookie_store(cookies: &Value) -> Result<CookieStore> {
    let values = cookies
        .get("cookies")
        .and_then(Value::as_array)
        .or_else(|| cookies.as_array())
        .ok_or(Error::Missing("cookies"))?;
    let request_url = Url::parse("https://x.com/")?;
    let mut store = CookieStore::default();
    for cookie in values {
        let name = cookie
            .get("name")
            .and_then(Value::as_str)
            .ok_or(Error::Missing("cookie.name"))?;
        let value = cookie
            .get("value")
            .and_then(Value::as_str)
            .ok_or(Error::Missing("cookie.value"))?;
        let domain = cookie
            .get("domain")
            .and_then(Value::as_str)
            .unwrap_or(".x.com");
        let path = cookie.get("path").and_then(Value::as_str).unwrap_or("/");
        let set_cookie = format!("{name}={value}; Domain={domain}; Path={path}");
        store
            .parse(&set_cookie, &request_url)
            .map_err(|e| Error::Cookie(e.to_string()))?;
    }
    Ok(store)
}

fn parse_browser_cookies_json(bytes: &[u8]) -> Result<Value> {
    match serde_json::from_slice(bytes) {
        Ok(value) => Ok(value),
        Err(first_error) => {
            let text = std::str::from_utf8(bytes)
                .map_err(|_| Error::Json(first_error))?
                .trim();
            let wrapped = format!("{{{text}}}");
            serde_json::from_str(&wrapped).map_err(Error::Json)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guess_media_type_uses_path_extension() {
        assert_eq!(
            guess_media_type(Some(Path::new("video.mp4"))).as_deref(),
            Some("video/mp4")
        );
        assert_eq!(guess_media_type(None), None);
    }

    #[test]
    fn remove_duplicate_ct0_cookie_leaves_single_token() {
        let client = Client::new(Some("en-US".to_string())).unwrap();
        {
            let mut store = client.inner.cookie_store.lock().unwrap();
            let root_url = Url::parse("https://x.com/").unwrap();
            let api_url = Url::parse("https://x.com/i/api").unwrap();
            store.parse("ct0=first; Path=/", &root_url).unwrap();
            store.parse("ct0=second; Path=/i", &api_url).unwrap();
        }

        let count_before = client
            .inner
            .cookie_store
            .lock()
            .unwrap()
            .iter_any()
            .filter(|cookie| cookie.name() == "ct0")
            .count();
        assert_eq!(count_before, 2);

        client._remove_duplicate_ct0_cookie();

        let count_after = client
            .inner
            .cookie_store
            .lock()
            .unwrap()
            .iter_any()
            .filter(|cookie| cookie.name() == "ct0")
            .count();
        assert_eq!(count_after, 1);
    }

    #[test]
    fn create_tweet_variables_include_extended_options() {
        let variables = create_tweet_variables(
            "hello".into(),
            vec![json!({"media_id": "1", "tagged_users": []})],
            CreateTweetOptions {
                poll_uri: Some("card://poll".into()),
                reply_to: Some("10".into()),
                conversation_control: Some(ConversationControl::Mentioned),
                attachment_url: Some("https://x.com/example/status/1".into()),
                community_id: Some("123".into()),
                share_with_followers: true,
                richtext_options: Some(json!([{"from_index": 0, "to_index": 5}])),
                edit_tweet_id: Some("9".into()),
                ..Default::default()
            },
        );

        assert_eq!(variables["card_uri"], "card://poll");
        assert_eq!(variables["reply"]["in_reply_to_tweet_id"], "10");
        assert_eq!(variables["conversation_control"]["mode"], "ByInvitation");
        assert_eq!(
            variables["attachment_url"],
            "https://x.com/example/status/1"
        );
        assert_eq!(variables["semantic_annotation_ids"][0]["entity_id"], "123");
        assert_eq!(variables["broadcast"], true);
        assert_eq!(
            variables["richtext_options"]["richtext_tags"][0]["to_index"],
            5
        );
        assert_eq!(variables["edit_options"]["previous_tweet_id"], "9");
    }

    #[test]
    fn more_replies_timeline_parses_entries_and_next_cursor() {
        let client = Client::new(Some("en-US".to_string())).unwrap();
        let raw = json!({
            "data": {
                "threaded_conversation_with_injections_v2": {
                    "instructions": [{
                        "entries": [
                            {"entryId": "label-1", "content": {}},
                            tweet_entry("tweet-1", "1"),
                            {"entryId": "cursor-bottom", "content": {"itemContent": {"value": "next-token"}}}
                        ]
                    }]
                }
            }
        });

        let timeline = client.more_replies_timeline("root".into(), raw);

        assert_eq!(timeline.items.len(), 1);
        assert_eq!(timeline.items[0].id, "1");
        assert_eq!(timeline.next_cursor.as_deref(), Some("next-token"));
    }

    #[test]
    fn show_more_replies_timeline_parses_module_items() {
        let client = Client::new(Some("en-US".to_string())).unwrap();
        let raw = json!({
            "moduleItems": [
                {"entryId": "label-1", "item": {}},
                tweet_entry("conversationthread-tweet-2", "2")
            ]
        });

        let timeline = show_more_replies_timeline(raw, &client);

        assert_eq!(timeline.items.len(), 1);
        assert_eq!(timeline.items[0].id, "2");
        assert!(timeline.next_cursor.is_none());
    }

    #[test]
    fn totp_matches_rfc_6238_vector() {
        let code = totp_at(b"12345678901234567890", 59).unwrap();
        assert_eq!(code, "287082");
    }

    #[test]
    fn tweet_detail_extracts_focal_tweet() {
        let raw = json!({"entries": [tweet_entry("tweet-123", "123")]});
        let result = tweet_result_from_tweet_detail(&raw).unwrap();
        assert_eq!(result["rest_id"], "123");
    }

    #[test]
    fn guide_trends_prefers_python_entry_shape() {
        let client = Client::new(Some("en-US".to_string())).unwrap();
        let raw = json!({
            "entries": [{
                "entryId": "trends-1",
                "content": {
                    "timelineModule": {
                        "items": [{
                            "item": {
                                "content": {
                                    "trend": {"name": "Rust", "trend_url": {"url": "https://x.com/search?q=Rust"}}
                                }
                            }
                        }]
                    }
                }
            }]
        });

        let trends = parse_guide_trends(&raw, "trending", &client);

        assert_eq!(trends.len(), 1);
        assert_eq!(
            trends[0].raw.get("name").and_then(Value::as_str),
            Some("Rust")
        );
    }

    #[test]
    fn api_error_mapping_covers_python_specific_codes() {
        assert_eq!(
            api_error_from_json(&json!({"errors": [{"code": 187}]})),
            Some(ApiErrorKind::DuplicateTweet)
        );
        assert_eq!(
            api_error_from_json(&json!({"errors": [{"code": 324}]})),
            Some(ApiErrorKind::InvalidMedia)
        );
        assert_eq!(
            api_error_from_json(&json!({"errors": [{"code": 144}]})),
            Some(ApiErrorKind::TweetNotAvailable)
        );
    }

    #[test]
    fn set_proxy_updates_and_clears_proxy() {
        let mut client = Client::new(Some("en-US".to_string())).unwrap();
        client
            .set_proxy(Some("http://127.0.0.1:8080".into()))
            .unwrap();
        assert_eq!(client.proxy().as_deref(), Some("http://127.0.0.1:8080"));
        client.set_proxy(None).unwrap();
        assert!(client.proxy().is_none());
    }

    #[test]
    fn tweet_detail_collects_reply_to_replies_related_and_thread() {
        let client = Client::new(Some("en-US".to_string())).unwrap();
        let raw = json!({
            "entries": [
                tweet_entry("tweet-parent", "10"),
                tweet_entry("tweet-20", "20"),
                {
                    "entryId": "conversationthread-1",
                    "content": {
                        "tweetDisplayType": "SelfThread",
                        "itemContent": {"tweet_results": {"result": tweet_result("21")}},
                        "items": [
                            {"entryId": "conversationthread-root", "item": {}},
                            tweet_entry("conversationthread-tweet-22", "22")
                        ]
                    }
                },
                tweet_entry("tweetdetailrelatedtweets-1", "30"),
                {"entryId": "cursor-bottom", "content": {"itemContent": {"value": "next"}}}
            ]
        });

        let detail = client.parse_tweet_detail("20".into(), raw).unwrap();

        assert_eq!(detail.tweet.id, "20");
        assert_eq!(detail.reply_to.len(), 1);
        assert_eq!(detail.replies.items.len(), 2);
        assert_eq!(detail.related_tweets.len(), 1);
        assert_eq!(detail.thread.len(), 2);
        assert_eq!(detail.replies.next_cursor.as_deref(), Some("next"));
    }

    #[test]
    fn browser_cookie_store_loads_browser_shape() {
        let store = browser_cookie_store(&json!({
            "cookies": [
                {"name": "auth_token", "value": "token"},
                {"name": "ct0", "value": "csrf"}
            ]
        }))
        .unwrap();

        let names: Vec<_> = store.iter_any().map(|cookie| cookie.name()).collect();
        assert!(names.contains(&"auth_token"));
        assert!(names.contains(&"ct0"));
    }

    #[test]
    fn parse_browser_cookies_json_accepts_fragment_shape() {
        let value = parse_browser_cookies_json(br#""cookies": [{"name": "ct0", "value": "csrf"}]"#)
            .unwrap();
        assert_eq!(value["cookies"][0]["name"], "ct0");
    }

    fn tweet_entry(entry_id: &str, tweet_id: &str) -> Value {
        json!({
            "entryId": entry_id,
            "content": {
                "itemContent": {
                    "tweet_results": {
                        "result": tweet_result(tweet_id)
                    }
                }
            }
        })
    }

    fn tweet_result(tweet_id: &str) -> Value {
        json!({
            "rest_id": tweet_id,
            "core": {
                "user_results": {
                    "result": {
                        "rest_id": "100",
                        "legacy": {"name": "Example", "screen_name": "example"}
                    }
                }
            },
            "legacy": {
                "full_text": "reply",
                "is_quote_status": false,
                "entities": {"hashtags": [], "urls": []}
            }
        })
    }
}
