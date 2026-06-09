//! X-Client-Transaction-Id generator.
//!
//! Python twikit derives this header from X home-page data and a short SVG
//! animation. The Rust port keeps a deterministic fallback for clients that
//! have not initialized page data yet, and implements the Python-compatible
//! byte assembly path when key and animation data are available.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rand::RngCore;
use regex::Regex;
use reqwest::header::HeaderMap;
use sha2::{Digest, Sha256};

use crate::constants;
use crate::error::{Error, Result};

const ADDITIONAL_RANDOM_NUMBER: u8 = 3;
const DEFAULT_KEYWORD: &str = "obfiowerehiring";
const EPOCH_SECONDS: i64 = 1_682_924_400;

/// Cubic bezier helper.
#[derive(Debug, Clone)]
pub struct Cubic {
    /// Curve control points.
    pub curves: Vec<f64>,
}

impl Cubic {
    /// Create cubic helper.
    pub fn new(curves: Vec<f64>) -> Self {
        Self { curves }
    }

    /// Get cubic value.
    pub fn get_value(&self, time: f64) -> f64 {
        if self.curves.len() < 4 {
            return time;
        }

        let mut start_gradient = 0.0;
        let mut end_gradient = 0.0;
        let mut start = 0.0;
        let mut mid = 0.0;
        let mut end = 1.0;

        if time <= 0.0 {
            if self.curves[0] > 0.0 {
                start_gradient = self.curves[1] / self.curves[0];
            } else if self.curves[1] == 0.0 && self.curves[2] > 0.0 {
                start_gradient = self.curves[3] / self.curves[2];
            }
            return start_gradient * time;
        }

        if time >= 1.0 {
            if self.curves[2] < 1.0 {
                end_gradient = (self.curves[3] - 1.0) / (self.curves[2] - 1.0);
            } else if self.curves[2] == 1.0 && self.curves[0] < 1.0 {
                end_gradient = (self.curves[1] - 1.0) / (self.curves[0] - 1.0);
            }
            return 1.0 + end_gradient * (time - 1.0);
        }

        while start < end {
            mid = (start + end) / 2.0;
            let x_est = Self::calculate(self.curves[0], self.curves[2], mid);
            if (time - x_est).abs() < 0.00001 {
                return Self::calculate(self.curves[1], self.curves[3], mid);
            }
            if x_est < time {
                start = mid;
            } else {
                end = mid;
            }
        }
        Self::calculate(self.curves[1], self.curves[3], mid)
    }

    /// Calculate bezier value.
    pub fn calculate(a: f64, b: f64, m: f64) -> f64 {
        3.0 * a * (1.0 - m) * (1.0 - m) * m + 3.0 * b * (1.0 - m) * m * m + m * m * m
    }
}

/// Transaction id generator.
#[derive(Debug, Clone)]
pub struct ClientTransaction {
    seed: [u8; 32],
    key: Option<String>,
    key_bytes: Vec<u8>,
    animation_key: Option<String>,
    row_index: Option<usize>,
    key_byte_indices: Vec<usize>,
    frames: Vec<Vec<i64>>,
    initialized: bool,
}

impl Default for ClientTransaction {
    fn default() -> Self {
        let mut seed = [0; 32];
        rand::thread_rng().fill_bytes(&mut seed);
        Self {
            seed,
            key: None,
            key_bytes: Vec::new(),
            animation_key: None,
            row_index: None,
            key_byte_indices: Vec::new(),
            frames: Vec::new(),
            initialized: false,
        }
    }
}

impl ClientTransaction {
    /// Create a fresh generator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach parsed home-page transaction data.
    pub fn with_transaction_data(
        mut self,
        key: impl Into<String>,
        row_index: usize,
        key_byte_indices: Vec<usize>,
        frames: Vec<Vec<i64>>,
    ) -> Self {
        let key = key.into();
        let key_bytes = self.get_key_bytes(&key);
        let animation_key = if frames.is_empty() {
            None
        } else {
            Some(self.get_animation_key_from(&key_bytes, row_index, &key_byte_indices, &frames))
        };
        self.key = Some(key);
        self.key_bytes = key_bytes;
        self.animation_key = animation_key;
        self.row_index = Some(row_index);
        self.key_byte_indices = key_byte_indices;
        self.frames = frames;
        self.initialized = self.key.is_some() && self.animation_key.is_some();
        self
    }

