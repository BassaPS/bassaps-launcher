//! BASSAPS announcements & HoYoLAB official HSR news client with strict URL, MIME, and size boundaries.

use crate::security::link_policy::{
    open_validated_url, validate_news_article_url, validate_news_image_url,
};
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::RwLock;

pub const DEFAULT_BASSAPS_NEWS_URL: &str = "https://register.bassaps.com/api/launcher/news";
pub const HOYOLAB_HSR_NEWS_BASE_URL: &str =
    "https://bbs-api-os.hoyolab.com/community/post/wapi/getNewsList?gids=6";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_NEWS_JSON_BYTES: usize = 1024 * 1024; // 1 MiB
const MAX_IMAGE_BYTES: usize = 3 * 1024 * 1024; // 3 MiB
const MAX_ITEMS: usize = 30;
const MAX_IMAGE_CACHE_ENTRIES: usize = 60;
const MAX_FUTURE_SKEW_SECS: i64 = 60;

#[derive(Debug, Error)]
pub enum NewsError {
    #[error("unsupported news source: {0}")]
    UnsupportedSource(String),
    #[error("http request failed: {0}")]
    Http(String),
    #[error("unexpected status code: {0}")]
    HttpStatus(u16),
    #[error("response exceeded maximum size")]
    TooLarge,
    #[error("invalid news payload: {0}")]
    InvalidPayload(String),
    #[error("article not found in validated registry")]
    ArticleNotFound,
    #[error("unsupported image format")]
    UnsupportedImage,
    #[error("link policy error: {0}")]
    LinkPolicy(#[from] crate::security::link_policy::LinkPolicyError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsArticle {
    pub id: String,
    pub source: String,
    pub title: String,
    pub intro: String,
    pub has_image: bool,
    pub time: String,
    pub timestamp: i64,
    pub kind: String,
    pub pinned: bool,
}

#[derive(Debug, Clone)]
struct ValidatedEntry {
    article_url: String,
    image_url: Option<String>,
}

#[derive(Default)]
pub struct NewsRegistry {
    entries: RwLock<HashMap<(String, String), ValidatedEntry>>,
    image_cache: RwLock<HashMap<(String, String), String>>,
}

#[derive(Debug, Deserialize)]
struct RawBassapsNewsItem {
    id: String,
    title: String,
    #[serde(default)]
    intro: String,
    #[serde(default)]
    image: String,
    url: String,
    #[serde(default)]
    time: String,
    #[serde(default)]
    timestamp: i64,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    pinned: bool,
}

#[derive(Debug, Deserialize)]
struct HoyoLabEnvelope {
    retcode: i64,
    data: Option<HoyoLabListData>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabListData {
    #[serde(default)]
    list: Vec<HoyoLabEntry>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabEntry {
    post: HoyoLabPost,
    #[serde(default)]
    image_list: Vec<HoyoLabImage>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabPost {
    post_id: String,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    cover: String,
}

#[derive(Debug, Deserialize)]
struct HoyoLabImage {
    #[serde(default)]
    url: String,
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let cleaned = input.trim();
    if cleaned.chars().count() <= max_chars {
        cleaned.to_string()
    } else {
        let mut s: String = cleaned.chars().take(max_chars).collect();
        s.push('…');
        s
    }
}

fn format_unix_date(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn sniff_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.len() >= 3 && bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

fn build_http_client() -> Result<reqwest::Client, NewsError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .user_agent("BASSAPS-Launcher/1.0")
        .build()
        .map_err(|e| NewsError::Http(e.to_string()))
}

async fn fetch_bounded_bytes(
    url: &str,
    max_bytes: usize,
    extra_headers: &[(&str, &str)],
) -> Result<Vec<u8>, NewsError> {
    let client = build_http_client()?;
    let mut req = client.get(url).header("Cache-Control", "no-store");
    for (k, v) in extra_headers {
        req = req.header(*k, *v);
    }
    let resp = req.send().await.map_err(|e| NewsError::Http(e.to_string()))?;

    let status = resp.status().as_u16();
    if status != 200 {
        return Err(NewsError::HttpStatus(status));
    }
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err(NewsError::TooLarge);
        }
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| NewsError::Http(e.to_string()))?;
    if bytes.len() > max_bytes {
        return Err(NewsError::TooLarge);
    }
    Ok(bytes.to_vec())
}

impl NewsRegistry {
    pub async fn fetch_news(&self, source: &str, lang: &str) -> Result<Vec<NewsArticle>, NewsError> {
        match source {
            "bassaps" => self.fetch_bassaps_news_from_url(DEFAULT_BASSAPS_NEWS_URL).await,
            "official" => self.fetch_hoyolab_official_news(lang).await,
            other => Err(NewsError::UnsupportedSource(other.to_string())),
        }
    }

