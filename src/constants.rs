//! Constants and GraphQL feature maps copied from the web client surface.

use serde_json::{json, Map, Value};

/// Public bearer token used by the Twitter/X web client.
pub const TOKEN: &str = "AAAAAAAAAAAAAAAAAAAAANRILgAAAAAAnNwIzUejRCOuH5E6I8xnZz4puTs%3D1Zv7ttfk8LF81IUq16cHjhLTvJu4FA33AGWWjCpTnA";

/// Twitter/X web domain.
pub const DOMAIN: &str = "x.com";

/// Default authenticated user agent used by Python twikit.
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_6_1) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15";

/// Default guest user agent used by Python twikit.
pub const DEFAULT_GUEST_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36";

fn feature_map(enabled: &[&str], disabled: &[&str]) -> Value {
    let mut map = Map::new();
    for key in enabled {
        map.insert((*key).to_string(), true.into());
    }
    for key in disabled {
        map.insert((*key).to_string(), false.into());
    }
    Value::Object(map)
}

/// Common tweet feature flags.
pub fn features() -> Value {
    feature_map(
        &[
            "rweb_video_screen_enabled",
            "rweb_cashtags_enabled",
            "profile_label_improvements_pcf_label_in_post_enabled",
            "responsive_web_profile_redirect_enabled",
            "rweb_tipjar_consumption_enabled",
            "verified_phone_label_enabled",
            "creator_subscriptions_tweet_preview_api_enabled",
            "c9s_tweet_anatomy_moderator_badge_enabled",
            "tweetypie_unmention_optimization_enabled",
            "responsive_web_edit_tweet_api_enabled",
            "communities_web_enable_tweet_community_results_fetch",
            "responsive_web_grok_analyze_button_fetch_trends_enabled",
            "responsive_web_grok_analyze_post_followups_enabled",
            "rweb_cashtags_composer_attachment_enabled",
            "responsive_web_jetfuel_frame",
            "responsive_web_grok_share_attachment_enabled",
            "responsive_web_grok_annotations_enabled",
            "articles_preview_enabled",
            "rweb_conversational_replies_downvote_enabled",
            "graphql_is_translatable_rweb_tweet_is_translatable_enabled",
            "view_counts_everywhere_api_enabled",
            "longform_notetweets_consumption_enabled",
            "responsive_web_twitter_article_tweet_consumption_enabled",
            "content_disclosure_indicator_enabled",
            "content_disclosure_ai_generated_indicator_enabled",
            "responsive_web_grok_show_grok_translated_post",
            "responsive_web_grok_analysis_button_from_backend",
            "post_ctas_fetch_enabled",
            "longform_notetweets_rich_text_read_enabled",
            "longform_notetweets_inline_media_enabled",
            "rweb_video_timestamps_enabled",
            "responsive_web_graphql_exclude_directive_enabled",
            "freedom_of_speech_not_reach_fetch_enabled",
            "standardized_nudges_misinfo",
            "tweet_with_visibility_results_prefer_gql_limited_actions_policy_enabled",
            "responsive_web_graphql_skip_user_profile_image_extensions_enabled",
            "responsive_web_graphql_timeline_navigation_enabled",
            "responsive_web_grok_image_annotation_enabled",
            "responsive_web_grok_imagine_annotation_enabled",
            "responsive_web_grok_community_note_auto_translation_is_enabled",
            "responsive_web_enhance_cards_enabled",
        ],
        &[
            "tweet_awards_web_tipping_enabled",
            "responsive_web_media_download_video_enabled",
        ],
    )
}

/// Feature flags for user lookups and user timelines.
pub fn user_features() -> Value {
    feature_map(
        &[
            "hidden_profile_likes_enabled",
            "hidden_profile_subscriptions_enabled",
            "profile_label_improvements_pcf_label_in_post_enabled",
            "responsive_web_profile_redirect_enabled",
            "rweb_tipjar_consumption_enabled",
            "responsive_web_graphql_exclude_directive_enabled",
            "verified_phone_label_enabled",
            "subscriptions_verification_info_is_identity_verified_enabled",
            "subscriptions_verification_info_verified_since_enabled",
            "highlights_tweets_tab_ui_enabled",
            "responsive_web_twitter_article_notes_tab_enabled",
            "subscriptions_feature_can_gift_premium",
            "creator_subscriptions_tweet_preview_api_enabled",
            "responsive_web_graphql_skip_user_profile_image_extensions_enabled",
            "responsive_web_graphql_timeline_navigation_enabled",
        ],
        &[],
    )
}

/// Feature flags for note-tweet creation.
pub fn note_tweet_features() -> Value {
    let mut value = features();
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "communities_web_enable_tweet_community_results_fetch".into(),
            true.into(),
        );
        obj.insert(
            "creator_subscriptions_quote_tweet_preview_enabled".into(),
            false.into(),
        );
        obj.insert("articles_preview_enabled".into(), false.into());
        obj.insert("rweb_tipjar_consumption_enabled".into(), true.into());
        obj.insert(
            "tweet_with_visibility_results_prefer_gql_media_interstitial_enabled".into(),
            true.into(),
        );
    }
    value
}

/// Feature flags for list queries.
pub fn list_features() -> Value {
    json!({
        "responsive_web_graphql_exclude_directive_enabled": true,
        "verified_phone_label_enabled": false,
        "responsive_web_graphql_skip_user_profile_image_extensions_enabled": false,
        "responsive_web_graphql_timeline_navigation_enabled": true
    })
}
