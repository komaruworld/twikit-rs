//! Streaming topic helpers and payload model.

use std::pin::Pin;
use std::sync::Arc;

use futures_core::Stream;
use futures_util::stream;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::endpoints;
use crate::error::{Error, Result};

type PayloadStream = Pin<Box<dyn Stream<Item = Result<(String, Payload)>> + Send>>;

/// Streaming session.
pub struct StreamingSession {
    /// Session id.
    pub id: String,
    /// Subscribed topics.
    pub topics: std::collections::BTreeSet<String>,
    /// Auto reconnect flag.
    pub auto_reconnect: bool,
    http: reqwest::Client,
    headers: HeaderMap,
    events_url: String,
    update_url: String,
    stream_factory:
        Option<Arc<dyn Fn(std::collections::BTreeSet<String>) -> PayloadStream + Send + Sync>>,
    stream: Option<PayloadStream>,
}

impl std::fmt::Debug for StreamingSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamingSession")
            .field("id", &self.id)
            .field("topics", &self.topics)
            .field("auto_reconnect", &self.auto_reconnect)
            .finish_non_exhaustive()
    }
}

impl StreamingSession {
    /// Create a streaming session backed by the live pipeline endpoint.
    pub async fn connect(
        http: reqwest::Client,
        mut headers: HeaderMap,
        topics: std::collections::BTreeSet<String>,
        auto_reconnect: bool,
    ) -> Result<Self> {
        headers.remove(CONTENT_TYPE);
        let mut session = Self {
            id: String::new(),
            topics,
            auto_reconnect,
            http,
            headers,
            events_url: endpoints::v11::live_pipeline_events(),
            update_url: endpoints::v11::live_pipeline_update_subscriptions(),
            stream_factory: None,
            stream: None,
        };
        let (_, payload) = session.reconnect().await?;
        session.id = payload
            .config
            .as_ref()
            .map(|config| config.session_id.clone())
            .or_else(|| {
                payload
                    .raw
                    .pointer("/config/session_id")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
            })
            .ok_or(Error::Missing("stream config.session_id"))?;
        Ok(session)
    }

    /// Construct a session for tests or custom transports.
    pub fn with_stream_factory(
        id: impl Into<String>,
        topics: std::collections::BTreeSet<String>,
        auto_reconnect: bool,
        factory: impl Fn(std::collections::BTreeSet<String>) -> PayloadStream + Send + Sync + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            topics,
            auto_reconnect,
            http: reqwest::Client::new(),
            headers: HeaderMap::new(),
            events_url: endpoints::v11::live_pipeline_events(),
            update_url: endpoints::v11::live_pipeline_update_subscriptions(),
            stream_factory: Some(Arc::new(factory)),
            stream: None,
        }
    }

    /// Reconnect the session and return the first config event.
    pub async fn reconnect(&mut self) -> Result<(String, Payload)> {
        let mut stream = self.open_stream();
        let Some(first) = stream.next().await else {
            return Err(Error::Missing("stream config event"));
        };
        let (topic, payload) = first?;
        if let Some(config) = &payload.config {
            self.id = config.session_id.clone();
        } else if let Some(session_id) = payload
            .raw
            .pointer("/config/session_id")
            .and_then(Value::as_str)
        {
            self.id = session_id.to_owned();
        }
        self.stream = Some(stream);
        Ok((topic, payload))
    }

    /// Read the next event, reconnecting at EOF when enabled.
    pub async fn next_event(&mut self) -> Result<Option<(String, Payload)>> {
        loop {
            if self.stream.is_none() {
                self.reconnect().await?;
            }
            if let Some(stream) = &mut self.stream {
                if let Some(item) = stream.next().await {
                    return item.map(Some);
                }
            }
            self.stream = None;
            if !self.auto_reconnect {
                return Ok(None);
            }
        }
    }

    /// Python-style async iterator next item.
    pub async fn next(&mut self) -> Result<Option<(String, Payload)>> {
        self.next_event().await
    }

    /// Consume the session as a Rust stream of events.
    pub fn into_stream(self) -> PayloadStream {
        Box::pin(stream::unfold(self, |mut session| async {
            match session.next_event().await {
                Ok(Some(item)) => Some((Ok(item), session)),
                Ok(None) => None,
                Err(error) => Some((Err(error), session)),
            }
        }))
    }

    /// Update local subscriptions.
    pub async fn update_subscriptions(
        &mut self,
        subscribe: Option<std::collections::BTreeSet<String>>,
        unsubscribe: Option<std::collections::BTreeSet<String>>,
    ) -> Result<Payload> {
        let unsubscribe = unsubscribe.unwrap_or_default();
        let subscribe = subscribe.unwrap_or_default();

        if !self.update_url.is_empty() && !self.id.is_empty() && self.stream_factory.is_none() {
            let mut headers = self.headers.clone();
            headers.insert(
                "LivePipeline-Session",
                self.id.parse().expect("valid session id header"),
            );
            let response = self
                .http
                .post(&self.update_url)
                .headers(headers)
                .form(&[
                    (
                        "sub_topics",
                        serde_json::to_string(&subscribe.iter().cloned().collect::<Vec<_>>())?,
                    ),
                    (
                        "unsub_topics",
                        serde_json::to_string(&unsubscribe.iter().cloned().collect::<Vec<_>>())?,
                    ),
                ])
                .send()
                .await?
                .json::<Value>()
                .await?;
            for topic in &unsubscribe {
                self.topics.remove(topic);
            }
            self.topics.extend(subscribe);
            return Ok(Payload::from_value(response));
        }

        for topic in unsubscribe {
            self.topics.remove(&topic);
        }
        self.topics.extend(subscribe);
        Ok(Payload::from_value(Value::Null))
    }

    /// Return a fresh async-iterator style session handle.
    pub fn __aiter__(&self) -> Self {
        Self {
            id: self.id.clone(),
            topics: self.topics.clone(),
            auto_reconnect: self.auto_reconnect,
            http: self.http.clone(),
            headers: self.headers.clone(),
            events_url: self.events_url.clone(),
            update_url: self.update_url.clone(),
            stream_factory: self.stream_factory.clone(),
            stream: None,
        }
    }

    fn open_stream(&self) -> PayloadStream {
        if let Some(factory) = &self.stream_factory {
            return factory(self.topics.clone());
        }
        let http = self.http.clone();
        let headers = self.headers.clone();
        let mut url = Url::parse(&self.events_url).expect("valid live pipeline URL");
        url.query_pairs_mut().append_pair(
            "topics",
            &self.topics.iter().cloned().collect::<Vec<_>>().join(","),
        );
        Box::pin(async_stream::try_stream! {
            let response = http.get(url).headers(headers).send().await?;
            let mut lines = response.bytes_stream();
            let mut buffer = Vec::new();
            while let Some(chunk) = lines.next().await {
                for byte in chunk? {
                    if byte == b'\n' {
                        if let Some(item) = parse_stream_line(&buffer)? {
                            yield item;
                        }
                        buffer.clear();
                    } else {
                        buffer.push(byte);
                    }
                }
            }
            if !buffer.is_empty() {
                if let Some(item) = parse_stream_line(&buffer)? {
                    yield item;
                }
            }
        })
    }
}

