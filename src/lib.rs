#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! Async Rust client for the same Twitter/X web APIs used by Python twikit.
//!
//! The crate intentionally keeps the raw JSON beside typed convenience models.
//! X changes response shapes often, and preserving the original payload prevents
//! data loss while still giving callers a Rust-first API for common workflows.

pub mod captcha;
pub mod client;
pub mod constants;
pub mod endpoints;
pub mod error;
pub mod flow;
pub mod gql;
pub mod media;
pub mod models;
pub mod result;
pub mod streaming;
pub mod transaction;
pub mod ui_metrics;
pub mod utils;
pub mod v11;

pub use captcha::{Capsolver, CaptchaSolver, UnlockHTML};
pub use client::{
    Client, ClientBuilder, ConversationControl, CreateTweetOptions, GuestClient, LoginOptions,
    RawApiResponse, RequestOptions, SearchGeoOptions, TrendsOptions, TweetDetail,
    TweetSearchProduct, TweetType,
};
pub use error::{Error, Result};
pub use flow::Flow;
pub use gql::GQLClient;
pub use media::{AnimatedGif, Media, MediaKind, MediaVariant, Photo, Stream, Video};
pub use models::{
    BookmarkFolder, Community, CommunityMember, CommunityNote, Group, GroupMessage, List, Location,
    Message, Notification, Place, PlaceTrend, PlaceTrends, Poll, ScheduledTweet, Trend, Tweet,
    User,
};
pub use result::Timeline;
pub use v11::V11Client;