    pub async fn fetch_bassaps_news_from_url(&self, url: &str) -> Result<Vec<NewsArticle>, NewsError> {
        let bytes = fetch_bounded_bytes(url, MAX_NEWS_JSON_BYTES, &[]).await?;
        let raw_items: Vec<RawBassapsNewsItem> = serde_json::from_slice(&bytes)
            .map_err(|e| NewsError::InvalidPayload(e.to_string()))?;

        let now_secs = Utc::now().timestamp();
        let mut articles = Vec::new();
        let mut validated_map = HashMap::new();

        for item in raw_items.into_iter().take(MAX_ITEMS) {
            if item.id.trim().is_empty() || item.title.trim().is_empty() {
                continue;
            }
            if item.timestamp > now_secs + MAX_FUTURE_SKEW_SECS {
                continue;
            }
            let Ok(article_url) = validate_news_article_url("bassaps", &item.url) else {
                continue;
            };
            let image_url = if item.image.trim().is_empty() {
                None
            } else {
                validate_news_image_url("bassaps", &item.image).ok()
            };

            let id = truncate_chars(&item.id, 128);
            validated_map.insert(
                ("bassaps".to_string(), id.clone()),
                ValidatedEntry {
                    article_url,
                    image_url: image_url.clone(),
                },
            );
            articles.push(NewsArticle {
                id,
                source: "bassaps".to_string(),
                title: truncate_chars(&item.title, 200),
                intro: truncate_chars(&item.intro, 600),
                has_image: image_url.is_some(),
                time: truncate_chars(&item.time, 32),
                timestamp: item.timestamp,
                kind: if item.kind.is_empty() {
                    "notice".to_string()
                } else {
                    truncate_chars(&item.kind, 32)
                },
                pinned: item.pinned,
            });
        }

        let mut guard = self.entries.write().await;
        guard.retain(|(src, _), _| src != "bassaps");
        guard.extend(validated_map);
        Ok(articles)
    }

    async fn fetch_hoyolab_official_news(&self, lang: &str) -> Result<Vec<NewsArticle>, NewsError> {
        let rpc_lang = match lang {
            "en" => "en-us",
            _ => "ja-jp",
        };
        let urls = [
            (format!("{HOYOLAB_HSR_NEWS_BASE_URL}&page_size=10&type=1"), "notice"),
            (format!("{HOYOLAB_HSR_NEWS_BASE_URL}&page_size=8&type=2"), "event"),
            (format!("{HOYOLAB_HSR_NEWS_BASE_URL}&page_size=10&type=3"), "info"),
        ];

        let (r1, r2, r3) = tokio::join!(
            self.fetch_hoyolab_category(&urls[0].0, urls[0].1, rpc_lang),
            self.fetch_hoyolab_category(&urls[1].0, urls[1].1, rpc_lang),
            self.fetch_hoyolab_category(&urls[2].0, urls[2].1, rpc_lang),
        );

        let mut combined_articles = Vec::new();
        let mut combined_entries = HashMap::new();
        let mut seen_ids = HashSet::new();
        let mut last_err: Option<NewsError> = None;

        for result in [r1, r2, r3] {
            match result {
                Ok((arts, entries)) => {
                    for art in arts {
                        if seen_ids.insert(art.id.clone()) {
                            let key = ("official".to_string(), art.id.clone());
                            if let Some(entry) = entries.get(&key) {
                                combined_entries.insert(key, entry.clone());
                            }
                            combined_articles.push(art);
                        }
                    }
                }
                Err(err) => last_err = Some(err),
            }
        }

        if combined_articles.is_empty() {
            if let Some(err) = last_err {
                return Err(err);
            }
        }

        combined_articles.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
        combined_articles.truncate(MAX_ITEMS);

        let mut guard = self.entries.write().await;
        guard.retain(|(src, _), _| src != "official");
        guard.extend(combined_entries);
        Ok(combined_articles)
    }

