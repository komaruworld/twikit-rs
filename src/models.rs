//! Typed models backed by raw Twitter/X JSON.

use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{Client, TweetType};
use crate::error::{Error, Result};
use crate::media::{media_from_tweet, Media};
use crate::result::Timeline;
use crate::utils::{bool_field, i64_field, parse_twitter_datetime, str_field};

/// Twitter/X user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    /// Client handle for object convenience methods.
    #[serde(skip)]
    pub client: Option<Client>,
    /// User id.
    pub id: String,
    /// Account creation timestamp as returned by X.
    pub created_at: Option<String>,
    /// Display name.
    pub name: Option<String>,
    /// Screen name without @.
    pub screen_name: Option<String>,
    /// Profile image URL.
    pub profile_image_url: Option<String>,
    /// Profile banner URL.
    pub profile_banner_url: Option<String>,
    /// Profile URL.
    pub url: Option<String>,
    /// Location text.
    pub location: Option<String>,
    /// Description text.
    pub description: Option<String>,
    /// Blue verified flag.
    pub is_blue_verified: bool,
    /// Legacy verified flag.
    pub verified: bool,
    /// Protected account flag.
    pub protected: bool,
    /// Follower count.
    pub followers_count: Option<i64>,
    /// Following count.
    pub following_count: Option<i64>,
    /// Tweet/status count.
    pub statuses_count: Option<i64>,
    /// Raw source payload.
    pub raw: Value,
}

impl User {
    /// Parse a user from GraphQL user result data.
    pub fn from_value(data: Value) -> Result<Self> {
        Self::from_value_with_client(data, None)
    }

    /// Parse a user and attach a client for convenience methods.
    pub fn from_value_with_client(data: Value, client: Option<Client>) -> Result<Self> {
        let id = str_field(&data, &["rest_id"])
            .or_else(|| str_field(&data, &["id_str"]))
            .or_else(|| str_field(&data, &["id"]))
            .ok_or(Error::Missing("user.rest_id"))?
            .to_string();

        Ok(Self {
            client,
            id,
            created_at: str_field(&data, &["legacy", "created_at"]).map(ToOwned::to_owned),
            name: str_field(&data, &["legacy", "name"]).map(ToOwned::to_owned),
            screen_name: str_field(&data, &["legacy", "screen_name"]).map(ToOwned::to_owned),
            profile_image_url: str_field(&data, &["legacy", "profile_image_url_https"])
                .map(ToOwned::to_owned),
            profile_banner_url: str_field(&data, &["legacy", "profile_banner_url"])
                .map(ToOwned::to_owned),
            url: str_field(&data, &["legacy", "url"]).map(ToOwned::to_owned),
            location: str_field(&data, &["legacy", "location"]).map(ToOwned::to_owned),
            description: str_field(&data, &["legacy", "description"]).map(ToOwned::to_owned),
            is_blue_verified: bool_field(&data, &["is_blue_verified"], false),
            verified: bool_field(&data, &["legacy", "verified"], false),
            protected: bool_field(&data, &["legacy", "protected"], false),
            followers_count: i64_field(&data, &["legacy", "followers_count"]),
            following_count: i64_field(&data, &["legacy", "friends_count"]),
            statuses_count: i64_field(&data, &["legacy", "statuses_count"]),
            raw: data,
        })
    }

    /// Parsed account creation datetime.
    pub fn created_at_datetime(&self) -> Option<Result<DateTime<FixedOffset>>> {
        self.created_at.as_deref().map(parse_twitter_datetime)
    }

