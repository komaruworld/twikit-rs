//! Media models and download helpers.

use std::path::Path;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::error::Result;

/// Media kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    /// Photo/image.
    Photo,
    /// Animated GIF.
    AnimatedGif,
    /// Video.
    Video,
    /// Unknown media type.
    Unknown,
}

/// Video or GIF variant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaVariant {
    /// Variant URL.
    pub url: Option<String>,
    /// Bitrate for mp4 variants.
    pub bitrate: Option<i64>,
    /// Content type.
    pub content_type: Option<String>,
    /// Raw source payload.
    pub raw: Value,
}

/// Parsed HLS playlist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct M3u8Playlist {
    /// Variant streams from `#EXT-X-STREAM-INF`.
    pub streams: Vec<M3u8Stream>,
    /// Media tracks from `#EXT-X-MEDIA`.
    pub media: Vec<M3u8Media>,
    /// Segment URIs in a media playlist.
    pub segments: Vec<String>,
}

/// HLS variant stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M3u8Stream {
    /// Absolute or original URI.
    pub uri: String,
    /// Bandwidth attribute.
    pub bandwidth: Option<i64>,
    /// Resolution attribute.
    pub resolution: Option<String>,
    /// Raw attributes.
    pub attributes: Vec<(String, String)>,
}

/// HLS media track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M3u8Media {
    /// Track type such as `SUBTITLES`.
    pub kind: Option<String>,
    /// Group id.
    pub group_id: Option<String>,
    /// Human-readable name.
    pub name: Option<String>,
    /// Language.
    pub language: Option<String>,
    /// Absolute or original URI.
    pub uri: Option<String>,
    /// Raw attributes.
    pub attributes: Vec<(String, String)>,
}

/// Parsed WebVTT document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebVtt {
    /// Subtitle cues.
    pub cues: Vec<WebVttCue>,
}

/// WebVTT cue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebVttCue {
    /// Optional cue identifier.
    pub identifier: Option<String>,
    /// Start timestamp.
    pub start: String,
    /// End timestamp.
    pub end: String,
    /// Cue text.
    pub text: String,
}

/// Tweet media entity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Media {
    /// Media id.
    pub id: Option<String>,
    /// Media kind.
    pub kind: MediaKind,
    /// Display URL.
    pub display_url: Option<String>,
    /// Expanded URL.
    pub expanded_url: Option<String>,
    /// Direct media URL.
    pub media_url: Option<String>,
    /// Width.
    pub width: Option<i64>,
    /// Height.
    pub height: Option<i64>,
    /// Video variants.
    pub variants: Vec<MediaVariant>,
    /// Raw source payload.
    pub raw: Value,
}

impl Media {
    /// Parse a media entity.
    pub fn from_value(raw: Value) -> Self {
        let kind = match raw.get("type").and_then(Value::as_str) {
            Some("photo") => MediaKind::Photo,
            Some("animated_gif") => MediaKind::AnimatedGif,
            Some("video") => MediaKind::Video,
            _ => MediaKind::Unknown,
        };

        let variants = raw
            .pointer("/video_info/variants")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|variant| MediaVariant {
                url: variant
                    .get("url")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                bitrate: variant.get("bitrate").and_then(Value::as_i64),
                content_type: variant
                    .get("content_type")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                raw: variant.clone(),
            })
            .collect();

