use serde_json::json;
use twikit::endpoints;
use twikit::models::{Tweet, User};

#[test]
fn endpoint_url_contains_query_id_and_operation() {
    assert_eq!(
        endpoints::CREATE_BOOKMARK.url(),
        "https://x.com/i/api/graphql/aoDbu3RHznuiSkQ9aNM67Q/CreateBookmark"
    );
}

#[test]
fn write_mutation_endpoint_ids_match_current_web_bundle() {
    let endpoints = [
        (endpoints::CREATE_TWEET, "zWBsbUW6mqkNJv25Yrp-_Q"),
        (endpoints::CREATE_NOTE_TWEET, "ByrXQo8QMEZTYkChIrGdZg"),
        (endpoints::DELETE_TWEET, "nxpZCY2K-I6QoFHAHeojFQ"),
        (endpoints::FAVORITE_TWEET, "lI07N6Otwv1PhnEgXILM7A"),
        (endpoints::UNFAVORITE_TWEET, "ZYKSe-w7KEslx3JhSIk5LA"),
        (endpoints::CREATE_RETWEET, "mbRO74GrOvSfRcJnlMapnQ"),
        (endpoints::DELETE_RETWEET, "ZyZigVsNiFO6v1dEks1eWg"),
        (endpoints::CREATE_BOOKMARK, "aoDbu3RHznuiSkQ9aNM67Q"),
        (endpoints::DELETE_BOOKMARK, "Wlmlj2-xzyS1GN3a6cj-mQ"),
        (endpoints::CREATE_LIST, "4lSOF4GqldI-NbiFET4ofQ"),
        (endpoints::UPDATE_LIST, "UzVGAR_brbQw1n3mH_PqRA"),
        (endpoints::EDIT_LIST_BANNER, "28NSvzoW3R_byXWtygy_6A"),
        (endpoints::DELETE_LIST_BANNER, "yvWETplpC2LJ5I-JpmO9kw"),
        (endpoints::LIST_ADD_MEMBER, "E5PskyoAL2YZ6PsJDebfWg"),
        (endpoints::LIST_REMOVE_MEMBER, "LNR-rIOOs8to-dcgUhLndw"),
    ];

    for (endpoint, query_id) in endpoints {
        assert_eq!(endpoint.query_id, query_id, "{}", endpoint.operation);
    }
}

#[test]
fn parses_user_model() {
    let user = User::from_value(json!({
        "rest_id": "1",
        "is_blue_verified": true,
        "legacy": {
            "created_at": "Tue Jun 09 10:00:00 +0000 2026",
            "name": "Example",
            "screen_name": "example",
            "verified": false,
            "protected": false,
            "followers_count": 10,
            "friends_count": 2,
            "statuses_count": 3
        }
    }))
    .unwrap();

    assert_eq!(user.id, "1");
    assert_eq!(user.screen_name.as_deref(), Some("example"));
    assert!(user.is_blue_verified);
}

#[test]
fn parses_tweet_model() {
    let tweet = Tweet::from_value(json!({
        "rest_id": "10",
        "core": {
            "user_results": {
                "result": {
                    "rest_id": "1",
                    "is_blue_verified": false,
                    "legacy": {"name": "Example", "screen_name": "example"}
                }
            }
        },
        "legacy": {
            "created_at": "Tue Jun 09 10:00:00 +0000 2026",
            "full_text": "hello #rust",
            "lang": "en",
            "is_quote_status": false,
            "reply_count": 1,
            "favorite_count": 2,
            "retweet_count": 3,
            "entities": {
                "hashtags": [{"text": "rust"}],
                "urls": [],
                "media": [{
                    "id_str": "99",
                    "type": "photo",
                    "media_url_https": "https://pbs.twimg.com/media/a.jpg",
                    "original_info": {"width": 640, "height": 480}
                }]
            }
        },
        "views": {"count": "42"}
    }))
    .unwrap();

    assert_eq!(tweet.id, "10");
    assert_eq!(tweet.full_text.as_deref(), Some("hello #rust"));
    assert_eq!(tweet.hashtags, vec!["rust"]);
    assert_eq!(tweet.view_count, Some(42));
    assert_eq!(tweet.media.len(), 1);
}