    /// Follow this user.
    pub async fn follow(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.follow_user(&self.id).await?,
        )?)
    }
    /// Unfollow this user.
    pub async fn unfollow(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.unfollow_user(&self.id).await?,
        )?)
    }
    /// Block this user.
    pub async fn block(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.block_user(&self.id).await?,
        )?)
    }
    /// Unblock this user.
    pub async fn unblock(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.unblock_user(&self.id).await?,
        )?)
    }
    /// Mute this user.
    pub async fn mute(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.mute_user(&self.id).await?,
        )?)
    }
    /// Unmute this user.
    pub async fn unmute(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.unmute_user(&self.id).await?,
        )?)
    }
    /// User tweets.
    pub async fn get_tweets(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_tweets(&self.id, TweetType::Tweets, 40, None)
            .await?
            .raw)
    }
    /// User tweets as a typed timeline.
    pub async fn get_tweets_timeline(&self) -> Result<Timeline<Tweet>> {
        self.client()?
            .get_user_tweets(&self.id, TweetType::Tweets, 40, None)
            .await
    }
    /// Followers.
    pub async fn get_followers(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_followers(&self.id, 20, None)
            .await?
            .raw)
    }
    /// Followers as a typed timeline.
    pub async fn get_followers_timeline(&self) -> Result<Timeline<User>> {
        self.client()?.get_user_followers(&self.id, 20, None).await
    }
    /// Verified followers.
    pub async fn get_verified_followers(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_verified_followers(&self.id, 20, None)
            .await?
            .raw)
    }
    /// Verified followers as a typed timeline.
    pub async fn get_verified_followers_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_user_verified_followers(&self.id, 20, None)
            .await
    }
    /// Followers you know.
    pub async fn get_followers_you_know(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_followers_you_know(&self.id, 20, None)
            .await?
            .raw)
    }
    /// Followers you know as a typed timeline.
    pub async fn get_followers_you_know_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_user_followers_you_know(&self.id, 20, None)
            .await
    }
    /// Following.
    pub async fn get_following(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_following(&self.id, 20, None)
            .await?
            .raw)
    }
    /// Following as a typed timeline.
    pub async fn get_following_timeline(&self) -> Result<Timeline<User>> {
        self.client()?.get_user_following(&self.id, 20, None).await
    }
    /// Subscriptions.
    pub async fn get_subscriptions(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_subscriptions(&self.id, 20, None)
            .await?
            .raw)
    }
    /// Subscriptions as a typed timeline.
    pub async fn get_subscriptions_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_user_subscriptions(&self.id, 20, None)
            .await
    }
    /// Latest followers.
    pub async fn get_latest_followers(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_latest_followers(Some(self.id.clone()), None, 200, None)
            .await?
            .raw)
    }
    /// Latest followers as a typed timeline.
    pub async fn get_latest_followers_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_latest_followers(Some(self.id.clone()), None, 200, None)
            .await
    }
    /// Latest friends.
    pub async fn get_latest_friends(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_latest_friends(Some(self.id.clone()), None, 200, None)
            .await?
            .raw)
    }
    /// Latest friends as a typed timeline.
    pub async fn get_latest_friends_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_latest_friends(Some(self.id.clone()), None, 200, None)
            .await
    }
    /// Send DM.
    pub async fn send_dm(&self) -> Result<Value> {
        let text = self
            .raw
            .pointer("/dm_text")
            .and_then(Value::as_str)
            .ok_or(Error::Missing("User.dm_text"))?;
        self.send_dm_with_text(text, None, None).await
    }
    /// Send DM with explicit text.
    pub async fn send_dm_with_text(
        &self,
        text: impl Into<String>,
        media_id: Option<String>,
        reply_to: Option<String>,
    ) -> Result<Value> {
        Ok(self
            .client()?
            .send_dm(&self.id, text, media_id, reply_to)
            .await?
            .raw)
    }
    /// DM history.
    pub async fn get_dm_history(&self) -> Result<Value> {
        Ok(self.client()?.get_dm_history(&self.id, None).await?.raw)
    }
    /// Highlights.
    pub async fn get_highlights_tweets(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_user_highlights_tweets(&self.id, 20, None)
            .await?
            .raw)
    }
    /// Highlight tweets as a typed timeline.
    pub async fn get_highlights_tweets_timeline(&self) -> Result<Timeline<Tweet>> {
        self.client()?
            .get_user_highlights_tweets(&self.id, 20, None)
            .await
    }
    /// Refresh user.
    pub async fn update(&mut self) -> Result<()> {
        let updated = self.client()?.get_user_by_id(&self.id).await?;
        *self = updated;
        Ok(())
    }

    fn client(&self) -> Result<Client> {
        self.client
            .clone()
            .ok_or_else(|| Error::Unsupported("User has no attached Client".into()))
    }
}

/// Tweet/post.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tweet {
    /// Client handle for object convenience methods.
    #[serde(skip)]
    pub client: Option<Client>,
    /// Tweet id.
    pub id: String,
    /// Created timestamp as returned by X.
    pub created_at: Option<String>,
    /// Legacy text.
    pub text: Option<String>,
    /// Full text, including note tweet text when present.
    pub full_text: Option<String>,
    /// Language.
    pub lang: Option<String>,
    /// Author.
    pub user: Option<User>,
    /// Reply target id.
    pub in_reply_to: Option<String>,
    /// Whether this tweet quotes another tweet.
    pub is_quote_status: bool,
    /// Quoted tweet if embedded.
    pub quote: Option<Box<Tweet>>,
    /// Retweeted tweet if embedded.
    pub retweeted_tweet: Option<Box<Tweet>>,
    /// Reply count.
    pub reply_count: Option<i64>,
    /// Favorite/like count.
    pub favorite_count: Option<i64>,
    /// Retweet count.
    pub retweet_count: Option<i64>,
    /// Bookmark count.
    pub bookmark_count: Option<i64>,
    /// View count.
    pub view_count: Option<i64>,
    /// Hashtags without #.
    pub hashtags: Vec<String>,
    /// URL entities.
    pub urls: Vec<Value>,
    /// Media entities.
    pub media: Vec<Media>,
    /// Raw source payload.
    pub raw: Value,
}

impl Tweet {
    /// Parse a tweet from GraphQL result data.
    pub fn from_value(data: Value) -> Result<Self> {
        Self::from_value_with_client(data, None)
    }