/// Streaming payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payload {
    /// Event topic.
    pub topic: Option<String>,
    /// Event type/name.
    pub event: Option<String>,
    /// Config event.
    pub config: Option<ConfigEvent>,
    /// Subscriptions event.
    pub subscriptions: Option<SubscriptionsEvent>,
    /// Tweet engagement event.
    pub tweet_engagement: Option<TweetEngagementEvent>,
    /// DM update event.
    pub dm_update: Option<DMUpdateEvent>,
    /// DM typing event.
    pub dm_typing: Option<DMTypingEvent>,
    /// Raw payload data.
    pub raw: Value,
}

/// Config event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigEvent {
    /// Session id.
    pub session_id: String,
    /// Subscription TTL.
    pub subscription_ttl_millis: i64,
    /// Heartbeat interval.
    pub heartbeat_millis: i64,
}

/// Subscriptions event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionsEvent {
    /// Subscription errors.
    pub errors: Vec<Value>,
}

/// Tweet engagement event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweetEngagementEvent {
    /// Like count.
    pub like_count: Option<String>,
    /// Retweet count.
    pub retweet_count: Option<String>,
    /// View count.
    pub view_count: Option<String>,
    /// View count state.
    pub view_count_state: Option<String>,
    /// Quote count.
    pub quote_count: Option<i64>,
    /// Reply count.
    pub reply_count: Option<i64>,
}

/// DM update event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DMUpdateEvent {
    /// Conversation id.
    pub conversation_id: String,
    /// User id.
    pub user_id: String,
}

/// DM typing event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DMTypingEvent {
    /// Conversation id.
    pub conversation_id: String,
    /// User id.
    pub user_id: String,
}

impl Payload {
    /// Build from raw JSON.
    pub fn from_value(raw: Value) -> Self {
        Self {
            topic: raw
                .get("topic")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            event: raw
                .get("event")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            config: parse_config(raw.get("config").unwrap_or(&raw)),
            subscriptions: raw.get("subscriptions").and_then(parse_subscriptions),
            tweet_engagement: raw.get("tweet_engagement").and_then(parse_tweet_engagement),
            dm_update: raw.get("dm_update").and_then(parse_dm_update),
            dm_typing: raw.get("dm_typing").and_then(parse_dm_typing),
            raw,
        }
    }
}

fn parse_stream_line(line: &[u8]) -> Result<Option<(String, Payload)>> {
    let text = std::str::from_utf8(line).map_err(|e| Error::Unsupported(e.to_string()))?;
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let data = match serde_json::from_str::<Value>(text) {
        Ok(data) => data,
        Err(_) => return Ok(None),
    };
    let topic = data
        .get("topic")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let payload = data.get("payload").cloned().unwrap_or(data);
    Ok(Some((topic, Payload::from_value(payload))))
}

