//! V1.1 method-for-method wrapper mirroring Python twikit's V11Client.

use serde_json::{json, Value};

use crate::client::{Client, RequestBody};
use crate::endpoints;
use crate::error::Result;

/// Low-level V1.1 client.
#[derive(Debug, Clone)]
pub struct V11Client {
    client: Client,
}

impl V11Client {
    /// Create a wrapper.
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    /// Guest activate.
    pub async fn guest_activate(&self) -> Result<Value> {
        self.client
            .post_form(endpoints::v11::guest_activate(), vec![])
            .await
    }

    /// Account logout.
    pub async fn account_logout(&self) -> Result<Value> {
        self.client
            .post_json(endpoints::v11::account_logout(), json!({}))
            .await
    }

    /// Onboarding task.
    pub async fn onboarding_task(
        &self,
        guest_token: &str,
        token: Option<String>,
        subtask_inputs: Option<Value>,
        params: Option<Vec<(String, String)>>,
        mut data: Value,
    ) -> Result<Value> {
        if let Some(token) = token {
            data["flow_token"] = token.into();
        }
        if let Some(inputs) = subtask_inputs {
            data["subtask_inputs"] = inputs;
        }
        let mut headers = self.client.base_headers();
        headers.insert(
            "x-guest-token",
            guest_token.parse().expect("valid guest token"),
        );
        self.client
            .request_raw(
                reqwest::Method::POST,
                endpoints::v11::onboarding_task(),
                Some(headers),
                params,
                Some(RequestBody::Json(data)),
                true,
            )
            .await
    }

    /// SSO init.
    pub async fn sso_init(&self, provider: &str, guest_token: &str) -> Result<Value> {
        let mut headers = self.client.base_headers();
        headers.insert(
            "x-guest-token",
            guest_token.parse().expect("valid guest token"),
        );
        self.client
            .request_raw(
                reqwest::Method::POST,
                endpoints::v11::onboarding_sso_init(),
                Some(headers),
                None,
                Some(RequestBody::Json(json!({"provider": provider}))),
                true,
            )
            .await
    }

    /// Settings.
    pub async fn settings(&self) -> Result<Value> {
        self.client.get(endpoints::v11::settings()).await
    }

    /// Generic media upload endpoint.
    pub async fn upload_media(
        &self,
        method: reqwest::Method,
        is_long_video: bool,
        params: Vec<(String, String)>,
        body: Option<RequestBody>,
    ) -> Result<Value> {
        let endpoint = if is_long_video {
            endpoints::v11::upload_media_2()
        } else {
            endpoints::v11::upload_media()
        };
        self.client
            .request_raw(method, endpoint, None, Some(params), body, true)
            .await
    }

    /// Media INIT.
    pub async fn upload_media_init(
        &self,
        media_type: &str,
        total_bytes: usize,
        media_category: Option<String>,
        is_long_video: bool,
    ) -> Result<Value> {
        let mut params = vec![
            ("command".into(), "INIT".into()),
            ("total_bytes".into(), total_bytes.to_string()),
            ("media_type".into(), media_type.into()),
        ];
        if let Some(media_category) = media_category {
            params.push(("media_category".into(), media_category));
        }
        self.upload_media(reqwest::Method::POST, is_long_video, params, None)
            .await
    }

    /// Media APPEND.
    pub async fn upload_media_append(
        &self,
        is_long_video: bool,
        media_id: &str,
        segment_index: usize,
        bytes: Vec<u8>,
    ) -> Result<Value> {
        let form = reqwest::multipart::Form::new().part(
            "media",
            reqwest::multipart::Part::bytes(bytes).file_name("blob"),
        );
        self.upload_media(
            reqwest::Method::POST,
            is_long_video,
            vec![
                ("command".into(), "APPEND".into()),
                ("media_id".into(), media_id.into()),
                ("segment_index".into(), segment_index.to_string()),
            ],
            Some(RequestBody::Multipart(form)),
        )
        .await
    }

    /// Media FINALIZE.
    pub async fn upload_media_finelize(
        &self,
        is_long_video: bool,
        media_id: &str,
    ) -> Result<Value> {
        self.upload_media(
            reqwest::Method::POST,
            is_long_video,
            vec![
                ("command".into(), "FINALIZE".into()),
                ("media_id".into(), media_id.into()),
            ],
            None,
        )
        .await
    }

    /// Media STATUS.
    pub async fn upload_media_status(&self, is_long_video: bool, media_id: &str) -> Result<Value> {
        self.upload_media(
            reqwest::Method::GET,
            is_long_video,
            vec![
                ("command".into(), "STATUS".into()),
                ("media_id".into(), media_id.into()),
            ],
            None,
        )
        .await
    }