    /// Parse a tweet and attach a client for convenience methods.
    pub fn from_value_with_client(mut data: Value, client: Option<Client>) -> Result<Self> {
        if data.get("__typename").and_then(Value::as_str) == Some("TweetTombstone") {
            return Err(Error::Unsupported("tweet tombstone".into()));
        }
        if let Some(tweet) = data.get("tweet").cloned() {
            data = tweet;
        }

        let id = str_field(&data, &["rest_id"])
            .or_else(|| str_field(&data, &["id_str"]))
            .or_else(|| str_field(&data, &["id"]))
            .ok_or(Error::Missing("tweet.rest_id"))?
            .to_string();

        let user = data
            .pointer("/core/user_results/result")
            .cloned()
            .and_then(|value| User::from_value_with_client(value, client.clone()).ok());

        let quote = data
            .pointer("/quoted_status_result/result")
            .cloned()
            .and_then(|value| Tweet::from_value_with_client(value, client.clone()).ok())
            .map(Box::new);

        let retweeted_tweet = data
            .pointer("/legacy/retweeted_status_result/result")
            .cloned()
            .and_then(|value| Tweet::from_value_with_client(value, client.clone()).ok())
            .map(Box::new);

        let note_text = data
            .pointer("/note_tweet/note_tweet_results/result/text")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let text = str_field(&data, &["legacy", "full_text"]).map(ToOwned::to_owned);
        let full_text = note_text.or_else(|| text.clone());

        let hashtags = hashtag_values(&data);
        let urls = url_values(&data);
        let media = media_from_tweet(&data);

        Ok(Self {
            id,
            client,
            created_at: str_field(&data, &["legacy", "created_at"]).map(ToOwned::to_owned),
            text,
            full_text,
            lang: str_field(&data, &["legacy", "lang"]).map(ToOwned::to_owned),
            user,
            in_reply_to: str_field(&data, &["legacy", "in_reply_to_status_id_str"])
                .map(ToOwned::to_owned),
            is_quote_status: bool_field(&data, &["legacy", "is_quote_status"], false),
            quote,
            retweeted_tweet,
            reply_count: i64_field(&data, &["legacy", "reply_count"]),
            favorite_count: i64_field(&data, &["legacy", "favorite_count"]),
            retweet_count: i64_field(&data, &["legacy", "retweet_count"]),
            bookmark_count: i64_field(&data, &["legacy", "bookmark_count"]),
            view_count: data
                .pointer("/views/count")
                .and_then(Value::as_str)
                .and_then(|s| s.parse().ok())
                .or_else(|| i64_field(&data, &["views", "count"])),
            hashtags,
            urls,
            media,
            raw: data,
        })
    }

    /// Parsed creation datetime.
    pub fn created_at_datetime(&self) -> Option<Result<DateTime<FixedOffset>>> {
        self.created_at.as_deref().map(parse_twitter_datetime)
    }