    /// Generate an `X-Client-Transaction-Id` value.
    pub fn generate(&self, method: &str, path: &str) -> String {
        if self.key.is_some() && self.animation_key.is_some() {
            return self.generate_transaction_id(method, path);
        }

        let mut hasher = Sha256::new();
        hasher.update(self.seed);
        hasher.update(method.to_ascii_uppercase());
        hasher.update(b":");
        hasher.update(path.as_bytes());
        let digest = hasher.finalize();
        URL_SAFE_NO_PAD.encode(digest)
    }

    /// Initialize transaction data from the X home page.
    pub async fn init(&mut self, http: &reqwest::Client, headers: HeaderMap) -> Result<()> {
        self.init_with_home_url(http, headers, &format!("https://{}", constants::DOMAIN))
            .await
    }

    /// Initialize transaction data from a custom home URL.
    pub async fn init_with_home_url(
        &mut self,
        http: &reqwest::Client,
        headers: HeaderMap,
        home_url: &str,
    ) -> Result<()> {
        if self.initialized {
            return Ok(());
        }

        let home = fetch_home_page(http, headers.clone(), home_url).await?;
        let key = parse_key(&home).ok_or(Error::Missing("twitter-site-verification"))?;
        let (row_index, key_byte_indices) = fetch_indices(http, &headers, &home).await?;
        let frames = parse_svg_frames(&home);
        if frames.is_empty() {
            return Err(Error::Missing("loading-x-anim frames"));
        }

        let data =
            std::mem::take(self).with_transaction_data(key, row_index, key_byte_indices, frames);
        *self = data;
        Ok(())
    }

    /// Whether home-page transaction data has been loaded.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Python parity get indices.
    pub async fn get_indices(&self) -> (usize, Vec<usize>) {
        (
            self.row_index.unwrap_or_default(),
            self.key_byte_indices.clone(),
        )
    }

    /// Python parity validate response.
    pub fn validate_response<T>(&self, response: T) -> T {
        response
    }

    /// Python parity key.
    pub fn get_key(&self) -> Option<String> {
        self.key.clone()
    }

    /// Python parity key bytes.
    pub fn get_key_bytes(&self, key: &str) -> Vec<u8> {
        STANDARD.decode(key).unwrap_or_default()
    }

