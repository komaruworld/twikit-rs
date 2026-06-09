use twikit::Client;
use twikit::TweetSearchProduct;
use twikit::TweetType;

#[tokio::test(flavor = "current_thread")]
#[ignore = "live login requires TWIKIT_RS_TEST_USERNAME, TWIKIT_RS_TEST_EMAIL, and TWIKIT_RS_TEST_PASSWORD"]
async fn live_login_with_env_credentials() {
    let username = match std::env::var("TWIKIT_RS_TEST_USERNAME") {
        Ok(value) if !value.is_empty() => value,
        _ => return,
    };
    let email = match std::env::var("TWIKIT_RS_TEST_EMAIL") {
        Ok(value) if !value.is_empty() => value,
        _ => return,
    };
    let password = match std::env::var("TWIKIT_RS_TEST_PASSWORD") {
        Ok(value) if !value.is_empty() => value,
        _ => return,
    };

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .login(&username, Some(&email), &password)
        .await
        .expect("live login");
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "read-only live cookie session; set TWIKIT_RS_BROWSER_COOKIES or create /tmp/json"]
async fn live_readonly_cookie_session() {
    let cookie_path =
        std::env::var("TWIKIT_RS_BROWSER_COOKIES").unwrap_or_else(|_| "/tmp/json".to_string());
    if !std::path::Path::new(&cookie_path).exists() {
        eprintln!("cookie file not found: {cookie_path}");
        return;
    }

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .load_browser_cookies(&cookie_path)
        .await
        .expect("load browser cookies");

    match client._get_user_state().await {
        Ok(state) => println!("user_state read succeeded: {state}"),
        Err(error) => panic!("user_state read failed: {}", sanitized_error(&error)),
    }

    match client
        .search_tweet("from:TwitterDev", TweetSearchProduct::Latest, 1, None)
        .await
    {
        Ok(timeline) => println!("read-only search returned {} item(s)", timeline.items.len()),
        Err(error) => println!("read-only search failed: {}", sanitized_error(&error)),
    }
}

fn sanitized_error(error: &twikit::Error) -> String {
    match error {
        twikit::Error::Api { kind, status, .. } => format!("{kind} status {status}"),
        other => other.to_string(),
    }
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "read-only live cookie matrix; set TWIKIT_RS_BROWSER_COOKIES or create /tmp/json"]
async fn live_readonly_cookie_matrix() {
    let cookie_path =
        std::env::var("TWIKIT_RS_BROWSER_COOKIES").unwrap_or_else(|_| "/tmp/json".to_string());
    if !std::path::Path::new(&cookie_path).exists() {
        eprintln!("cookie file not found: {cookie_path}");
        return;
    }

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .load_browser_cookies(&cookie_path)
        .await
        .expect("load browser cookies");

    run_case("user_state", client._get_user_state()).await;
    run_case("user_id", client.user_id()).await;
    run_case("user", client.user()).await;
    run_case(
        "search_tweet_latest",
        client.search_tweet("from:xai", TweetSearchProduct::Latest, 1, None),
    )
    .await;
    run_case(
        "search_tweet_top",
        client.search_tweet("rustlang", TweetSearchProduct::Top, 1, None),
    )
    .await;
    run_case("search_user", client.search_user("xai", 1, None)).await;
    run_case(
        "get_user_by_screen_name",
        client.get_user_by_screen_name("xai"),
    )
    .await;
    run_case("get_user_by_id", client.get_user_by_id("2244994945")).await;
    run_case("get_tweet_by_id", client.get_tweet_by_id("20")).await;
    run_case(
        "get_tweets_by_ids",
        client.get_tweets_by_ids(vec!["20".to_string()]),
    )
    .await;
    run_case(
        "get_user_tweets",
        client.get_user_tweets("2244994945", TweetType::Tweets, 1, None),
    )
    .await;
    run_case(
        "get_user_highlights_tweets",
        client.get_user_highlights_tweets("2244994945", 1, None),
    )
    .await;
    run_case("get_similar_tweets", client.get_similar_tweets("20")).await;
    run_case("get_retweeters", client.get_retweeters("20", 1, None)).await;
    run_case("get_favoriters", client.get_favoriters("20", 1, None)).await;
    run_case("get_available_locations", client.get_available_locations()).await;
    run_case("get_place_trends", client.get_place_trends(1)).await;
    run_case("get_trends", client.get_trends("trending", 1)).await;
    run_case(
        "reverse_geocode",
        client.reverse_geocode(37.782112, -122.400612, None, None, Some(1)),
    )
    .await;
    run_case(
        "search_geo",
        client.search_geo(Some("San Francisco".to_string()), None, None),
    )
    .await;
    run_case("get_bookmarks", client.get_bookmarks(1, None, None)).await;
    run_case("get_bookmark_folders", client.get_bookmark_folders(None)).await;
    run_case("get_lists", client.get_lists(1, None)).await;
    run_case(
        "get_notifications",
        client.get_notifications("all", 1, None),
    )
    .await;
    run_case(
        "get_communities_timeline",
        client.get_communities_timeline(1, None),
    )
    .await;
    run_case("get_scheduled_tweets", client.get_scheduled_tweets()).await;
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "read-only live tweet search; set TWIKIT_RS_BROWSER_COOKIES or create /tmp/json"]
async fn live_readonly_tweet_search_matrix() {
    let cookie_path =
        std::env::var("TWIKIT_RS_BROWSER_COOKIES").unwrap_or_else(|_| "/tmp/json".to_string());
    if !std::path::Path::new(&cookie_path).exists() {
        eprintln!("cookie file not found: {cookie_path}");
        return;
    }

    let client = Client::new(Some("en-US".to_string())).expect("client");
    client
        .load_browser_cookies(&cookie_path)
        .await
        .expect("load browser cookies");

    run_tweet_search_case(
        &client,
        "latest_from_xai",
        "from:xai",
        TweetSearchProduct::Latest,
        true,
    )
    .await;
    run_tweet_search_case(
        &client,
        "top_rustlang",
        "rustlang",
        TweetSearchProduct::Top,
        true,
    )
    .await;
    run_tweet_search_case(
        &client,
        "latest_hashtag_rust",
        "#rustlang",
        TweetSearchProduct::Latest,
        true,
    )
    .await;
    run_tweet_search_case(
        &client,
        "media_xai",
        "from:xai",
        TweetSearchProduct::Media,
        false,
    )
    .await;
}

async fn run_tweet_search_case(
    client: &Client,
    name: &str,
    query: &str,
    product: TweetSearchProduct,
    require_items: bool,
) {
    match client.search_tweet(query, product, 5, None).await {
        Ok(timeline) => {
            println!(
                "{name}: OK items={} next_cursor={}",
                timeline.items.len(),
                timeline.next_cursor.is_some()
            );
            if require_items {
                assert!(
                    !timeline.items.is_empty(),
                    "{name} returned no parsed tweet items"
                );
            }
            if let Some(cursor) = timeline.next_cursor.as_ref() {
                assert!(!cursor.is_empty(), "{name} returned an empty next cursor");
                match timeline.next().await {
                    Ok(next) => println!("{name}_next: OK items={}", next.items.len()),
                    Err(error) => panic!("{name}_next failed: {}", sanitized_error(&error)),
                }
            }
        }
        Err(error) => panic!("{name}: FAIL {}", sanitized_error(&error)),
    }
}

async fn run_case<T>(name: &str, future: impl std::future::Future<Output = twikit::Result<T>>) {
    match future.await {
        Ok(_) => println!("{name}: OK"),
        Err(error) => println!("{name}: FAIL {}", sanitized_error(&error)),
    }
}