    /// Python parity id accessor.
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Python parity created_at accessor.
    pub fn created_at(&self) -> Option<&str> {
        self.created_at.as_deref()
    }
    /// Python parity text accessor.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
    /// Python parity full_text accessor.
    pub fn full_text(&self) -> Option<&str> {
        self.full_text.as_deref()
    }
    /// Python parity lang accessor.
    pub fn lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }
    /// Python parity in_reply_to accessor.
    pub fn in_reply_to(&self) -> Option<&str> {
        self.in_reply_to.as_deref()
    }
    /// Python parity is_quote_status accessor.
    pub fn is_quote_status(&self) -> bool {
        self.is_quote_status
    }
    /// Python parity reply_count accessor.
    pub fn reply_count(&self) -> Option<i64> {
        self.reply_count
    }
    /// Python parity favorite_count accessor.
    pub fn favorite_count(&self) -> Option<i64> {
        self.favorite_count
    }
    /// Python parity retweet_count accessor.
    pub fn retweet_count(&self) -> Option<i64> {
        self.retweet_count
    }
    /// Python parity bookmark_count accessor.
    pub fn bookmark_count(&self) -> Option<i64> {
        self.bookmark_count
    }
    /// Python parity view_count accessor.
    pub fn view_count(&self) -> Option<i64> {
        self.view_count
    }
    /// Python parity hashtags accessor.
    pub fn hashtags(&self) -> &[String] {
        &self.hashtags
    }
    /// Python parity urls accessor.
    pub fn urls(&self) -> &[Value] {
        &self.urls
    }
    /// Python parity media accessor.
    pub fn media(&self) -> &[Media] {
        &self.media
    }
    /// Python parity quote accessor.
    pub fn quote(&self) -> Option<&Tweet> {
        self.quote.as_deref()
    }
    /// Python parity retweeted_tweet accessor.
    pub fn retweeted_tweet(&self) -> Option<&Tweet> {
        self.retweeted_tweet.as_deref()
    }
    /// Raw note tweet results.
    pub fn _note_tweet_results(&self) -> Option<&Value> {
        self.raw.pointer("/note_tweet/note_tweet_results")
    }
    /// Raw place data.
    pub fn _place_data(&self) -> Option<&Value> {
        self.raw.pointer("/legacy/place")
    }
    /// Raw card binding values.
    pub fn _binding_values(&self) -> Option<&Value> {
        self.raw.pointer("/card/legacy/binding_values")
    }
    /// Possibly sensitive.
    pub fn possibly_sensitive(&self) -> Option<bool> {
        self.raw
            .pointer("/legacy/possibly_sensitive")
            .and_then(Value::as_bool)
    }
    /// Possibly sensitive editable.
    pub fn possibly_sensitive_editable(&self) -> Option<bool> {
        self.raw
            .pointer("/legacy/possibly_sensitive_editable")
            .and_then(Value::as_bool)
    }
    /// Quote count.
    pub fn quote_count(&self) -> Option<i64> {
        self.raw
            .pointer("/legacy/quote_count")
            .and_then(Value::as_i64)
    }
    /// Favorited.
    pub fn favorited(&self) -> Option<bool> {
        self.raw
            .pointer("/legacy/favorited")
            .and_then(Value::as_bool)
    }
    /// Bookmarked.
    pub fn bookmarked(&self) -> Option<bool> {
        self.raw
            .pointer("/legacy/bookmarked")
            .and_then(Value::as_bool)
    }
    /// Edit tweet ids.
    pub fn edit_tweet_ids(&self) -> Vec<Value> {
        self.raw
            .pointer("/edit_control/edit_tweet_ids")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }
    /// Editable until.
    pub fn editable_until_msecs(&self) -> Option<i64> {
        self.raw
            .pointer("/edit_control/editable_until_msecs")
            .and_then(Value::as_i64)
    }
    /// Is translatable.
    pub fn is_translatable(&self) -> Option<bool> {
        self.raw.get("is_translatable").and_then(Value::as_bool)
    }
    /// Is edit eligible.
    pub fn is_edit_eligible(&self) -> Option<bool> {
        self.raw
            .pointer("/edit_control/is_edit_eligible")
            .and_then(Value::as_bool)
    }
    /// Edits remaining.
    pub fn edits_remaining(&self) -> Option<i64> {
        self.raw
            .pointer("/edit_control/edits_remaining")
            .and_then(Value::as_i64)
    }
    /// View count state.
    pub fn view_count_state(&self) -> Option<&str> {
        self.raw.pointer("/views/state").and_then(Value::as_str)
    }
    /// Has community notes.
    pub fn has_community_notes(&self) -> Option<bool> {
        self.raw.get("has_birdwatch_notes").and_then(Value::as_bool)
    }
    /// Community note.
    pub fn community_note(&self) -> Option<&Value> {
        self.raw.get("birdwatch_pivot")
    }
    /// Has card.
    pub fn has_card(&self) -> bool {
        self.raw.get("card").is_some()
    }
    /// Thumbnail title.
    pub fn thumbnail_title(&self) -> Option<&str> {
        self.raw
            .pointer("/card/legacy/binding_values/title/string_value")
            .and_then(Value::as_str)
    }
    /// Thumbnail url.
    pub fn thumbnail_url(&self) -> Option<&str> {
        self.raw
            .pointer("/card/legacy/binding_values/thumbnail_image_original/image_value/url")
            .and_then(Value::as_str)
    }
    /// Poll.
    pub fn poll(&self) -> Option<Poll> {
        self.raw
            .get("card")
            .cloned()
            .map(|value| Poll::from_value_with_client(value, self.client.clone()))
    }
    /// Place.
    pub fn place(&self) -> Option<Place> {
        self._place_data()
            .cloned()
            .map(|value| Place::from_value_with_client(value, self.client.clone()))
    }
    /// Delete tweet.
    pub async fn delete(&self) -> Result<Value> {
        self.client()?.delete_tweet(&self.id).await
    }
    /// Favorite tweet.
    pub async fn favorite(&self) -> Result<Value> {
        self.client()?.favorite_tweet(&self.id).await
    }
    /// Unfavorite tweet.
    pub async fn unfavorite(&self) -> Result<Value> {
        self.client()?.unfavorite_tweet(&self.id).await
    }
    /// Retweet.
    pub async fn retweet(&self) -> Result<Value> {
        self.client()?.retweet(&self.id).await
    }
    /// Delete retweet.
    pub async fn delete_retweet(&self) -> Result<Value> {
        self.client()?.delete_retweet(&self.id).await
    }
    /// Bookmark.
    pub async fn bookmark(&self) -> Result<Value> {
        self.client()?.bookmark_tweet(&self.id, None).await
    }
    /// Delete bookmark.
    pub async fn delete_bookmark(&self) -> Result<Value> {
        self.client()?.delete_bookmark(&self.id).await
    }
    /// Reply.
    pub async fn reply(&self) -> Result<Value> {
        let text = self
            .raw
            .pointer("/reply_text")
            .and_then(Value::as_str)
            .ok_or(Error::Missing("Tweet.reply_text"))?;
        self.reply_with_text(text, &[]).await
    }

    /// Reply with explicit text and media ids.
    pub async fn reply_with_text(
        &self,
        text: impl Into<String>,
        media_ids: &[String],
    ) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .create_tweet_reply(text, &self.id, media_ids)
                .await?,
        )?)
    }
    /// Retweeters.
    pub async fn get_retweeters(&self) -> Result<Value> {
        Ok(self.client()?.get_retweeters(&self.id, 40, None).await?.raw)
    }
    /// Retweeters as a typed timeline.
    pub async fn get_retweeters_timeline(&self) -> Result<Timeline<User>> {
        self.client()?.get_retweeters(&self.id, 40, None).await
    }
    /// Favoriters.
    pub async fn get_favoriters(&self) -> Result<Value> {
        Ok(self.client()?.get_favoriters(&self.id, 40, None).await?.raw)
    }
    /// Favoriters as a typed timeline.
    pub async fn get_favoriters_timeline(&self) -> Result<Timeline<User>> {
        self.client()?.get_favoriters(&self.id, 40, None).await
    }
    /// Similar tweets.
    pub async fn get_similar_tweets(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?.get_similar_tweets(&self.id).await?,
        )?)
    }
    /// Similar tweets as typed tweet models.
    pub async fn get_similar_tweets_typed(&self) -> Result<Vec<Tweet>> {
        self.client()?.get_similar_tweets(&self.id).await
    }
    /// Refresh tweet.
    pub async fn update(&mut self) -> Result<()> {
        let updated = self.client()?.get_tweet_by_id(&self.id).await?;
        *self = updated;
        Ok(())
    }

    fn client(&self) -> Result<Client> {
        self.client
            .clone()
            .ok_or_else(|| Error::Unsupported("Tweet has no attached Client".into()))
    }
}

