//! GraphQL method-for-method wrapper mirroring Python twikit's GQLClient.

use serde_json::{json, Value};

use crate::client::Client;
use crate::constants;
use crate::endpoints::{self, GqlEndpoint};
use crate::error::Result;

/// Python parity endpoint helper.
pub struct Endpoint;

impl Endpoint {
    /// Build GraphQL URL.
    pub fn url(path: &str) -> String {
        format!("https://{}/i/api/graphql/{path}", crate::constants::DOMAIN)
    }
}

/// Low-level GraphQL client.
#[derive(Debug, Clone)]
pub struct GQLClient {
    client: Client,
}

impl GQLClient {
    /// Create a wrapper around a high-level client.
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    /// Generic GraphQL GET.
    pub async fn gql_get(
        &self,
        endpoint: GqlEndpoint,
        variables: Value,
        features: Option<Value>,
        extra_params: Option<Value>,
    ) -> Result<Value> {
        self.client
            .gql_get_raw(endpoint, variables, features, extra_params)
            .await
    }

    /// Generic GraphQL POST.
    pub async fn gql_post(
        &self,
        endpoint: GqlEndpoint,
        variables: Value,
        features: Option<Value>,
        extra_data: Option<Value>,
    ) -> Result<Value> {
        self.client
            .gql_post_raw(endpoint, variables, features, extra_data)
            .await
    }