    /// Python parity frames.
    pub fn get_frames(&self) -> Vec<String> {
        self.frames
            .iter()
            .map(|frame| {
                frame
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    /// Python parity 2D array.
    pub fn get_2d_array(&self, key_bytes: &[u8]) -> Vec<Vec<i64>> {
        if self.frames.is_empty() || key_bytes.len() <= 5 {
            return Vec::new();
        }
        let frame_index = usize::from(key_bytes[5] % 4);
        self.frames
            .get(frame_index)
            .cloned()
            .map(|frame| vec![frame])
            .unwrap_or_default()
    }

    /// Python parity solve.
    pub fn solve(&self, value: f64, min_val: f64, max_val: f64, rounding: bool) -> f64 {
        let result = value * (max_val - min_val) / 255.0 + min_val;
        if rounding {
            result.floor()
        } else {
            (result * 100.0).round() / 100.0
        }
    }

    /// Python parity animate.
    pub fn animate(&self, frames: &[i64], target_time: f64) -> String {
        if frames.len() < 11 {
            return String::new();
        }

        let from_color = [frames[0] as f64, frames[1] as f64, frames[2] as f64, 1.0];
        let to_color = [frames[3] as f64, frames[4] as f64, frames[5] as f64, 1.0];
        let from_rotation = [0.0];
        let to_rotation = [self.solve(frames[6] as f64, 60.0, 360.0, true)];
        let curves = frames[7..]
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let min_val = if index % 2 == 1 { -1.0 } else { 0.0 };
                self.solve(*value as f64, min_val, 1.0, false)
            })
            .collect::<Vec<_>>();

        let val = Cubic::new(curves).get_value(target_time);
        let color = interpolate(&from_color, &to_color, val);
        let rotation = interpolate(&from_rotation, &to_rotation, val);
        let matrix = convert_rotation_to_matrix(rotation[0]);

        let mut parts = color[..3]
            .iter()
            .map(|value| format!("{:x}", value.max(0.0).round() as i64))
            .collect::<Vec<_>>();
        for value in matrix {
            let rounded = (value * 100.0).round() / 100.0;
            let hex = float_to_hex(rounded.abs());
            if let Some(stripped) = hex.strip_prefix('.') {
                parts.push(format!("0.{stripped}"));
            } else if hex.is_empty() {
                parts.push("0".to_owned());
            } else {
                parts.push(hex.to_ascii_lowercase());
            }
        }
        parts.extend(["0".to_owned(), "0".to_owned()]);
        parts.join("").replace(['.', '-'], "")
    }

    /// Python parity animation key.
    pub fn get_animation_key(&self, key_bytes: &[u8]) -> String {
        match (self.row_index, self.key_byte_indices.as_slice()) {
            (Some(row_index), indices) if !indices.is_empty() && !self.frames.is_empty() => {
                self.get_animation_key_from(key_bytes, row_index, indices, &self.frames)
            }
            _ => String::new(),
        }
    }

    /// Python-compatible transaction id with explicit timestamp and random byte.
    pub fn generate_transaction_id_with(
        &self,
        method: &str,
        path: &str,
        key: &str,
        animation_key: &str,
        time_now: i64,
        random_num: u8,
    ) -> String {
        let key_bytes = self.get_key_bytes(key);
        let time_now_bytes = (0..4)
            .map(|i| ((time_now >> (i * 8)) & 0xff) as u8)
            .collect::<Vec<_>>();
        let hash = Sha256::digest(format!(
            "{method}!{path}!{time_now}{DEFAULT_KEYWORD}{animation_key}"
        ));
        let bytes = key_bytes
            .into_iter()
            .chain(time_now_bytes)
            .chain(hash[..16].iter().copied())
            .chain([ADDITIONAL_RANDOM_NUMBER])
            .collect::<Vec<_>>();
        let out = std::iter::once(random_num)
            .chain(bytes.into_iter().map(|item| item ^ random_num))
            .collect::<Vec<_>>();
        STANDARD.encode(out).trim_end_matches('=').to_owned()
    }

    /// Python parity transaction id.
    pub fn generate_transaction_id(&self, method: &str, path: &str) -> String {
        let Some(key) = self.key.as_deref() else {
            return self.generate(method, path);
        };
        let animation_key = self
            .animation_key
            .clone()
            .unwrap_or_else(|| self.get_animation_key(&self.key_bytes));
        if animation_key.is_empty() {
            return self.generate(method, path);
        }
        let time_now = unix_time_seconds() - EPOCH_SECONDS;
        let mut random = [0; 1];
        rand::thread_rng().fill_bytes(&mut random);
        self.generate_transaction_id_with(method, path, key, &animation_key, time_now, random[0])
    }

    fn get_animation_key_from(
        &self,
        key_bytes: &[u8],
        row_index: usize,
        key_byte_indices: &[usize],
        frames: &[Vec<i64>],
    ) -> String {
        if key_bytes.is_empty() || frames.is_empty() {
            return String::new();
        }
        let row_index = key_bytes
            .get(row_index)
            .map(|value| usize::from(value % 16))
            .unwrap_or_default();
        let frame_time = key_byte_indices
            .iter()
            .filter_map(|index| key_bytes.get(*index))
            .fold(1_u64, |acc, value| acc * u64::from(value % 16));
        let target_time = frame_time as f64 / 4096.0;
        frames
            .get(row_index)
            .map(|frame| self.animate(frame, target_time))
            .unwrap_or_default()
    }
}

fn interpolate<const N: usize>(from: &[f64; N], to: &[f64; N], f: f64) -> [f64; N] {
    std::array::from_fn(|index| from[index] * (1.0 - f) + to[index] * f)
}

fn convert_rotation_to_matrix(rotation: f64) -> [f64; 4] {
    let radians = rotation.to_radians();
    [radians.cos(), -radians.sin(), radians.sin(), radians.cos()]
}

fn float_to_hex(value: f64) -> String {
    if value == 0.0 {
        return String::new();
    }

    let mut result = Vec::new();
    let mut quotient = value.trunc() as i64;
    let mut fraction = value - quotient as f64;

    while quotient > 0 {
        let next = quotient / 16;
        let remainder = quotient - next * 16;
        result.insert(0, hex_digit(remainder as u8));
        quotient = next;
    }

    if fraction == 0.0 {
        return result.into_iter().collect();
    }

    result.push('.');
    let mut guard = 0;
    while fraction > 0.0 && guard < 16 {
        fraction *= 16.0;
        let integer = fraction.trunc();
        fraction -= integer;
        result.push(hex_digit(integer as u8));
        guard += 1;
    }
    result.into_iter().collect()
}

fn hex_digit(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        _ => (b'A' + (value - 10)) as char,
    }
}

fn unix_time_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

async fn fetch_home_page(
    http: &reqwest::Client,
    headers: HeaderMap,
    home_url: &str,
) -> Result<String> {
    let mut response = http.get(home_url).headers(headers.clone()).send().await?;
    let mut text = response.text().await?;

    if let Some(migration_url) = find_migration_url(&text) {
        response = http
            .get(migration_url)
            .headers(headers.clone())
            .send()
            .await?;
        text = response.text().await?;
    }

    if let Some(form) = parse_migration_form(&text) {
        response = http
            .request(form.method, form.action)
            .headers(headers)
            .form(&form.payload)
            .send()
            .await?;
        text = response.text().await?;
    }

    Ok(text)
}