fn hashtag_values(data: &Value) -> Vec<String> {
    let root = data
        .pointer("/note_tweet/note_tweet_results/result/entity_set/hashtags")
        .or_else(|| data.pointer("/legacy/entities/hashtags"));
    root.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| {
            item.get("text")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .collect()
}

fn url_values(data: &Value) -> Vec<Value> {
    let root = data
        .pointer("/note_tweet/note_tweet_results/result/entity_set/urls")
        .or_else(|| data.pointer("/legacy/entities/urls"));
    root.and_then(Value::as_array).cloned().unwrap_or_default()
}

macro_rules! raw_model {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Serialize, Deserialize)]
        pub struct $name {
            /// Client handle for object convenience methods.
            #[serde(skip)]
            pub client: Option<Client>,
            /// Stable id when present.
            pub id: Option<String>,
            /// Raw source payload.
            pub raw: Value,
        }

        impl $name {
            /// Build from raw JSON.
            pub fn from_value(raw: Value) -> Self {
                Self::from_value_with_client(raw, None)
            }

            /// Build from raw JSON and attach a client.
            pub fn from_value_with_client(raw: Value, client: Option<Client>) -> Self {
                let id = raw
                    .get("rest_id")
                    .or_else(|| raw.get("id"))
                    .or_else(|| raw.get("id_str"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned);
                Self { client, id, raw }
            }

            #[allow(dead_code)]
            fn client(&self) -> Result<Client> {
                self.client
                    .clone()
                    .ok_or_else(|| Error::Unsupported(format!("{} has no attached Client", stringify!($name))))
            }

            #[allow(dead_code)]
            fn id_str(&self) -> Result<&str> {
                self.id
                    .as_deref()
                    .ok_or_else(|| Error::Missing(concat!(stringify!($name), ".id")))
            }

            /// Python parity id accessor.
            pub fn id(&self) -> Option<&str> {
                self.id.as_deref()
            }

            /// Common raw name accessor.
            pub fn name(&self) -> Option<&str> {
                self.raw_str(&["/name", "/legacy/name", "/full_name"])
            }

            /// Common raw screen name accessor.
            pub fn screen_name(&self) -> Option<&str> {
                self.raw_str(&["/screen_name", "/legacy/screen_name"])
            }

            /// Common raw text accessor.
            pub fn text(&self) -> Option<&str> {
                self.raw_str(&["/text", "/message_data/text", "/legacy/full_text"])
            }

            /// Common raw created_at accessor.
            pub fn created_at(&self) -> Option<&str> {
                self.raw_str(&["/created_at", "/legacy/created_at"])
            }

            #[allow(dead_code)]
            fn raw_str(&self, pointers: &[&str]) -> Option<&str> {
                pointers
                    .iter()
                    .find_map(|pointer| self.raw.pointer(pointer).and_then(Value::as_str))
            }

            #[allow(dead_code)]
            fn raw_i64(&self, pointers: &[&str]) -> Option<i64> {
                pointers
                    .iter()
                    .find_map(|pointer| self.raw.pointer(pointer).and_then(Value::as_i64))
            }
        }
    };
}

raw_model!(
    /// Bookmark folder.
    BookmarkFolder
);
raw_model!(
    /// Community.
    Community
);
raw_model!(
    /// Community member.
    CommunityMember
);
raw_model!(
    /// Community note.
    CommunityNote
);
raw_model!(
    /// Direct message group.
    Group
);
raw_model!(
    /// Group direct message.
    GroupMessage
);
raw_model!(
    /// Twitter/X list.
    List
);
raw_model!(
    /// Direct message.
    Message
);
raw_model!(
    /// Notification.
    Notification
);
raw_model!(
    /// Place/geography result.
    Place
);
raw_model!(
    /// Poll card.
    Poll
);
raw_model!(
    /// Scheduled tweet.
    ScheduledTweet
);
raw_model!(
    /// Trend.
    Trend
);
raw_model!(
    /// Trend location.
    Location
);
raw_model!(
    /// Place trend.
    PlaceTrend
);
raw_model!(
    /// Place trends.
    PlaceTrends
);