    /// Create media metadata.
    pub async fn create_media_metadata(
        &self,
        media_id: &str,
        alt_text: Option<String>,
        sensitive_warning: Option<Vec<String>>,
    ) -> Result<Value> {
        self.client
            .create_media_metadata(media_id.to_string(), alt_text, sensitive_warning)
            .await
    }

    /// Create poll card.
    pub async fn create_card(&self, choices: &[String], duration_minutes: i64) -> Result<Value> {
        let card_uri = self.client.create_poll(choices, duration_minutes).await?;
        Ok(json!({ "card_uri": card_uri }))
    }

    /// Vote.
    pub async fn vote(
        &self,
        selected_choice: &str,
        card_uri: &str,
        tweet_id: &str,
        card_name: &str,
    ) -> Result<Value> {
        Ok(self
            .client
            .vote(selected_choice, card_uri, tweet_id, card_name)
            .await?
            .raw)
    }

    /// Reverse geocode raw.
    pub async fn reverse_geocode(
        &self,
        lat: f64,
        long: f64,
        accuracy: Option<String>,
        granularity: Option<String>,
        max_results: Option<i64>,
    ) -> Result<Value> {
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
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoints::v11::reverse_geocode(),
                None,
                Some(params),
                None,
                true,
            )
            .await
    }

    /// Search geo raw.
    pub async fn search_geo(
        &self,
        query: Option<String>,
        lat: Option<f64>,
        long: Option<f64>,
    ) -> Result<Value> {
        let mut params = Vec::new();
        if let Some(v) = query {
            params.push(("query".into(), v));
        }
        if let Some(v) = lat {
            params.push(("lat".into(), v.to_string()));
        }
        if let Some(v) = long {
            params.push(("long".into(), v.to_string()));
        }
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoints::v11::search_geo(),
                None,
                Some(params),
                None,
                true,
            )
            .await
    }

    /// Get place raw.
    pub async fn get_place(&self, id: &str) -> Result<Value> {
        self.client.get(endpoints::v11::get_place(id)).await
    }

    async fn post_user_id(&self, endpoint: String, user_id: &str) -> Result<Value> {
        self.client
            .request_raw(
                reqwest::Method::POST,
                endpoint,
                None,
                None,
                Some(RequestBody::Form(vec![("user_id".into(), user_id.into())])),
                true,
            )
            .await
    }

    /// Create friendship.
    pub async fn create_friendships(&self, user_id: &str) -> Result<Value> {
        self.post_user_id(endpoints::v11::create_friendships(), user_id)
            .await
    }
    /// Destroy friendship.
    pub async fn destroy_friendships(&self, user_id: &str) -> Result<Value> {
        self.post_user_id(endpoints::v11::destroy_friendships(), user_id)
            .await
    }
    /// Create block.
    pub async fn create_blocks(&self, user_id: &str) -> Result<Value> {
        self.post_user_id(endpoints::v11::create_blocks(), user_id)
            .await
    }
    /// Destroy block.
    pub async fn destroy_blocks(&self, user_id: &str) -> Result<Value> {
        self.post_user_id(endpoints::v11::destroy_blocks(), user_id)
            .await
    }
    /// Create mute.
    pub async fn create_mutes(&self, user_id: &str) -> Result<Value> {
        self.post_user_id(endpoints::v11::create_mutes(), user_id)
            .await
    }
    /// Destroy mute.
    pub async fn destroy_mutes(&self, user_id: &str) -> Result<Value> {
        self.post_user_id(endpoints::v11::destroy_mutes(), user_id)
            .await
    }

    /// Guide.
    pub async fn guide(&self, category: &str, count: i64) -> Result<Value> {
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoints::v11::guide(),
                None,
                Some(vec![
                    ("count".into(), count.to_string()),
                    ("include_page_configuration".into(), "true".into()),
                    ("initial_tab_id".into(), category.into()),
                ]),
                None,
                true,
            )
            .await
    }

    /// Available trends.
    pub async fn available_trends(&self) -> Result<Value> {
        self.client.get(endpoints::v11::available_trends()).await
    }
    /// Place trends.
    pub async fn place_trends(&self, woeid: i64) -> Result<Value> {
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoints::v11::trends_place(),
                None,
                Some(vec![("id".into(), woeid.to_string())]),
                None,
                true,
            )
            .await
    }

    async fn friendships_raw(
        &self,
        endpoint: String,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut params = vec![("count".into(), count.to_string())];
        if let Some(v) = user_id {
            params.push(("user_id".into(), v));
        }
        if let Some(v) = screen_name {
            params.push(("screen_name".into(), v));
        }
        if let Some(v) = cursor {
            params.push(("cursor".into(), v));
        }
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoint,
                None,
                Some(params),
                None,
                true,
            )
            .await
    }

    /// Python parity helper for friendship lists.
    pub async fn _friendships(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        endpoint: String,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships_raw(endpoint, user_id, screen_name, count, cursor)
            .await
    }

    /// Python parity helper for friendship ids.
    pub async fn _friendship_ids(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        endpoint: String,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships_raw(endpoint, user_id, screen_name, count, cursor)
            .await
    }

    /// Followers list.
    pub async fn followers_list(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships_raw(
            endpoints::v11::followers_list(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }
    /// Friends list.
    pub async fn friends_list(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships_raw(
            endpoints::v11::friends_list(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }
    /// Followers ids.
    pub async fn followers_ids(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships_raw(
            endpoints::v11::followers_ids(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }
    /// Friends ids.
    pub async fn friends_ids(
        &self,
        user_id: Option<String>,
        screen_name: Option<String>,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships_raw(
            endpoints::v11::friends_ids(),
            user_id,
            screen_name,
            count,
            cursor,
        )
        .await
    }

    /// DM new.
    pub async fn dm_new(
        &self,
        conversation_id: &str,
        text: &str,
        media_id: Option<String>,
        reply_to: Option<String>,
    ) -> Result<Value> {
        let mut body = json!({"cards_platform": "Web-12", "conversation_id": conversation_id, "dm_users": false, "include_cards": 1, "include_quote_count": true, "recipient_ids": false, "text": text});
        if let Some(v) = media_id {
            body["media_id"] = v.into();
        }
        if let Some(v) = reply_to {
            body["reply_to_dm_id"] = v.into();
        }
        self.client
            .request_raw(
                reqwest::Method::POST,
                endpoints::v11::dm_new(),
                None,
                None,
                Some(RequestBody::Json(body)),
                true,
            )
            .await
    }

    /// DM conversation.
    pub async fn dm_conversation(
        &self,
        conversation_id: &str,
        max_id: Option<String>,
    ) -> Result<Value> {
        let mut params = vec![
            ("context".into(), "FETCH_DM_CONVERSATION_HISTORY".into()),
            ("include_conversation_info".into(), "true".into()),
        ];
        if let Some(v) = max_id {
            params.push(("max_id".into(), v));
        }
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoints::v11::dm_conversation(conversation_id),
                None,
                Some(params),
                None,
                true,
            )
            .await
    }

    /// Conversation update name.
    pub async fn conversation_update_name(&self, group_id: &str, name: &str) -> Result<Value> {
        self.client
            .request_raw(
                reqwest::Method::POST,
                endpoints::v11::conversation_update_name(group_id),
                None,
                None,
                Some(RequestBody::Form(vec![("name".into(), name.into())])),
                true,
            )
            .await
    }

    async fn notifications(
        &self,
        endpoint: String,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut params = vec![("count".into(), count.to_string())];
        if let Some(v) = cursor {
            params.push(("cursor".into(), v));
        }
        self.client
            .request_raw(
                reqwest::Method::GET,
                endpoint,
                None,
                Some(params),
                None,
                true,
            )
            .await
    }

    /// Python parity helper for notifications.
    pub async fn _notifications(
        &self,
        endpoint: String,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.notifications(endpoint, count, cursor).await
    }

    /// All notifications.
    pub async fn notifications_all(&self, count: i64, cursor: Option<String>) -> Result<Value> {
        self.notifications(endpoints::v11::notifications_all(), count, cursor)
            .await
    }
    /// Verified notifications.
    pub async fn notifications_verified(
        &self,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.notifications(endpoints::v11::notifications_verified(), count, cursor)
            .await
    }
    /// Mentions notifications.
    pub async fn notifications_mentions(
        &self,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.notifications(endpoints::v11::notifications_mentions(), count, cursor)
            .await
    }

    /// Live pipeline update subscriptions.
    pub async fn live_pipeline_update_subscriptions(
        &self,
        session: &str,
        subscribe: Vec<String>,
        unsubscribe: Vec<String>,
    ) -> Result<Value> {
        let mut headers = self.client.base_headers();
        headers.insert(
            "LivePipeline-Session",
            session.parse().expect("valid session"),
        );
        self.client
            .request_raw(
                reqwest::Method::POST,
                endpoints::v11::live_pipeline_update_subscriptions(),
                Some(headers),
                None,
                Some(RequestBody::Form(vec![
                    ("sub_topics".into(), serde_json::to_string(&subscribe)?),
                    ("unsub_topics".into(), serde_json::to_string(&unsubscribe)?),
                ])),
                true,
            )
            .await
    }

    /// User state.
    pub async fn user_state(&self) -> Result<Value> {
        self.client.get(endpoints::v11::user_state()).await
    }
}
