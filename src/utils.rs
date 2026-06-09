//! Utility helpers for nested Twitter/X JSON payloads.

use chrono::{DateTime, FixedOffset, NaiveDateTime};
use serde_json::{Map, Value};

use crate::error::{Error, Result};

/// Recursively find all values under `key`.
pub fn find_values<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            if let Some(found) = map.get(key) {
                out.push(found);
            }
            for child in map.values() {
                find_values(child, key, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                find_values(child, key, out);
            }
        }
        _ => {}
    }
}

/// Recursively find the first value under `key`.
pub fn find_first<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if let Some(found) = map.get(key) {
                return Some(found);
            }
            map.values().find_map(|child| find_first(child, key))
        }
        Value::Array(items) => items.iter().find_map(|child| find_first(child, key)),
        _ => None,
    }
}

/// Extract a GraphQL query id from a URL.
pub fn get_query_id(url: &str) -> Option<&str> {
    url.rsplit('/').nth(1)
}

/// Convert nested variables/features to query string pairs.
pub fn flatten_params<K: AsRef<str>>(params: &[(K, Value)]) -> Result<Vec<(String, String)>> {
    params
        .iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                Value::Null => String::new(),
                Value::Array(_) | Value::Object(_) => serde_json::to_string(value)?,
            };
            Ok((key.as_ref().to_string(), text))
        })
        .collect()
}

/// Parse Twitter timestamp format.
pub fn parse_twitter_datetime(value: &str) -> Result<DateTime<FixedOffset>> {
    DateTime::parse_from_str(value, "%a %b %d %H:%M:%S %z %Y").or_else(|_| {
        let naive = NaiveDateTime::parse_from_str(value, "%a %b %d %H:%M:%S %Y")
            .map_err(|_| Error::Unsupported(format!("invalid timestamp {value:?}")))?;
        Ok(DateTime::<FixedOffset>::from_naive_utc_and_offset(
            naive,
            FixedOffset::east_opt(0).expect("valid fixed offset"),
        ))
    })
}

/// Build GraphQL-compatible tweet data from v1.1 tweet JSON.
pub fn build_tweet_data(raw: &Value) -> Value {
    let mut root = raw.as_object().cloned().unwrap_or_default();
    root.insert(
        "rest_id".into(),
        raw.get("id").cloned().unwrap_or(Value::Null),
    );
    root.insert("is_translatable".into(), Value::Null);
    root.insert("views".into(), Value::Object(Map::new()));
    root.insert("edit_control".into(), Value::Object(Map::new()));

    let mut legacy = Map::new();
    for key in [
        "created_at",
        "lang",
        "is_quote_status",
        "in_reply_to_status_id_str",
        "retweeted_status_result",
        "possibly_sensitive",
        "possibly_sensitive_editable",
        "quote_count",
        "entities",
        "reply_count",
        "favorite_count",
        "favorited",
        "retweet_count",
    ] {
        legacy.insert(key.into(), raw.get(key).cloned().unwrap_or(Value::Null));
    }
    legacy.insert(
        "full_text".into(),
        raw.get("full_text")
            .or_else(|| raw.get("text"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    root.insert("legacy".into(), Value::Object(legacy));
    Value::Object(root)
}

/// Build GraphQL-compatible user data from v1.1 user JSON.
pub fn build_user_data(raw: &Value) -> Value {
    let mut root = raw.as_object().cloned().unwrap_or_default();
    root.insert(
        "rest_id".into(),
        raw.get("id").cloned().unwrap_or(Value::Null),
    );
    root.insert(
        "is_blue_verified".into(),
        raw.get("ext_is_blue_verified")
            .cloned()
            .unwrap_or(Value::Null),
    );

    let mut legacy = Map::new();
    for key in [
        "created_at",
        "name",
        "screen_name",
        "profile_image_url_https",
        "location",
        "description",
        "entities",
        "pinned_tweet_ids_str",
        "verified",
        "possibly_sensitive",
        "can_dm",
        "can_media_tag",
        "want_retweets",
        "default_profile",
        "default_profile_image",
        "has_custom_timelines",
        "followers_count",
        "fast_followers_count",
        "normal_followers_count",
        "friends_count",
        "favourites_count",
        "listed_count",
        "media_count",
        "statuses_count",
        "is_translator",
        "translator_type",
        "withheld_in_countries",
        "url",
        "profile_banner_url",
    ] {
        legacy.insert(key.into(), raw.get(key).cloned().unwrap_or(Value::Null));
    }
    root.insert("legacy".into(), Value::Object(legacy));
    Value::Object(root)
}

/// Return a string field.
pub fn str_field<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter()
        .try_fold(value, |current, key| current.get(*key))
        .and_then(Value::as_str)
}

/// Return a bool field with default.
pub fn bool_field(value: &Value, path: &[&str], default: bool) -> bool {
    path.iter()
        .try_fold(value, |current, key| current.get(*key))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

/// Return an i64 field.
pub fn i64_field(value: &Value, path: &[&str]) -> Option<i64> {
    path.iter()
        .try_fold(value, |current, key| current.get(*key))
        .and_then(Value::as_i64)
}