impl BookmarkFolder {
    /// Get tweets in folder.
    pub async fn get_tweets(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_bookmarks(40, None, Some(self.id_str()?.to_owned()))
            .await?
            .raw)
    }
    /// Get tweets in folder as a typed timeline.
    pub async fn get_tweets_timeline(&self) -> Result<Timeline<Tweet>> {
        self.client()?
            .get_bookmarks(40, None, Some(self.id_str()?.to_owned()))
            .await
    }
    /// Edit folder.
    pub async fn edit(&self) -> Result<Value> {
        let name = self
            .raw_str(&["/name", "/bookmark_collection_name"])
            .ok_or(Error::Missing("BookmarkFolder.name"))?;
        self.edit_with_name(name).await
    }

    /// Edit folder name.
    pub async fn edit_with_name(&self, name: impl Into<String>) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .edit_bookmark_folder(self.id_str()?, name)
                .await?,
        )?)
    }
    /// Delete folder.
    pub async fn delete(&self) -> Result<Value> {
        self.client()?.delete_bookmark_folder(self.id_str()?).await
    }
    /// Add tweet to folder.
    pub async fn add(&self) -> Result<Value> {
        let tweet_id = self
            .raw_str(&["/tweet_id", "/tweet/rest_id", "/tweet/id_str"])
            .ok_or(Error::Missing("BookmarkFolder.tweet_id"))?;
        self.add_tweet(tweet_id).await
    }

    /// Add explicit tweet to folder.
    pub async fn add_tweet(&self, tweet_id: impl Into<String>) -> Result<Value> {
        self.client()?
            .bookmark_tweet(tweet_id.into(), Some(self.id_str()?.to_owned()))
            .await
    }
}

impl Message {
    /// Reply to message.
    pub async fn reply(&self) -> Result<Value> {
        let text = self
            .raw_str(&["/reply_text"])
            .ok_or(Error::Missing("Message.reply_text"))?;
        self.reply_with_text(text, None).await
    }

    /// Reply to message with explicit text.
    pub async fn reply_with_text(
        &self,
        text: impl Into<String>,
        media_id: Option<String>,
    ) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .send_dm(
                    self.conversation_id()?,
                    text,
                    media_id,
                    Some(self.id_str()?.to_owned()),
                )
                .await?,
        )?)
    }
    /// Add reaction.
    pub async fn add_reaction(&self) -> Result<Value> {
        let emoji = self
            .raw_str(&["/reaction", "/emoji"])
            .ok_or(Error::Missing("Message.reaction"))?;
        self.add_reaction_with(emoji).await
    }

    /// Add explicit reaction.
    pub async fn add_reaction_with(&self, emoji: impl Into<String>) -> Result<Value> {
        self.client()?
            .add_reaction_to_message(self.id_str()?, self.conversation_id()?, emoji)
            .await
    }
    /// Remove reaction.
    pub async fn remove_reaction(&self) -> Result<Value> {
        let emoji = self
            .raw_str(&["/reaction", "/emoji"])
            .ok_or(Error::Missing("Message.reaction"))?;
        self.remove_reaction_with(emoji).await
    }

    /// Remove explicit reaction.
    pub async fn remove_reaction_with(&self, emoji: impl Into<String>) -> Result<Value> {
        self.client()?
            .remove_reaction_from_message(self.id_str()?, self.conversation_id()?, emoji)
            .await
    }
    /// Delete message.
    pub async fn delete(&self) -> Result<Value> {
        self.client()?.delete_dm(self.id_str()?).await
    }

    fn conversation_id(&self) -> Result<&str> {
        self.raw_str(&[
            "/conversation_id",
            "/conversation_id_str",
            "/dm_conversation_id",
            "/message_data/conversation_id",
        ])
        .ok_or(Error::Missing("Message.conversation_id"))
    }
}

impl Group {
    /// History.
    pub async fn get_history(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_group_dm_history(self.id_str()?, None)
            .await?
            .raw)
    }
    /// Add members.
    pub async fn add_members(&self) -> Result<Value> {
        let user_ids = self.raw_string_array("/user_ids")?;
        self.add_members_by_ids(user_ids).await
    }

    /// Add explicit members.
    pub async fn add_members_by_ids(&self, user_ids: Vec<String>) -> Result<Value> {
        self.client()?
            .add_members_to_group(self.id_str()?, user_ids)
            .await
    }
    /// Change name.
    pub async fn change_name(&self) -> Result<Value> {
        let name = self
            .raw_str(&["/name", "/conversation_name"])
            .ok_or(Error::Missing("Group.name"))?;
        self.change_name_to(name).await
    }

    /// Change group name explicitly.
    pub async fn change_name_to(&self, name: impl Into<String>) -> Result<Value> {
        self.client()?.change_group_name(self.id_str()?, name).await
    }
    /// Send message.
    pub async fn send_message(&self) -> Result<Value> {
        let text = self
            .raw_str(&["/text", "/message_text"])
            .ok_or(Error::Missing("Group.text"))?;
        self.send_message_with_text(text, None, None).await
    }

    /// Send explicit group message.
    pub async fn send_message_with_text(
        &self,
        text: impl Into<String>,
        media_id: Option<String>,
        reply_to: Option<String>,
    ) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .send_dm_to_group(self.id_str()?, text, media_id, reply_to)
                .await?,
        )?)
    }
    /// Refresh group.
    pub async fn update(&self) -> Result<Value> {
        Ok(self.client()?.get_group(self.id_str()?).await?.raw)
    }

    fn raw_string_array(&self, pointer: &str) -> Result<Vec<String>> {
        self.raw
            .pointer(pointer)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect::<Vec<_>>()
            })
            .filter(|items| !items.is_empty())
            .ok_or(Error::Missing("Group.user_ids"))
    }
}