    /// Search timeline.
    pub async fn search_timeline(
        &self,
        query: &str,
        product: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"rawQuery": query, "count": count, "querySource": "typed_query", "product": product});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::SEARCH_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Similar posts.
    pub async fn similar_posts(&self, tweet_id: &str) -> Result<Value> {
        self.gql_get(
            endpoints::SIMILAR_POSTS,
            json!({"tweet_id": tweet_id}),
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Create tweet mutation.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_tweet(
        &self,
        is_note_tweet: bool,
        text: &str,
        media_entities: Value,
        poll_uri: Option<String>,
        reply_to: Option<String>,
        attachment_url: Option<String>,
        community_id: Option<String>,
        share_with_followers: bool,
        richtext_options: Option<Value>,
        edit_tweet_id: Option<String>,
        limit_mode: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({
            "tweet_text": text,
            "dark_request": false,
            "media": {"media_entities": media_entities, "possibly_sensitive": false},
            "semantic_annotation_ids": []
        });
        if let Some(poll_uri) = poll_uri {
            variables["card_uri"] = poll_uri.into();
        }
        if let Some(reply_to) = reply_to {
            variables["reply"] =
                json!({"in_reply_to_tweet_id": reply_to, "exclude_reply_user_ids": []});
        }
        if let Some(limit_mode) = limit_mode {
            variables["conversation_control"] = json!({"mode": limit_mode});
        }
        if let Some(attachment_url) = attachment_url {
            variables["attachment_url"] = attachment_url.into();
        }
        if let Some(community_id) = community_id {
            variables["semantic_annotation_ids"] =
                json!([{"entity_id": community_id, "group_id": "8", "domain_id": "31"}]);
            variables["broadcast"] = share_with_followers.into();
        }
        let mut is_note_tweet = is_note_tweet;
        if let Some(richtext_options) = richtext_options {
            is_note_tweet = true;
            variables["richtext_options"] = json!({"richtext_tags": richtext_options});
        }
        if let Some(edit_tweet_id) = edit_tweet_id {
            variables["edit_options"] = json!({"previous_tweet_id": edit_tweet_id});
        }
        let endpoint = if is_note_tweet {
            endpoints::CREATE_NOTE_TWEET
        } else {
            endpoints::CREATE_TWEET
        };
        let features = if is_note_tweet {
            constants::note_tweet_features()
        } else {
            constants::features()
        };
        self.gql_post(endpoint, variables, Some(features), None)
            .await
    }

    /// Create scheduled tweet.
    pub async fn create_scheduled_tweet(
        &self,
        scheduled_at: &str,
        text: &str,
        media_ids: Vec<String>,
    ) -> Result<Value> {
        self.gql_post(endpoints::CREATE_SCHEDULED_TWEET, json!({"post_tweet_request": {"auto_populate_reply_metadata": false, "status": text, "exclude_reply_user_ids": [], "media_ids": media_ids}, "execute_at": scheduled_at}), None, None).await
    }

    /// Delete tweet.
    pub async fn delete_tweet(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DELETE_TWEET,
            json!({"tweet_id": tweet_id, "dark_request": false}),
            None,
            None,
        )
        .await
    }

    /// User by screen name.
    pub async fn user_by_screen_name(&self, screen_name: &str) -> Result<Value> {
        self.gql_get(
            endpoints::USER_BY_SCREEN_NAME,
            json!({"screen_name": screen_name, "withSafetyModeUserFields": false}),
            Some(constants::user_features()),
            Some(json!({"fieldToggles": {"withAuxiliaryUserLabels": false}})),
        )
        .await
    }

    /// User by REST id.
    pub async fn user_by_rest_id(&self, user_id: &str) -> Result<Value> {
        self.gql_get(
            endpoints::USER_BY_REST_ID,
            json!({"userId": user_id, "withSafetyModeUserFields": true}),
            Some(constants::user_features()),
            None,
        )
        .await
    }

    /// Tweet detail.
    pub async fn tweet_detail(&self, tweet_id: &str, cursor: Option<String>) -> Result<Value> {
        let mut variables = json!({"focalTweetId": tweet_id, "with_rux_injections": false, "includePromotedContent": true, "withCommunity": true, "withQuickPromoteEligibilityTweetFields": true, "withBirdwatchNotes": true, "withVoice": true, "withV2Timeline": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::TWEET_DETAIL,
            variables,
            Some(constants::features()),
            Some(json!({"fieldToggles": {"withAuxiliaryUserLabels": false}})),
        )
        .await
    }

    /// Fetch scheduled tweets.
    pub async fn fetch_scheduled_tweets(&self) -> Result<Value> {
        self.gql_get(
            endpoints::FETCH_SCHEDULED_TWEETS,
            json!({"ascending": true}),
            None,
            None,
        )
        .await
    }

    /// Delete scheduled tweet.
    pub async fn delete_scheduled_tweet(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DELETE_SCHEDULED_TWEET,
            json!({"scheduled_tweet_id": tweet_id}),
            None,
            None,
        )
        .await
    }

    /// Tweet engagements.
    pub async fn tweet_engagements(
        &self,
        tweet_id: &str,
        count: i64,
        cursor: Option<String>,
        endpoint: GqlEndpoint,
    ) -> Result<Value> {
        let mut variables =
            json!({"tweetId": tweet_id, "count": count, "includePromotedContent": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(endpoint, variables, Some(constants::features()), None)
            .await
    }

    /// Retweeters.
    pub async fn retweeters(
        &self,
        tweet_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.tweet_engagements(tweet_id, count, cursor, endpoints::RETWEETERS)
            .await
    }

    /// Favoriters.
    pub async fn favoriters(
        &self,
        tweet_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.tweet_engagements(tweet_id, count, cursor, endpoints::FAVORITERS)
            .await
    }

    /// Community note lookup.
    pub async fn bird_watch_one_note(&self, note_id: &str) -> Result<Value> {
        self.gql_get(
            endpoints::FETCH_COMMUNITY_NOTE,
            json!({"note_id": note_id}),
            Some(constants::features()),
            None,
        )
        .await
    }

    async fn get_user_tweets_raw(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
        endpoint: GqlEndpoint,
    ) -> Result<Value> {
        let mut variables = json!({"userId": user_id, "count": count, "includePromotedContent": true, "withQuickPromoteEligibilityTweetFields": true, "withVoice": true, "withV2Timeline": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(endpoint, variables, Some(constants::features()), None)
            .await
    }

    /// Python parity helper.
    pub async fn _get_user_tweets(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
        endpoint: GqlEndpoint,
    ) -> Result<Value> {
        self.get_user_tweets_raw(user_id, count, cursor, endpoint)
            .await
    }

    /// User tweets.
    pub async fn user_tweets(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_user_tweets_raw(user_id, count, cursor, endpoints::USER_TWEETS)
            .await
    }
    /// User tweets and replies.
    pub async fn user_tweets_and_replies(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_user_tweets_raw(user_id, count, cursor, endpoints::USER_TWEETS_AND_REPLIES)
            .await
    }
    /// User media.
    pub async fn user_media(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_user_tweets_raw(user_id, count, cursor, endpoints::USER_MEDIA)
            .await
    }
    /// User likes.
    pub async fn user_likes(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_user_tweets_raw(user_id, count, cursor, endpoints::USER_LIKES)
            .await
    }

    /// User highlights.
    pub async fn user_highlights_tweets(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"userId": user_id, "count": count, "includePromotedContent": true, "withVoice": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::USER_HIGHLIGHTS_TWEETS,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Home timeline.
    pub async fn home_timeline(
        &self,
        count: i64,
        seen_tweet_ids: Vec<String>,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"count": count, "includePromotedContent": true, "latestControlAvailable": true, "requestContext": "launch", "withCommunity": true, "seenTweetIds": seen_tweet_ids});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_post(
            endpoints::HOME_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Home latest timeline.
    pub async fn home_latest_timeline(
        &self,
        count: i64,
        seen_tweet_ids: Vec<String>,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"count": count, "includePromotedContent": true, "latestControlAvailable": true, "requestContext": "launch", "withCommunity": true, "seenTweetIds": seen_tweet_ids});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_post(
            endpoints::HOME_LATEST_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Favorite tweet.
    pub async fn favorite_tweet(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::FAVORITE_TWEET,
            json!({"tweet_id": tweet_id}),
            None,
            None,
        )
        .await
    }
    /// Unfavorite tweet.
    pub async fn unfavorite_tweet(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::UNFAVORITE_TWEET,
            json!({"tweet_id": tweet_id}),
            None,
            None,
        )
        .await
    }
    /// Retweet.
    pub async fn retweet(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::CREATE_RETWEET,
            json!({"tweet_id": tweet_id, "dark_request": false}),
            None,
            None,
        )
        .await
    }
    /// Delete retweet.
    pub async fn delete_retweet(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DELETE_RETWEET,
            json!({"source_tweet_id": tweet_id, "dark_request": false}),
            None,
            None,
        )
        .await
    }
    /// Create bookmark.
    pub async fn create_bookmark(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::CREATE_BOOKMARK,
            json!({"tweet_id": tweet_id}),
            None,
            None,
        )
        .await
    }
    /// Bookmark to folder.
    pub async fn bookmark_tweet_to_folder(&self, tweet_id: &str, folder_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::BOOKMARK_TO_FOLDER,
            json!({"tweet_id": tweet_id, "bookmark_collection_id": folder_id}),
            None,
            None,
        )
        .await
    }
    /// Delete bookmark.
    pub async fn delete_bookmark(&self, tweet_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DELETE_BOOKMARK,
            json!({"tweet_id": tweet_id}),
            None,
            None,
        )
        .await
    }

    /// Bookmarks.
    pub async fn bookmarks(&self, count: i64, cursor: Option<String>) -> Result<Value> {
        let mut variables = json!({"count": count, "includePromotedContent": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::BOOKMARKS,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Bookmark folder timeline.
    pub async fn bookmark_folder_timeline(
        &self,
        count: i64,
        cursor: Option<String>,
        folder_id: &str,
    ) -> Result<Value> {
        let mut variables = json!({"count": count, "includePromotedContent": true, "bookmark_collection_id": folder_id});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::BOOKMARK_FOLDER_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Delete all bookmarks.
    pub async fn delete_all_bookmarks(&self) -> Result<Value> {
        self.gql_post(endpoints::BOOKMARKS_ALL_DELETE, json!({}), None, None)
            .await
    }

    /// Bookmark folders slice.
    pub async fn bookmark_folders_slice(&self, cursor: Option<String>) -> Result<Value> {
        let mut variables = json!({});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(endpoints::BOOKMARK_FOLDERS_SLICE, variables, None, None)
            .await
    }

    /// Edit bookmark folder.
    pub async fn edit_bookmark_folder(&self, folder_id: &str, name: &str) -> Result<Value> {
        self.gql_post(
            endpoints::EDIT_BOOKMARK_FOLDER,
            json!({"bookmark_collection_id": folder_id, "name": name}),
            None,
            None,
        )
        .await
    }

    /// Delete bookmark folder.
    pub async fn delete_bookmark_folder(&self, folder_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DELETE_BOOKMARK_FOLDER,
            json!({"bookmark_collection_id": folder_id}),
            None,
            None,
        )
        .await
    }

    /// Create bookmark folder.
    pub async fn create_bookmark_folder(&self, name: &str) -> Result<Value> {
        self.gql_post(
            endpoints::CREATE_BOOKMARK_FOLDER,
            json!({"name": name}),
            None,
            None,
        )
        .await
    }

    async fn friendships(
        &self,
        user_id: &str,
        count: i64,
        endpoint: GqlEndpoint,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables =
            json!({"userId": user_id, "count": count, "includePromotedContent": false});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(endpoint, variables, Some(constants::features()), None)
            .await
    }

    /// Python parity helper.
    pub async fn _friendships(
        &self,
        user_id: &str,
        count: i64,
        endpoint: GqlEndpoint,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships(user_id, count, endpoint, cursor).await
    }

    /// Followers.
    pub async fn followers(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships(user_id, count, endpoints::FOLLOWERS, cursor)
            .await
    }

    /// Blue verified followers.
    pub async fn blue_verified_followers(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships(user_id, count, endpoints::BLUE_VERIFIED_FOLLOWERS, cursor)
            .await
    }

    /// Followers you know.
    pub async fn followers_you_know(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships(user_id, count, endpoints::FOLLOWERS_YOU_KNOW, cursor)
            .await
    }

    /// Following.
    pub async fn following(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships(user_id, count, endpoints::FOLLOWING, cursor)
            .await
    }

    /// Creator subscriptions.
    pub async fn user_creator_subscriptions(
        &self,
        user_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.friendships(
            user_id,
            count,
            endpoints::USER_CREATOR_SUBSCRIPTIONS,
            cursor,
        )
        .await
    }

    /// Add DM reaction.
    pub async fn user_dm_reaction_mutation_add_mutation(
        &self,
        message_id: &str,
        conversation_id: &str,
        emoji: &str,
    ) -> Result<Value> {
        self.gql_post(
            endpoints::USER_DM_REACTION_MUTATION_ADD_MUTATION,
            json!({"messageId": message_id, "conversationId": conversation_id, "reactionTypes": ["Emoji"], "emojiReactions": [emoji]}),
            None,
            None,
        )
        .await
    }

    /// Remove DM reaction.
    pub async fn user_dm_reaction_mutation_remove_mutation(
        &self,
        message_id: &str,
        conversation_id: &str,
        emoji: &str,
    ) -> Result<Value> {
        self.gql_post(
            endpoints::USER_DM_REACTION_MUTATION_REMOVE_MUTATION,
            json!({"messageId": message_id, "conversationId": conversation_id, "reactionTypes": ["Emoji"], "emojiReactions": [emoji]}),
            None,
            None,
        )
        .await
    }

    /// Delete DM.
    pub async fn dm_message_delete_mutation(&self, message_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DM_MESSAGE_DELETE_MUTATION,
            json!({"messageId": message_id}),
            None,
            None,
        )
        .await
    }

    /// Add participants.
    pub async fn add_participants_mutation(
        &self,
        group_id: &str,
        user_ids: Vec<String>,
    ) -> Result<Value> {
        self.gql_post(
            endpoints::ADD_PARTICIPANTS_MUTATION,
            json!({"addedParticipants": user_ids, "conversationId": group_id}),
            None,
            None,
        )
        .await
    }

    /// Create list.
    pub async fn create_list(
        &self,
        name: &str,
        description: &str,
        is_private: bool,
    ) -> Result<Value> {
        self.gql_post(
            endpoints::CREATE_LIST,
            json!({"isPrivate": is_private, "name": name, "description": description}),
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// Edit list banner.
    pub async fn edit_list_banner(&self, list_id: &str, media_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::EDIT_LIST_BANNER,
            json!({"listId": list_id, "mediaId": media_id}),
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// Delete list banner.
    pub async fn delete_list_banner(&self, list_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::DELETE_LIST_BANNER,
            json!({"listId": list_id}),
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// Update list.
    pub async fn update_list(
        &self,
        list_id: &str,
        name: Option<String>,
        description: Option<String>,
        is_private: Option<bool>,
    ) -> Result<Value> {
        let mut variables = json!({"listId": list_id});
        if let Some(name) = name {
            variables["name"] = name.into();
        }
        if let Some(description) = description {
            variables["description"] = description.into();
        }
        if let Some(is_private) = is_private {
            variables["isPrivate"] = is_private.into();
        }
        self.gql_post(
            endpoints::UPDATE_LIST,
            variables,
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// List add member.
    pub async fn list_add_member(&self, list_id: &str, user_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::LIST_ADD_MEMBER,
            json!({"listId": list_id, "userId": user_id}),
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// List remove member.
    pub async fn list_remove_member(&self, list_id: &str, user_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::LIST_REMOVE_MEMBER,
            json!({"listId": list_id, "userId": user_id}),
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// List management page timeline.
    pub async fn list_management_pace_timeline(
        &self,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"count": count});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::LIST_MANAGEMENT_PAGE_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// List by rest id.
    pub async fn list_by_rest_id(&self, list_id: &str) -> Result<Value> {
        self.gql_get(
            endpoints::LIST_BY_REST_ID,
            json!({"listId": list_id}),
            Some(constants::list_features()),
            None,
        )
        .await
    }

    /// List latest tweets.
    pub async fn list_latest_tweets_timeline(
        &self,
        list_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"listId": list_id, "count": count});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::LIST_LATEST_TWEETS_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    async fn list_users(
        &self,
        endpoint: GqlEndpoint,
        list_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"listId": list_id, "count": count});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(endpoint, variables, Some(constants::features()), None)
            .await
    }

    /// Python parity helper.
    pub async fn _list_users(
        &self,
        endpoint: GqlEndpoint,
        list_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.list_users(endpoint, list_id, count, cursor).await
    }

    /// List members.
    pub async fn list_members(
        &self,
        list_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.list_users(endpoints::LIST_MEMBERS, list_id, count, cursor)
            .await
    }

    /// List subscribers.
    pub async fn list_subscribers(
        &self,
        list_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.list_users(endpoints::LIST_SUBSCRIBERS, list_id, count, cursor)
            .await
    }

    /// Search community.
    pub async fn search_community(&self, query: &str, cursor: Option<String>) -> Result<Value> {
        let mut variables = json!({"query": query});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(endpoints::SEARCH_COMMUNITY, variables, None, None)
            .await
    }

    /// Community query.
    pub async fn community_query(&self, community_id: &str) -> Result<Value> {
        self.gql_get(
            endpoints::COMMUNITY_QUERY,
            json!({"communityId": community_id}),
            None,
            None,
        )
        .await
    }

    /// Community media timeline.
    pub async fn community_media_timeline(
        &self,
        community_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables =
            json!({"communityId": community_id, "count": count, "withCommunity": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::COMMUNITY_MEDIA_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Community tweets timeline.
    pub async fn community_tweets_timeline(
        &self,
        community_id: &str,
        ranking_mode: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"communityId": community_id, "count": count, "withCommunity": true, "rankingMode": ranking_mode});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::COMMUNITY_TWEETS_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Communities main page timeline.
    pub async fn communities_main_page_timeline(
        &self,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"count": count, "withCommunity": true});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoints::COMMUNITIES_MAIN_PAGE_TIMELINE,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Join community.
    pub async fn join_community(&self, community_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::JOIN_COMMUNITY,
            json!({"communityId": community_id}),
            None,
            None,
        )
        .await
    }

    /// Leave community.
    pub async fn leave_community(&self, community_id: &str) -> Result<Value> {
        self.gql_post(
            endpoints::LEAVE_COMMUNITY,
            json!({"communityId": community_id}),
            None,
            None,
        )
        .await
    }

    /// Request to join community.
    pub async fn request_to_join_community(
        &self,
        community_id: &str,
        answer: Option<String>,
    ) -> Result<Value> {
        self.gql_post(
            endpoints::REQUEST_TO_JOIN_COMMUNITY,
            json!({"communityId": community_id, "answer": answer.unwrap_or_default()}),
            None,
            None,
        )
        .await
    }

    async fn get_community_users(
        &self,
        endpoint: GqlEndpoint,
        community_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        let mut variables = json!({"communityId": community_id, "count": count});
        if let Some(cursor) = cursor {
            variables["cursor"] = cursor.into();
        }
        self.gql_get(
            endpoint,
            variables,
            Some(json!({"responsive_web_graphql_timeline_navigation_enabled": true})),
            None,
        )
        .await
    }

    /// Python parity helper.
    pub async fn _get_community_users(
        &self,
        endpoint: GqlEndpoint,
        community_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_community_users(endpoint, community_id, count, cursor)
            .await
    }

    /// Members slice timeline query.
    pub async fn members_slice_timeline_query(
        &self,
        community_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_community_users(
            endpoints::MEMBERS_SLICE_TIMELINE_QUERY,
            community_id,
            count,
            cursor,
        )
        .await
    }

    /// Moderators slice timeline query.
    pub async fn moderators_slice_timeline_query(
        &self,
        community_id: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
        self.get_community_users(
            endpoints::MODERATORS_SLICE_TIMELINE_QUERY,
            community_id,
            count,
            cursor,
        )
        .await
    }

    /// Community tweet search module query.
    pub async fn community_tweet_search_module_query(
        &self,
        community_id: &str,
        query: &str,
        count: i64,
        cursor: Option<String>,
    ) -> Result<Value> {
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
        self.gql_get(
            endpoints::COMMUNITY_TWEET_SEARCH_MODULE_QUERY,
            variables,
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Tweet results by ids.
    pub async fn tweet_results_by_rest_ids(&self, tweet_ids: Vec<String>) -> Result<Value> {
        self.gql_get(
            endpoints::TWEET_RESULTS_BY_REST_IDS,
            json!({"tweetIds": tweet_ids, "includePromotedContent": true, "withBirdwatchNotes": true, "withVoice": true, "withCommunity": true}),
            Some(constants::features()),
            None,
        )
        .await
    }

    /// Tweet result by id.
    pub async fn tweet_result_by_rest_id(&self, tweet_id: &str) -> Result<Value> {
        self.gql_get(
            endpoints::TWEET_RESULT_BY_REST_ID,
            json!({"tweetId": tweet_id, "withCommunity": false, "includePromotedContent": false, "withVoice": false}),
            Some(constants::features()),
            None,
        )
        .await
    }
}