    async fn fetch_hoyolab_category(
        &self,
        url: &str,
        kind: &str,
        rpc_lang: &str,
    ) -> Result<(Vec<NewsArticle>, HashMap<(String, String), ValidatedEntry>), NewsError> {
        let headers = [
            ("x-rpc-language", rpc_lang),
            ("x-rpc-client_type", "4"),
            ("Origin", "https://www.hoyolab.com"),
            ("Referer", "https://www.hoyolab.com/"),
        ];
        let bytes = fetch_bounded_bytes(url, MAX_NEWS_JSON_BYTES, &headers).await?;
        let envelope: HoyoLabEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| NewsError::InvalidPayload(e.to_string()))?;
        if envelope.retcode != 0 {
            return Err(NewsError::InvalidPayload(format!(
                "hoyolab retcode {}",
                envelope.retcode
            )));
        }
        let list = envelope.data.map(|d| d.list).unwrap_or_default();

        let mut articles = Vec::new();
        let mut validated_map = HashMap::new();

        for entry in list {
            let post_id = entry.post.post_id.trim();
            if post_id.is_empty()
                || post_id.len() > 32
                || !post_id.chars().all(|c| c.is_ascii_digit())
            {
                continue;
            }
            if entry.post.subject.trim().is_empty() {
                continue;
            }
            let raw_article_url = format!("https://www.hoyolab.com/article/{post_id}");
            let Ok(article_url) = validate_news_article_url("official", &raw_article_url) else {
                continue;
            };

            let raw_img = entry
                .image_list
                .first()
                .map(|i| i.url.as_str())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    if !entry.post.cover.trim().is_empty() {
                        Some(entry.post.cover.as_str())
                    } else {
                        None
                    }
                });
            let image_url = raw_img.and_then(|u| validate_news_image_url("official", u).ok());

            let id = post_id.to_string();
            validated_map.insert(
                ("official".to_string(), id.clone()),
                ValidatedEntry {
                    article_url,
                    image_url: image_url.clone(),
                },
            );
            articles.push(NewsArticle {
                id,
                source: "official".to_string(),
                title: truncate_chars(&entry.post.subject, 200),
                intro: String::new(),
                has_image: image_url.is_some(),
                time: format_unix_date(entry.post.created_at),
                timestamp: entry.post.created_at,
                kind: kind.to_string(),
                pinned: false,
            });
        }