        Self {
            id: raw
                .get("id_str")
                .or_else(|| raw.get("id"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            kind,
            display_url: raw
                .get("display_url")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            expanded_url: raw
                .get("expanded_url")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            media_url: raw
                .get("media_url_https")
                .or_else(|| raw.get("media_url"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            width: raw.pointer("/original_info/width").and_then(Value::as_i64),
            height: raw.pointer("/original_info/height").and_then(Value::as_i64),
            variants,
            raw,
        }
    }

    /// Best downloadable variant for videos and animated GIFs.
    pub fn best_variant(&self) -> Option<&MediaVariant> {
        self.variants
            .iter()
            .filter(|variant| {
                let is_mp4 = variant.content_type.as_deref() == Some("video/mp4");
                let url_is_mp4 = variant
                    .url
                    .as_deref()
                    .map(|url| url.contains(".mp4"))
                    .unwrap_or(false);
                is_mp4 || url_is_mp4
            })
            .max_by_key(|variant| variant.bitrate.unwrap_or(0))
            .or_else(|| {
                self.variants
                    .iter()
                    .filter(|variant| variant.url.is_some())
                    .max_by_key(|variant| variant.bitrate.unwrap_or(0))
            })
    }

    /// Best URL for downloading this media entity.
    pub fn best_url(&self) -> Option<&str> {
        match self.kind {
            MediaKind::Video | MediaKind::AnimatedGif => self
                .best_variant()
                .and_then(|variant| variant.url.as_deref())
                .or(self.media_url()),
            _ => self.media_url(),
        }
    }

    /// Download this media entity by its best URL.
    pub async fn download(&self) -> Result<Bytes> {
        let Some(url) = self.best_url() else {
            return Ok(Bytes::new());
        };
        Ok(reqwest::get(url).await?.bytes().await?)
    }

    /// Download this media entity to a file.
    pub async fn download_to_path(&self, output_path: impl AsRef<Path>) -> Result<()> {
        tokio::fs::write(output_path, self.download().await?).await?;
        Ok(())
    }

    /// Python parity id accessor.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
    /// Display URL.
    pub fn display_url(&self) -> Option<&str> {
        self.display_url.as_deref()
    }
    /// Expanded URL.
    pub fn expanded_url(&self) -> Option<&str> {
        self.expanded_url.as_deref()
    }
    /// Media URL.
    pub fn media_url(&self) -> Option<&str> {
        self.media_url.as_deref()
    }
    /// Source status id.
    pub fn source_status_id(&self) -> Option<&str> {
        self.raw.get("source_status_id_str").and_then(Value::as_str)
    }
    /// Source user id.
    pub fn source_user_id(&self) -> Option<&str> {
        self.raw.get("source_user_id_str").and_then(Value::as_str)
    }
    /// Type.
    pub fn r#type(&self) -> Option<&str> {
        self.raw.get("type").and_then(Value::as_str)
    }
    /// URL.
    pub fn url(&self) -> Option<&str> {
        self.raw
            .get("url")
            .and_then(Value::as_str)
            .or(self.media_url())
    }
    /// Sizes.
    pub fn sizes(&self) -> Option<&Value> {
        self.raw.get("sizes")
    }
    /// Original info.
    pub fn original_info(&self) -> Option<&Value> {
        self.raw.get("original_info")
    }
    /// Width.
    pub fn width(&self) -> Option<i64> {
        self.width
    }
    /// Height.
    pub fn height(&self) -> Option<i64> {
        self.height
    }
    /// Focus rects.
    pub fn focus_rects(&self) -> Option<&Value> {
        self.raw.pointer("/features/orig/faces")
    }
    /// Get bytes.
    pub async fn get(&self) -> Result<Bytes> {
        self.download().await
    }
}

/// Photo media.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Photo(pub Media);

impl Photo {
    /// Photo features.
    pub fn features(&self) -> Option<&Value> {
        self.0.raw.get("features")
    }
}

/// Video stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stream(pub MediaVariant);

impl Stream {
    /// URL.
    pub fn url(&self) -> Option<&str> {
        self.0.url.as_deref()
    }
    /// Bitrate.
    pub fn bitrate(&self) -> Option<i64> {
        self.0.bitrate
    }
    /// Content type.
    pub fn content_type(&self) -> Option<&str> {
        self.0.content_type.as_deref()
    }
    /// Get bytes.
    pub async fn get(&self) -> Result<Bytes> {
        let Some(url) = &self.0.url else {
            return Ok(Bytes::new());
        };
        Ok(reqwest::get(url).await?.bytes().await?)
    }
    /// Download bytes.
    pub async fn download(&self) -> Result<Bytes> {
        self.get().await
    }
    /// Download stream bytes to a file.
    pub async fn download_to_path(&self, output_path: impl AsRef<Path>) -> Result<()> {
        tokio::fs::write(output_path, self.get().await?).await?;
        Ok(())
    }
}

/// Animated GIF media.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimatedGif(pub Media);

impl AnimatedGif {
    /// Video info.
    pub fn video_info(&self) -> Option<&Value> {
        self.0.raw.get("video_info")
    }
    /// Aspect ratio.
    pub fn aspect_ratio(&self) -> Option<Vec<i64>> {
        self.0
            .raw
            .pointer("/video_info/aspect_ratio")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
    }
    /// Streams.
    pub fn streams(&self) -> Vec<Stream> {
        self.0
            .variants
            .iter()
            .filter(|variant| {
                variant
                    .content_type
                    .as_deref()
                    .map(|value| value.starts_with("video"))
                    .unwrap_or(false)
            })
            .cloned()
            .map(Stream)
            .collect()
    }
    /// Best downloadable GIF video variant.
    pub fn best_variant(&self) -> Option<&MediaVariant> {
        self.0.best_variant()
    }
}

/// Video media.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Video(pub Media);

impl Video {
    /// Video info.
    pub fn video_info(&self) -> Option<&Value> {
        self.0.raw.get("video_info")
    }
    /// Aspect ratio.
    pub fn aspect_ratio(&self) -> Option<Vec<i64>> {
        self.0
            .raw
            .pointer("/video_info/aspect_ratio")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
    }
    /// Duration millis.
    pub fn duration_millis(&self) -> Option<i64> {
        self.0
            .raw
            .pointer("/video_info/duration_millis")
            .and_then(Value::as_i64)
    }
    /// Streams.
    pub fn streams(&self) -> Vec<Stream> {
        self.0.variants.iter().cloned().map(Stream).collect()
    }
    /// Python parity private streams helper.
    pub fn _streams(&self) -> Vec<Stream> {
        self.streams()
    }
    /// Fetch and parse the HLS playlist.
    pub async fn get_playlist(&self) -> Result<Option<M3u8Playlist>> {
        let Some(variant) = self.hls_variant() else {
            return Ok(None);
        };
        let Some(url) = variant.url.as_deref() else {
            return Ok(None);
        };
        let text = reqwest::get(url).await?.text().await?;
        Ok(Some(parse_m3u8_playlist(&text, Some(url))))
    }
    /// Python parity private playlist helper.
    pub async fn _get_playlist(&self) -> Result<Option<M3u8Playlist>> {
        self.get_playlist().await
    }
    /// Fetch and parse the subtitles playlist.
    pub async fn get_subtitles_playlist(&self) -> Result<Option<M3u8Playlist>> {
        let Some(playlist) = self.get_playlist().await? else {
            return Ok(None);
        };
        let Some(track) = playlist
            .media
            .iter()
            .find(|media| media.kind.as_deref() == Some("SUBTITLES"))
        else {
            return Ok(None);
        };
        let Some(url) = track.uri.as_deref() else {
            return Ok(None);
        };
        let text = reqwest::get(url).await?.text().await?;
        Ok(Some(parse_m3u8_playlist(&text, Some(url))))
    }
    /// Python parity private subtitles playlist helper.
    pub async fn _get_subtitles_playlist(&self) -> Result<Option<M3u8Playlist>> {
        self.get_subtitles_playlist().await
    }
    /// Fetch and parse WebVTT subtitles.
    pub async fn get_subtitles(&self) -> Result<Option<WebVtt>> {
        let Some(playlist) = self.get_subtitles_playlist().await? else {
            return Ok(None);
        };
        let Some(url) = playlist.segments.first() else {
            return Ok(None);
        };
        let text = reqwest::get(url).await?.text().await?;
        Ok(Some(parse_webvtt(&text)))
    }
    /// Best downloadable video variant.
    pub fn best_variant(&self) -> Option<&MediaVariant> {
        self.0.best_variant()
    }

    fn hls_variant(&self) -> Option<&MediaVariant> {
        self.0.variants.iter().find(|variant| {
            variant.content_type.as_deref() == Some("application/x-mpegURL")
                || variant
                    .url
                    .as_deref()
                    .map(|url| url.contains(".m3u8"))
                    .unwrap_or(false)
        })
    }
}

/// Parse a master or media M3U8 playlist.
pub fn parse_m3u8_playlist(input: &str, base_url: Option<&str>) -> M3u8Playlist {
    let mut playlist = M3u8Playlist::default();
    let mut pending_stream_attrs = None;
    for line in input.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            pending_stream_attrs = Some(parse_m3u8_attrs(attrs));
            continue;
        }
        if let Some(attrs) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_m3u8_attrs(attrs);
            playlist.media.push(M3u8Media {
                kind: attr_value(&attrs, "TYPE"),
                group_id: attr_value(&attrs, "GROUP-ID"),
                name: attr_value(&attrs, "NAME"),
                language: attr_value(&attrs, "LANGUAGE"),
                uri: attr_value(&attrs, "URI").map(|uri| resolve_url(base_url, &uri)),
                attributes: attrs,
            });
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let uri = resolve_url(base_url, line);
        if let Some(attrs) = pending_stream_attrs.take() {
            playlist.streams.push(M3u8Stream {
                bandwidth: attr_value(&attrs, "BANDWIDTH").and_then(|v| v.parse().ok()),
                resolution: attr_value(&attrs, "RESOLUTION"),
                uri,
                attributes: attrs,
            });
        } else {
            playlist.segments.push(uri);
        }
    }
    playlist
}

