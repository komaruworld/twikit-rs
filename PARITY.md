# twikit Python parity status

This crate is a native Rust rewrite. It does not embed Python and does not use
FFI.

## Covered

- Core authenticated and guest clients
- Cookie load/save
- Base request handling, JSON/form/multipart bodies
- GraphQL query/mutation plumbing
- V1.1 request plumbing
- Tweets: search, lookup, user timelines, create, delete, favorite, retweet
- Media: upload, status, metadata
- Polls: create card, vote
- Bookmarks and bookmark folders
- Follow, unfollow, block, unblock, mute, unmute
- Trends and geo
- Direct messages and group direct messages as raw-backed models
- Lists as raw-backed models
- Notifications as raw-backed models
- Communities as raw-backed models
- Scheduled tweet fetch/delete

## Still not full 1:1

- Login/onboarding flow is not fully ported.
- Captcha unlock is not fully ported.
- Python's JavaScript-derived `X-Client-Transaction-Id` algorithm is replaced by
  a native deterministic generator.
- Streaming websocket session is only modeled at the topic/payload level.
- Many Python object instance convenience methods are represented as client
  methods or raw-backed models rather than exact method-for-method object APIs.
- More parity tests against captured real API payloads are needed.