fn parse_config(value: &Value) -> Option<ConfigEvent> {
    Some(ConfigEvent {
        session_id: value.get("session_id")?.as_str()?.to_owned(),
        subscription_ttl_millis: value.get("subscription_ttl_millis")?.as_i64()?,
        heartbeat_millis: value.get("heartbeat_millis")?.as_i64()?,
    })
}

fn parse_subscriptions(value: &Value) -> Option<SubscriptionsEvent> {
    Some(SubscriptionsEvent {
        errors: value
            .get("errors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    })
}

fn parse_tweet_engagement(value: &Value) -> Option<TweetEngagementEvent> {
    let view = value.get("view_count_info");
    Some(TweetEngagementEvent {
        like_count: value
            .get("like_count")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        retweet_count: value
            .get("retweet_count")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        view_count: view
            .and_then(|v| v.get("count"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        view_count_state: view
            .and_then(|v| v.get("state"))
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        quote_count: value.get("quote_count").and_then(Value::as_i64),
        reply_count: value.get("reply_count").and_then(Value::as_i64),
    })
}

fn parse_dm_update(value: &Value) -> Option<DMUpdateEvent> {
    Some(DMUpdateEvent {
        conversation_id: value.get("conversation_id")?.as_str()?.to_owned(),
        user_id: value.get("user_id")?.as_str()?.to_owned(),
    })
}

fn parse_dm_typing(value: &Value) -> Option<DMTypingEvent> {
    Some(DMTypingEvent {
        conversation_id: value.get("conversation_id")?.as_str()?.to_owned(),
        user_id: value.get("user_id")?.as_str()?.to_owned(),
    })
}

/// Topic builders matching twikit.
pub struct Topic;

impl Topic {
    /// Tweet engagement topic.
    pub fn tweet_engagement(tweet_id: &str) -> String {
        format!("/tweet_engagement/{tweet_id}")
    }

    /// DM update topic.
    pub fn dm_update(conversation_id: &str) -> String {
        format!("/dm_update/{conversation_id}")
    }

    /// DM typing topic.
    pub fn dm_typing(conversation_id: &str) -> String {
        format!("/dm_typing/{conversation_id}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn reconnect_uses_mock_stream_and_updates_session_id() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_factory = calls.clone();
        let topics = std::collections::BTreeSet::from([Topic::tweet_engagement("1")]);
        let mut session =
            StreamingSession::with_stream_factory("old", topics, true, move |_topics| {
                let call = calls_for_factory.fetch_add(1, Ordering::SeqCst) + 1;
                Box::pin(async_stream::try_stream! {
                    yield (
                        String::new(),
                        Payload::from_value(json!({
                            "config": {
                                "session_id": format!("session-{call}"),
                                "subscription_ttl_millis": 1000,
                                "heartbeat_millis": 100
                            }
                        })),
                    );
                })
            });

        let (_, first) = session.reconnect().await.unwrap();
        assert_eq!(first.config.unwrap().session_id, "session-1");
        assert_eq!(session.id, "session-1");

        let (_, second) = session.reconnect().await.unwrap();
        assert_eq!(second.config.unwrap().session_id, "session-2");
        assert_eq!(session.id, "session-2");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn next_next_event_aiter_and_into_stream_read_events() {
        let topics = std::collections::BTreeSet::from([Topic::dm_update("1")]);
        let factory = move |_topics| -> PayloadStream {
            Box::pin(async_stream::try_stream! {
                yield (
                    String::new(),
                    Payload::from_value(json!({
                        "config": {
                            "session_id": "s1",
                            "subscription_ttl_millis": 1000,
                            "heartbeat_millis": 100
                        }
                    })),
                );
                yield (
                    "topic-1".to_owned(),
                    Payload::from_value(json!({
                        "event": "dm_update",
                        "dm_update": {"conversation_id": "c1", "user_id": "u1"}
                    })),
                );
                yield (
                    "topic-2".to_owned(),
                    Payload::from_value(json!({
                        "event": "dm_typing",
                        "dm_typing": {"conversation_id": "c1", "user_id": "u2"}
                    })),
                );
            })
        };
        let mut session = StreamingSession::with_stream_factory("s1", topics, false, factory);

        let first = session.next().await.unwrap().unwrap();
        assert_eq!(first.0, "topic-1");
        assert_eq!(
            first
                .1
                .dm_update
                .as_ref()
                .map(|event| event.user_id.as_str()),
            Some("u1")
        );

        let second = session.next_event().await.unwrap().unwrap();
        assert_eq!(second.0, "topic-2");
        assert!(session.next().await.unwrap().is_none());

        let mut iter_session = session.__aiter__();
        assert_eq!(iter_session.next().await.unwrap().unwrap().0, "topic-1");

        let mut stream = iter_session.__aiter__().into_stream();
        assert_eq!(stream.next().await.unwrap().unwrap().0, "topic-1");
        assert_eq!(stream.next().await.unwrap().unwrap().0, "topic-2");
        assert!(stream.next().await.is_none());
    }
}