async fn fetch_indices(
    http: &reqwest::Client,
    headers: &HeaderMap,
    home: &str,
) -> Result<(usize, Vec<usize>)> {
    let script_url = parse_ondemand_script_url(home).ok_or(Error::Missing("ondemand.s js"))?;
    let js = http
        .get(script_url)
        .headers(headers.clone())
        .send()
        .await?
        .text()
        .await?;
    parse_key_byte_indices(&js).ok_or(Error::Missing("KEY_BYTE indices"))
}

/// Parse the site verification key used by X transaction ids.
pub fn parse_key(html: &str) -> Option<String> {
    let re = Regex::new(
        r#"<meta[^>]+name=["']twitter-site-verification["'][^>]+content=["']([^"']+)["']"#,
    )
    .expect("valid regex");
    re.captures(html)
        .and_then(|captures| captures.get(1))
        .map(|m| html_unescape(m.as_str()))
        .or_else(|| {
            let re = Regex::new(
                r#"<meta[^>]+content=["']([^"']+)["'][^>]+name=["']twitter-site-verification["']"#,
            )
            .expect("valid regex");
            re.captures(html)
                .and_then(|captures| captures.get(1))
                .map(|m| html_unescape(m.as_str()))
        })
}

/// Parse the current ondemand transaction script URL from home HTML.
pub fn parse_ondemand_script_url(html: &str) -> Option<String> {
    let re = Regex::new(r#"['"]ondemand\.s['"]\s*:\s*['"]([\w-]+)['"]"#).expect("valid regex");
    re.captures(html)
        .and_then(|captures| captures.get(1))
        .map(|m| {
            format!(
                "https://abs.twimg.com/responsive-web/client-web/ondemand.s.{}a.js",
                m.as_str()
            )
        })
}

/// Parse Python-compatible key byte indices from ondemand JS.
pub fn parse_key_byte_indices(js: &str) -> Option<(usize, Vec<usize>)> {
    let re = Regex::new(r#"\(\w{1}\[(\d{1,2})\],\s*16\)"#).expect("valid regex");
    let indices = re
        .captures_iter(js)
        .filter_map(|captures| captures.get(1)?.as_str().parse::<usize>().ok())
        .collect::<Vec<_>>();
    let (row, rest) = indices.split_first()?;
    if rest.is_empty() {
        return None;
    }
    Some((*row, rest.to_vec()))
}

/// Parse SVG animation frame rows from home HTML.
pub fn parse_svg_frames(html: &str) -> Vec<Vec<i64>> {
    let frame_re = Regex::new(r#"(?s)<[^>]+id=["']loading-x-anim[^"']*["'][^>]*>(.*?)</svg>"#)
        .expect("valid regex");
    let path_re = Regex::new(r#"<path[^>]+d=["']([^"']+)["']"#).expect("valid regex");
    let number_re = Regex::new(r#"\d+"#).expect("valid regex");

    frame_re
        .captures_iter(html)
        .flat_map(|frame| path_re.captures_iter(frame.get(1).map(|m| m.as_str()).unwrap_or("")))
        .flat_map(|path| {
            let data = path.get(1).map(|m| m.as_str()).unwrap_or("");
            data.split('C')
                .skip(1)
                .map(|part| {
                    number_re
                        .find_iter(part)
                        .filter_map(|m| m.as_str().parse::<i64>().ok())
                        .collect::<Vec<_>>()
                })
                .filter(|row| row.len() >= 11)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn find_migration_url(html: &str) -> Option<String> {
    let re = Regex::new(
        r#"https?://(?:www\.)?(?:twitter|x)\.com(?:/x)?/migrate[^\s"'<>]*tok=[a-zA-Z0-9%\-_]+"#,
    )
    .expect("valid regex");
    re.find(html).map(|m| html_unescape(m.as_str()))
}

struct MigrationForm {
    method: reqwest::Method,
    action: String,
    payload: Vec<(String, String)>,
}

fn parse_migration_form(html: &str) -> Option<MigrationForm> {
    let form_re = Regex::new(r#"(?is)<form[^>]*(?:name=["']f["']|action=["']https://x\.com/x/migrate["'])[^>]*>(.*?)</form>"#)
        .expect("valid regex");
    let open_re = Regex::new(r#"(?is)<form[^>]*>"#).expect("valid regex");
    let attr_re =
        Regex::new(r#"(?i)([a-z_:][-a-z0-9_:.]*)=["']([^"']*)["']"#).expect("valid regex");
    let input_re = Regex::new(r#"(?is)<input[^>]*>"#).expect("valid regex");
    let full = form_re.find(html)?;
    let body = form_re
        .captures(full.as_str())
        .and_then(|captures| captures.get(1))
        .map(|m| m.as_str())
        .unwrap_or("");
    let open = open_re
        .find(full.as_str())
        .map(|m| m.as_str())
        .unwrap_or("");
    let mut action = "https://x.com/x/migrate".to_owned();
    let mut method = reqwest::Method::POST;
    for attr in attr_re.captures_iter(open) {
        match attr
            .get(1)
            .map(|m| m.as_str().to_ascii_lowercase())
            .as_deref()
        {
            Some("action") => action = html_unescape(attr.get(2)?.as_str()),
            Some("method") => {
                method = attr
                    .get(2)
                    .and_then(|m| reqwest::Method::from_bytes(m.as_str().as_bytes()).ok())
                    .unwrap_or(reqwest::Method::POST);
            }
            _ => {}
        }
    }
    if !action.contains("mx=2") {
        action.push_str(if action.contains('?') {
            "&mx=2"
        } else {
            "/?mx=2"
        });
    }
    let payload = input_re
        .find_iter(body)
        .filter_map(|input| {
            let mut name = None;
            let mut value = String::new();
            for attr in attr_re.captures_iter(input.as_str()) {
                match attr
                    .get(1)
                    .map(|m| m.as_str().to_ascii_lowercase())
                    .as_deref()
                {
                    Some("name") => name = attr.get(2).map(|m| html_unescape(m.as_str())),
                    Some("value") => value = attr.get(2).map(|m| html_unescape(m.as_str()))?,
                    _ => {}
                }
            }
            name.map(|name| (name, value))
        })
        .collect();
    Some(MigrationForm {
        method,
        action,
        payload,
    })
}

fn html_unescape(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_matches_linear_curve() {
        let cubic = Cubic::new(vec![0.0, 0.0, 1.0, 1.0]);
        assert!((cubic.get_value(0.5) - 0.5).abs() < 0.0001);
    }

    #[test]
    fn transaction_id_with_explicit_inputs_is_stable() {
        let tx = ClientTransaction::new();
        let id = tx.generate_transaction_id_with(
            "POST",
            "/i/api/graphql/test/CreateTweet",
            "AQIDBAUGBwgJCgsMDQ4PEA==",
            "abcdef012345",
            12345,
            7,
        );
        assert_eq!(id, "BwYFBAMCAQAPDg0MCwoJCBc+NwcHHlTZSTns9DLpl81LUQMXCgQ");
    }

    #[test]
    fn animation_key_is_non_empty_for_valid_frame() {
        let tx = ClientTransaction::new();
        let frame = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        assert!(!tx.animate(&frame, 0.5).is_empty());
    }

    #[test]
    fn parses_home_html_transaction_fixtures() {
        let html = r#"
            <html><head>
              <meta name="twitter-site-verification" content="AQIDBAUGBwgJCgsMDQ4PEA==">
              <script>self.webpackChunk=["ondemand.s":"abc123"];</script>
            </head><body>
              <svg id="loading-x-anim-0"><g><path d="M0 0 C1 2 3 4 5 6 7 8 9 10 11 C12 13 14 15 16 17 18 19 20 21 22"/></g></svg>
              <svg id="loading-x-anim-1"><g><path d="M0 0 C23 24 25 26 27 28 29 30 31 32 33"/></g></svg>
              <svg id="loading-x-anim-2"><g><path d="M0 0 C34 35 36 37 38 39 40 41 42 43 44"/></g></svg>
              <svg id="loading-x-anim-3"><g><path d="M0 0 C45 46 47 48 49 50 51 52 53 54 55"/></g></svg>
            </body></html>
        "#;
        let js = "function f(a){return (a[2],16),(a[12],16),(a[14],16),(a[7],16)}";

        assert_eq!(parse_key(html).as_deref(), Some("AQIDBAUGBwgJCgsMDQ4PEA=="));
        assert_eq!(
            parse_ondemand_script_url(html).as_deref(),
            Some("https://abs.twimg.com/responsive-web/client-web/ondemand.s.abc123a.js")
        );
        assert_eq!(parse_key_byte_indices(js), Some((2, vec![12, 14, 7])));
        let frames = parse_svg_frames(html);
        assert_eq!(frames.len(), 5);
        assert_eq!(frames[0], vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    }
}
