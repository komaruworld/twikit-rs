//! Error types.

use reqwest::header::HeaderMap;
use serde_json::Value;
use thiserror::Error as ThisError;

/// Crate result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors returned by the client.
#[derive(Debug, ThisError)]
pub enum Error {
    /// Request failed before a response was received.
    #[error("request failed: {0}")]
    Request(#[from] reqwest::Error),
    /// JSON serialization or parsing failed.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// URL parsing failed.
    #[error("url error: {0}")]
    Url(#[from] url::ParseError),
    /// I/O failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Cookie store failed.
    #[error("cookie error: {0}")]
    Cookie(String),
    /// HTTP response mapped to a Twitter/X API error.
    #[error("{kind}: status {status}, body: {body}")]
    Api {
        /// Error kind.
        kind: ApiErrorKind,
        /// HTTP status code.
        status: u16,
        /// Response headers.
        headers: Box<HeaderMap>,
        /// Response body.
        body: String,
        /// Parsed JSON body when available.
        json: Option<Value>,
    },
    /// Expected data was not present in the response.
    #[error("missing field or object: {0}")]
    Missing(&'static str),
    /// API payload was structurally valid JSON but unsupported.
    #[error("unsupported payload: {0}")]
    Unsupported(String),
    /// Flow reached a task that needs caller input or a configured integration.
    #[error("interactive flow required: {0}")]
    Interactive(String),
}

/// HTTP/API error class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiErrorKind {
    /// 400.
    BadRequest,
    /// 401.
    Unauthorized,
    /// 403.
    Forbidden,
    /// 404.
    NotFound,
    /// 408.
    RequestTimeout,
    /// 429.
    TooManyRequests,
    /// 5xx.
    ServerError,
    /// Account suspended from error code 37 or 64.
    AccountSuspended,
    /// Account locked from error code 326.
    AccountLocked,
    /// Duplicate tweet from error code 187.
    DuplicateTweet,
    /// Invalid media from error code 324.
    InvalidMedia,
    /// Tweet is unavailable.
    TweetNotAvailable,
    /// User not found.
    UserNotFound,
    /// User unavailable.
    UserUnavailable,
    /// Any other API error.
    Twitter,
}

impl std::fmt::Display for ApiErrorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::BadRequest => "bad request",
            Self::Unauthorized => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::NotFound => "not found",
            Self::RequestTimeout => "request timeout",
            Self::TooManyRequests => "too many requests",
            Self::ServerError => "server error",
            Self::AccountSuspended => "account suspended",
            Self::AccountLocked => "account locked",
            Self::DuplicateTweet => "duplicate tweet",
            Self::InvalidMedia => "invalid media",
            Self::TweetNotAvailable => "tweet not available",
            Self::UserNotFound => "user not found",
            Self::UserUnavailable => "user unavailable",
            Self::Twitter => "twitter error",
        };
        f.write_str(s)
    }
}

pub(crate) fn kind_for_status(status: u16) -> ApiErrorKind {
    match status {
        400 => ApiErrorKind::BadRequest,
        401 => ApiErrorKind::Unauthorized,
        403 => ApiErrorKind::Forbidden,
        404 => ApiErrorKind::NotFound,
        408 => ApiErrorKind::RequestTimeout,
        429 => ApiErrorKind::TooManyRequests,
        500..=599 => ApiErrorKind::ServerError,
        _ => ApiErrorKind::Twitter,
    }
}