        Ok((articles, validated_map))
    }

    pub async fn get_article_image(
        &self,
        source: &str,
        article_id: &str,
    ) -> Result<Option<String>, NewsError> {
        let key = (source.to_string(), article_id.to_string());
        if let Some(cached) = self.image_cache.read().await.get(&key) {
            return Ok(Some(cached.clone()));
        }

        let image_url = {
            let guard = self.entries.read().await;
            let entry = guard.get(&key).ok_or(NewsError::ArticleNotFound)?;
            entry.image_url.clone()
        };

        let Some(url) = image_url else {
            return Ok(None);
        };
        let validated = validate_news_image_url(source, &url)?;
        let extra = if source == "official" {
            &[("Referer", "https://www.hoyolab.com/")][..]
        } else {
            &[][..]
        };
        let bytes = fetch_bounded_bytes(&validated, MAX_IMAGE_BYTES, extra).await?;
        let mime = sniff_image_mime(&bytes).ok_or(NewsError::UnsupportedImage)?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let data_uri = format!("data:{mime};base64,{encoded}");

        let mut cache = self.image_cache.write().await;
        if cache.len() >= MAX_IMAGE_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(key, data_uri.clone());
        Ok(Some(data_uri))
    }

    pub async fn open_article(&self, source: &str, article_id: &str) -> Result<(), NewsError> {
        let key = (source.to_string(), article_id.to_string());
        let article_url = {
            let guard = self.entries.read().await;
            guard
                .get(&key)
                .map(|e| e.article_url.clone())
                .ok_or(NewsError::ArticleNotFound)?
        };
        let revalidated = validate_news_article_url(source, &article_url)?;
        open_validated_url(&revalidated)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Router};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn filters_future_and_disallowed_urls_in_bassaps_news() {
        let future_ts = Utc::now().timestamp() + 3600;
        let past_ts = Utc::now().timestamp() - 3600;
        let payload = serde_json::json!([
            {
                "id": "valid-1",
                "title": "Maintenance Notice",
                "intro": "Scheduled check",
                "image": "https://register.bassaps.com/api/files/img-1",
                "url": "https://register.bassaps.com/announcements#valid-1",
                "time": "2026-12-17",
                "timestamp": past_ts,
                "type": "notice",
                "pinned": true
            },
            {
                "id": "future-1",
                "title": "Future Draft",
                "intro": "Should be hidden",
                "image": "",
                "url": "https://register.bassaps.com/announcements#future-1",
                "time": "2027-01-01",
                "timestamp": future_ts,
                "type": "notice",
                "pinned": false
            },
            {
                "id": "evil-1",
                "title": "Phishing Link",
                "intro": "Should be rejected",
                "image": "",
                "url": "https://evil.example/steal",
                "time": "2026-12-17",
                "timestamp": past_ts,
                "type": "notice",
                "pinned": false
            }
        ])
        .to_string();

        let app = Router::new().route("/news", get(move || async move { payload.clone() }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let registry = NewsRegistry::default();
        let items = registry
            .fetch_bassaps_news_from_url(&format!("http://127.0.0.1:{port}/news"))
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "valid-1");
        assert!(items[0].has_image);
        assert!(items[0].pinned);

        handle.abort();
    }

    #[tokio::test]
    async fn parses_hoyolab_official_hsr_news_and_validates_post_ids() {
        let payload = serde_json::json!({
            "retcode": 0,
            "message": "OK",
            "data": {
                "list": [
                    {
                        "post": {
                            "post_id": "47758004",
                            "subject": "Ver.4.8 Shop Update",
                            "created_at": 1796989805,
                            "cover": ""
                        },
                        "image_list": [
                            { "url": "https://upload-os-bbs.hoyolab.com/upload/sample.png" }
                        ]
                    },
                    {
                        "post": {
                            "post_id": "../evil",
                            "subject": "Invalid ID",
                            "created_at": 1796989805,
                            "cover": ""
                        },
                        "image_list": []
                    }
                ]
            }
        })
        .to_string();

        let app = Router::new().route("/hoyolab", get(move || async move { payload.clone() }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let registry = NewsRegistry::default();
        let (items, entries) = registry
            .fetch_hoyolab_category(
                &format!("http://127.0.0.1:{port}/hoyolab"),
                "notice",
                "ja-jp",
            )
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "47758004");
        assert_eq!(items[0].kind, "notice");
        assert!(items[0].has_image);
        assert_eq!(
            entries
                .get(&("official".to_string(), "47758004".to_string()))
                .unwrap()
                .article_url,
            "https://www.hoyolab.com/article/47758004"
        );

        handle.abort();
    }

    #[test]
    fn sniffs_supported_image_magic_bytes() {
        assert_eq!(
            sniff_image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00]),
            Some("image/png")
        );
        assert_eq!(sniff_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(sniff_image_mime(b"<svg></svg>"), None);
    }
}
