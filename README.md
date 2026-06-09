# twikit-rs

Async Rust client for the Twitter/X web API surface used by `twikit`.

This crate is unofficial and depends on private web endpoints that can change
without notice. Use it only where that tradeoff is acceptable.

## Install

```toml
[dependencies]
twikit-rs = "0.1"
```

The library crate name is `twikit`:

```rust
use twikit::{Client, TweetSearchProduct};

#[tokio::main]
async fn main() -> twikit::Result<()> {
    let client = Client::new(Some("en-US".to_string()))?;

    // Browser-cookie exports are supported. Keep this file private.
    client.load_browser_cookies("cookies.json").await?;

    let timeline = client
        .search_tweet("rustlang", TweetSearchProduct::Latest, 20, None)
        .await?;

    for tweet in timeline.items {
        println!("{} {}", tweet.id, tweet.full_text.unwrap_or_default());
    }

    Ok(())
}
```

## Features

- authenticated and guest clients
- browser-cookie and cookie-store load/save
- tweet search with cursor pagination
- tweet/user/list/bookmark/trend/geo/community/notification APIs
- tweet create/delete/favorite/retweet helpers
- media upload and media parsing
- raw JSON access beside typed models

## Live Tests

Most tests are offline:

```sh
cargo test
```

Read-only live checks use browser cookies:

```sh
chmod 600 /path/to/cookies.json
TWIKIT_RS_BROWSER_COOKIES=/path/to/cookies.json \
  cargo test live_readonly_cookie_matrix --test login_live -- --ignored --nocapture
```