/// Parse WebVTT subtitles.
pub fn parse_webvtt(input: &str) -> WebVtt {
    let mut cues = Vec::new();
    let normalized = input.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines = block
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>();
        if lines.is_empty() || lines[0].starts_with("WEBVTT") || lines[0].starts_with("NOTE") {
            continue;
        }
        let (identifier, timing_index) = if lines[0].contains("-->") {
            (None, 0)
        } else if lines.len() > 1 && lines[1].contains("-->") {
            (Some(lines[0].to_owned()), 1)
        } else {
            continue;
        };
        let mut timing = lines[timing_index].split("-->");
        let Some(start) = timing.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(end) = timing
            .next()
            .map(str::trim)
            .and_then(|s| s.split_whitespace().next())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let text = lines
            .iter()
            .skip(timing_index + 1)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        cues.push(WebVttCue {
            identifier,
            start: start.to_owned(),
            end: end.to_owned(),
            text,
        });
    }
    WebVtt { cues }
}

fn parse_m3u8_attrs(input: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut key = String::new();
    let mut value = String::new();
    let mut reading_key = true;
    let mut in_quotes = false;
    for ch in input.chars().chain([',']) {
        match ch {
            '=' if reading_key => reading_key = false,
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                if !key.trim().is_empty() {
                    attrs.push((
                        key.trim().to_owned(),
                        value.trim().trim_matches('"').to_owned(),
                    ));
                }
                key.clear();
                value.clear();
                reading_key = true;
            }
            _ if reading_key => key.push(ch),
            _ => value.push(ch),
        }
    }
    attrs
}