impl GroupMessage {
    /// Group.
    pub async fn group(&self) -> Result<Value> {
        Ok(self.client()?.get_group(self.conversation_id()?).await?.raw)
    }
    /// Reply.
    pub async fn reply(&self) -> Result<Value> {
        let text = self
            .raw_str(&["/reply_text"])
            .ok_or(Error::Missing("GroupMessage.reply_text"))?;
        self.reply_with_text(text, None).await
    }

    /// Reply with explicit text.
    pub async fn reply_with_text(
        &self,
        text: impl Into<String>,
        media_id: Option<String>,
    ) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .send_dm_to_group(
                    self.conversation_id()?,
                    text,
                    media_id,
                    Some(self.id_str()?.to_owned()),
                )
                .await?,
        )?)
    }
    /// Add reaction.
    pub async fn add_reaction(&self) -> Result<Value> {
        let emoji = self
            .raw_str(&["/reaction", "/emoji"])
            .ok_or(Error::Missing("GroupMessage.reaction"))?;
        self.add_reaction_with(emoji).await
    }

    /// Add explicit reaction.
    pub async fn add_reaction_with(&self, emoji: impl Into<String>) -> Result<Value> {
        self.client()?
            .add_reaction_to_message(self.id_str()?, self.conversation_id()?, emoji)
            .await
    }
    /// Remove reaction.
    pub async fn remove_reaction(&self) -> Result<Value> {
        let emoji = self
            .raw_str(&["/reaction", "/emoji"])
            .ok_or(Error::Missing("GroupMessage.reaction"))?;
        self.remove_reaction_with(emoji).await
    }

    /// Remove explicit reaction.
    pub async fn remove_reaction_with(&self, emoji: impl Into<String>) -> Result<Value> {
        self.client()?
            .remove_reaction_from_message(self.id_str()?, self.conversation_id()?, emoji)
            .await
    }

    fn conversation_id(&self) -> Result<&str> {
        self.raw_str(&[
            "/conversation_id",
            "/conversation_id_str",
            "/dm_conversation_id",
            "/message_data/conversation_id",
        ])
        .ok_or(Error::Missing("GroupMessage.conversation_id"))
    }
}

impl Community {
    /// Tweets.
    pub async fn get_tweets(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_community_tweets(self.id_str()?, "Top", 40, None)
            .await?
            .raw)
    }
    /// Tweets as a typed timeline.
    pub async fn get_tweets_timeline(&self) -> Result<Timeline<Tweet>> {
        self.client()?
            .get_community_tweets(self.id_str()?, "Top", 40, None)
            .await
    }
    /// Join.
    pub async fn join(&self) -> Result<Value> {
        Ok(self.client()?.join_community(self.id_str()?).await?.raw)
    }
    /// Leave.
    pub async fn leave(&self) -> Result<Value> {
        Ok(self.client()?.leave_community(self.id_str()?).await?.raw)
    }
    /// Request to join.
    pub async fn request_to_join(&self) -> Result<Value> {
        Ok(self
            .client()?
            .request_to_join_community(self.id_str()?, None)
            .await?
            .raw)
    }
    /// Members.
    pub async fn get_members(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_community_members(self.id_str()?, 20, None)
            .await?
            .raw)
    }
    /// Members as a typed timeline.
    pub async fn get_members_timeline(&self) -> Result<Timeline<CommunityMember>> {
        self.client()?
            .get_community_members(self.id_str()?, 20, None)
            .await
    }
    /// Moderators.
    pub async fn get_moderators(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_community_moderators(self.id_str()?, 20, None)
            .await?
            .raw)
    }
    /// Moderators as a typed timeline.
    pub async fn get_moderators_timeline(&self) -> Result<Timeline<CommunityMember>> {
        self.client()?
            .get_community_moderators(self.id_str()?, 20, None)
            .await
    }
    /// Search tweet.
    pub async fn search_tweet(&self) -> Result<Value> {
        let query = self
            .raw_str(&["/query", "/search_query"])
            .ok_or(Error::Missing("Community.query"))?;
        self.search_tweet_with_query(query).await
    }

    /// Search community tweets with explicit query.
    pub async fn search_tweet_with_query(&self, query: impl Into<String>) -> Result<Value> {
        Ok(self
            .client()?
            .search_community_tweet(self.id_str()?, query, 20, None)
            .await?
            .raw)
    }
    /// Search community tweets with an explicit query as a typed timeline.
    pub async fn search_tweet_timeline_with_query(
        &self,
        query: impl Into<String>,
    ) -> Result<Timeline<Tweet>> {
        self.client()?
            .search_community_tweet(self.id_str()?, query, 20, None)
            .await
    }
    /// Refresh.
    pub async fn update(&self) -> Result<Value> {
        Ok(self.client()?.get_community(self.id_str()?).await?.raw)
    }
}

impl List {
    /// Created-at datetime.
    pub fn created_at_datetime(&self) -> Option<Result<DateTime<FixedOffset>>> {
        self.raw
            .get("created_at")
            .and_then(Value::as_str)
            .map(parse_twitter_datetime)
    }
    /// Edit banner.
    pub async fn edit_banner(&self) -> Result<Value> {
        let media_id = self
            .raw_str(&["/media_id", "/banner_media_id"])
            .ok_or(Error::Missing("List.media_id"))?;
        self.edit_banner_with_media_id(media_id).await
    }

    /// Edit banner with explicit media id.
    pub async fn edit_banner_with_media_id(&self, media_id: impl Into<String>) -> Result<Value> {
        self.client()?
            .edit_list_banner(self.id_str()?, media_id)
            .await
    }
    /// Delete banner.
    pub async fn delete_banner(&self) -> Result<Value> {
        self.client()?.delete_list_banner(self.id_str()?).await
    }
    /// Edit list.
    pub async fn edit(&self) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .edit_list(
                    self.id_str()?,
                    self.raw_str(&["/name", "/legacy/name"])
                        .map(ToOwned::to_owned),
                    self.raw_str(&["/description", "/legacy/description"])
                        .map(ToOwned::to_owned),
                    None,
                )
                .await?,
        )?)
    }
    /// Add member.
    pub async fn add_member(&self) -> Result<Value> {
        let user_id = self
            .raw_str(&["/user_id", "/member_id"])
            .ok_or(Error::Missing("List.user_id"))?;
        self.add_member_by_id(user_id).await
    }

    /// Add explicit list member.
    pub async fn add_member_by_id(&self, user_id: impl Into<String>) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .add_list_member(self.id_str()?, user_id)
                .await?,
        )?)
    }
    /// Remove member.
    pub async fn remove_member(&self) -> Result<Value> {
        let user_id = self
            .raw_str(&["/user_id", "/member_id"])
            .ok_or(Error::Missing("List.user_id"))?;
        self.remove_member_by_id(user_id).await
    }

    /// Remove explicit list member.
    pub async fn remove_member_by_id(&self, user_id: impl Into<String>) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .remove_list_member(self.id_str()?, user_id)
                .await?,
        )?)
    }
    /// Tweets.
    pub async fn get_tweets(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_list_tweets(self.id_str()?, 40, None)
            .await?
            .raw)
    }
    /// Tweets as a typed timeline.
    pub async fn get_tweets_timeline(&self) -> Result<Timeline<Tweet>> {
        self.client()?
            .get_list_tweets(self.id_str()?, 40, None)
            .await
    }
    /// Members.
    pub async fn get_members(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_list_members(self.id_str()?, 20, None)
            .await?
            .raw)
    }
    /// Members as a typed timeline.
    pub async fn get_members_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_list_members(self.id_str()?, 20, None)
            .await
    }
    /// Subscribers.
    pub async fn get_subscribers(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_list_subscribers(self.id_str()?, 20, None)
            .await?
            .raw)
    }
    /// Subscribers as a typed timeline.
    pub async fn get_subscribers_timeline(&self) -> Result<Timeline<User>> {
        self.client()?
            .get_list_subscribers(self.id_str()?, 20, None)
            .await
    }
    /// Refresh.
    pub async fn update(&self) -> Result<Value> {
        Ok(self.client()?.get_list(self.id_str()?).await?.raw)
    }
}

impl ScheduledTweet {
    /// Delete scheduled tweet.
    pub async fn delete(&self) -> Result<Value> {
        self.client()?.delete_scheduled_tweet(self.id_str()?).await
    }
}

impl Poll {
    /// Vote.
    pub async fn vote(&self) -> Result<Value> {
        let selected_choice = self.raw_str(&["/selected_choice"]).unwrap_or("1");
        let card_uri = self
            .raw_str(&["/card_uri", "/binding_values/card_url/string_value"])
            .ok_or(Error::Missing("Poll.card_uri"))?;
        let tweet_id = self
            .raw_str(&["/tweet_id", "/original_tweet_id"])
            .ok_or(Error::Missing("Poll.tweet_id"))?;
        let card_name = self
            .raw_str(&["/name", "/card_name"])
            .ok_or(Error::Missing("Poll.card_name"))?;
        self.vote_with(selected_choice, card_uri, tweet_id, card_name)
            .await
    }

    /// Vote with explicit poll values.
    pub async fn vote_with(
        &self,
        selected_choice: impl Into<String>,
        card_uri: impl Into<String>,
        tweet_id: impl Into<String>,
        card_name: impl Into<String>,
    ) -> Result<Value> {
        Ok(serde_json::to_value(
            self.client()?
                .vote(selected_choice, card_uri, tweet_id, card_name)
                .await?,
        )?)
    }
}

impl CommunityNote {
    /// Refresh.
    pub async fn update(&self) -> Result<Value> {
        Ok(self.client()?.get_community_note(self.id_str()?).await?.raw)
    }
}

impl Place {
    /// Refresh.
    pub async fn update(&self) -> Result<Value> {
        Ok(self.client()?.get_place(self.id_str()?).await?.raw)
    }
}

impl Location {
    /// Get trends for this location.
    pub async fn get_trends(&self) -> Result<Value> {
        Ok(self
            .client()?
            .get_place_trends(
                self.raw_i64(&["/woeid", "/id"])
                    .ok_or(Error::Missing("Location.woeid"))?,
            )
            .await?
            .raw)
    }
}