fn attr_value(attrs: &[(String, String)], key: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.clone())
}

fn resolve_url(base_url: Option<&str>, uri: &str) -> String {
    if Url::parse(uri).is_ok() {
        return uri.to_owned();
    }
    base_url
        .and_then(|base| Url::parse(base).ok())
        .and_then(|base| base.join(uri).ok())
        .map(|url| url.to_string())
        .unwrap_or_else(|| uri.to_owned())
}

pub(crate) fn media_from_tweet(tweet: &Value) -> Vec<Media> {
    tweet
        .pointer("/legacy/entities/media")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .cloned()
        .map(Media::from_value)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use httpmock::prelude::*;
    use serde_json::json;

    #[test]
    fn parses_master_playlist_and_subtitle_media() {
        let playlist = parse_m3u8_playlist(
            r#"#EXTM3U
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="English",LANGUAGE="en",URI="/subs/en.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=832000,RESOLUTION=640x360,SUBTITLES="subs"
/video/360.m3u8
"#,
            Some("https://video.twimg.com/amplify/master.m3u8"),
        );

        assert_eq!(playlist.media.len(), 1);
        assert_eq!(
            playlist.media[0].uri.as_deref(),
            Some("https://video.twimg.com/subs/en.m3u8")
        );
        assert_eq!(playlist.streams[0].bandwidth, Some(832000));
        assert_eq!(
            playlist.streams[0].uri,
            "https://video.twimg.com/video/360.m3u8"
        );
    }

    #[test]
    fn parses_subtitle_playlist_segments() {
        let playlist = parse_m3u8_playlist(
            r#"#EXTM3U
#EXT-X-TARGETDURATION:4
#EXTINF:4.000,
fileSequence0.webvtt
#EXT-X-ENDLIST
"#,
            Some("https://video.twimg.com/subs/en.m3u8"),
        );

        assert_eq!(
            playlist.segments,
            vec!["https://video.twimg.com/subs/fileSequence0.webvtt"]
        );
    }

    #[test]
    fn parses_webvtt_cues() {
        let vtt = parse_webvtt(
            r#"WEBVTT

cue-1
00:00:00.000 --> 00:00:01.500 align:start
hello
world

00:00:02.000 --> 00:00:03.000
bye
"#,
        );

        assert_eq!(vtt.cues.len(), 2);
        assert_eq!(vtt.cues[0].identifier.as_deref(), Some("cue-1"));
        assert_eq!(vtt.cues[0].end, "00:00:01.500");
        assert_eq!(vtt.cues[0].text, "hello\nworld");
    }

    #[test]
    fn selects_highest_bitrate_mp4_variant_for_video() {
        let media = Media::from_value(json!({
            "id_str": "1",
            "type": "video",
            "media_url_https": "https://pbs.twimg.com/media/fallback.jpg",
            "video_info": {
                "variants": [
                    {"content_type": "application/x-mpegURL", "url": "https://video.twimg.com/master.m3u8"},
                    {"content_type": "video/mp4", "bitrate": 256000, "url": "https://video.twimg.com/low.mp4"},
                    {"content_type": "video/mp4", "bitrate": 2176000, "url": "https://video.twimg.com/high.mp4"},
                    {"content_type": "video/mp4", "bitrate": 832000, "url": "https://video.twimg.com/mid.mp4"}
                ]
            }
        }));

        assert_eq!(
            media
                .best_variant()
                .and_then(|variant| variant.url.as_deref()),
            Some("https://video.twimg.com/high.mp4")
        );
        assert_eq!(media.best_url(), Some("https://video.twimg.com/high.mp4"));
    }

    #[test]
    fn selects_mp4_variant_for_animated_gif_without_bitrate() {
        let media = Media::from_value(json!({
            "id_str": "1",
            "type": "animated_gif",
            "media_url_https": "https://pbs.twimg.com/tweet_video_thumb/a.jpg",
            "video_info": {
                "variants": [
                    {"content_type": "video/mp4", "url": "https://video.twimg.com/tweet_video/a.mp4"}
                ]
            }
        }));

        assert_eq!(
            AnimatedGif(media.clone())
                .best_variant()
                .and_then(|variant| variant.url.as_deref()),
            Some("https://video.twimg.com/tweet_video/a.mp4")
        );
        assert_eq!(
            media.best_url(),
            Some("https://video.twimg.com/tweet_video/a.mp4")
        );
    }

    #[tokio::test]
    async fn download_uses_best_video_variant() {
        let server = MockServer::start();
        let fallback = server.mock(|when, then| {
            when.method(GET).path("/fallback.jpg");
            then.status(200).body("fallback");
        });
        let best = server.mock(|when, then| {
            when.method(GET).path("/high.mp4");
            then.status(200).body("best");
        });
        let media = Media::from_value(json!({
            "type": "video",
            "media_url_https": format!("{}/fallback.jpg", server.base_url()),
            "video_info": {
                "variants": [
                    {"content_type": "video/mp4", "bitrate": 256000, "url": format!("{}/low.mp4", server.base_url())},
                    {"content_type": "video/mp4", "bitrate": 2176000, "url": format!("{}/high.mp4", server.base_url())}
                ]
            }
        }));

        assert_eq!(media.download().await.unwrap(), Bytes::from_static(b"best"));
        best.assert();
        fallback.assert_hits(0);
    }

    #[test]
    fn parses_m3u8_subtitle_tracks_and_webvtt_text() {
        let master = parse_m3u8_playlist(
            r#"#EXTM3U
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="English",LANGUAGE="en",URI="en/subs.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=2176000,RESOLUTION=1280x720,SUBTITLES="subs"
video/720.m3u8
"#,
            Some("https://video.twimg.com/ext_tw_video/master.m3u8"),
        );
        assert_eq!(master.media[0].kind.as_deref(), Some("SUBTITLES"));
        assert_eq!(master.media[0].language.as_deref(), Some("en"));
        assert_eq!(
            master.media[0].uri.as_deref(),
            Some("https://video.twimg.com/ext_tw_video/en/subs.m3u8")
        );

        let subtitles = parse_m3u8_playlist(
            "#EXTM3U\n#EXTINF:2.000,\nseg-1.vtt\n",
            master.media[0].uri.as_deref(),
        );
        assert_eq!(
            subtitles.segments,
            vec!["https://video.twimg.com/ext_tw_video/en/seg-1.vtt"]
        );

        let vtt = parse_webvtt("WEBVTT\n\n00:00:00.000 --> 00:00:01.000\ncaption");
        assert_eq!(vtt.cues[0].text, "caption");
    }
}
