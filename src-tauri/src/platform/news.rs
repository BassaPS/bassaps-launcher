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
pub const DEFAULT_BASSAPS_ANNOUNCEMENTS_URL: &str = "https://register.bassaps.com/api/announcements";
pub const HOYOLAB_HSR_NEWS_BASE_URL: &str =
    "https://bbs-api-os.hoyolab.com/community/post/wapi/getNewsList?gids=6";
pub const HOYOLAB_POST_FULL_BASE_URL: &str =
    "https://bbs-api-os.hoyolab.com/community/post/wapi/getPostFull";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_NEWS_JSON_BYTES: usize = 2 * 1024 * 1024; // 2 MiB
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024; // 8 MiB (HoYoLAB 1080p PNG banners can be ~5 MiB)
const MAX_ITEMS: usize = 30;
const MAX_INLINE_IMAGES_PER_ARTICLE: usize = 12;
const MAX_IMAGE_CACHE_ENTRIES: usize = 80;
const MAX_DETAIL_CACHE_ENTRIES: usize = 30;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArticleBlock {
    Heading { level: u8, text: String },
    Paragraph { text: String },
    List { ordered: bool, items: Vec<String> },
    Quote { text: String },
    Image { image_key: String, alt: Option<String> },
    Divider,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsArticleDetail {
    pub id: String,
    pub source: String,
    pub title: String,
    pub time: String,
    pub kind: String,
    pub pinned: bool,
    pub has_cover_image: bool,
    pub format: String,
    pub markdown: Option<String>,
    pub blocks: Vec<ArticleBlock>,
    pub inline_image_keys: Vec<String>,
}

#[derive(Debug, Clone)]
struct ValidatedEntry {
    article_url: String,
    image_url: Option<String>,
    title: String,
    intro: String,
    time: String,
    kind: String,
    pinned: bool,
}

#[derive(Default)]
pub struct NewsRegistry {
    entries: RwLock<HashMap<(String, String), ValidatedEntry>>,
    inline_images: RwLock<HashMap<(String, String), String>>,
    image_cache: RwLock<HashMap<(String, String), String>>,
    detail_cache: RwLock<HashMap<(String, String, String), NewsArticleDetail>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAnnouncementsEnvelope {
    #[serde(default)]
    items: Vec<RawPublicAnnouncement>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPublicAnnouncement {
    id: String,
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    published: bool,
    #[serde(default)]
    published_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabFullEnvelope {
    retcode: i64,
    data: Option<HoyoLabFullData>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabFullData {
    post: Option<HoyoLabFullPostWrapper>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabFullPostWrapper {
    post: HoyoLabFullPost,
    #[serde(default)]
    image_list: Vec<HoyoLabImage>,
}

#[derive(Debug, Deserialize)]
struct HoyoLabFullPost {
    post_id: String,
    #[serde(default)]
    subject: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    structured_content: String,
    #[serde(default)]
    created_at: i64,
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
        .user_agent("BASSAPS-Launcher/1.2")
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
            let title = truncate_chars(&item.title, 200);
            let intro = truncate_chars(&item.intro, 600);
            let time = truncate_chars(&item.time, 32);
            let kind = if item.kind.is_empty() {
                "notice".to_string()
            } else {
                truncate_chars(&item.kind, 32)
            };
            validated_map.insert(
                ("bassaps".to_string(), id.clone()),
                ValidatedEntry {
                    article_url,
                    image_url: image_url.clone(),
                    title: title.clone(),
                    intro: intro.clone(),
                    time: time.clone(),
                    kind: kind.clone(),
                    pinned: item.pinned,
                },
            );
            articles.push(NewsArticle {
                id,
                source: "bassaps".to_string(),
                title,
                intro,
                has_image: image_url.is_some(),
                time,
                timestamp: item.timestamp,
                kind,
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
            let title = truncate_chars(&entry.post.subject, 200);
            let time = format_unix_date(entry.post.created_at);
            validated_map.insert(
                ("official".to_string(), id.clone()),
                ValidatedEntry {
                    article_url,
                    image_url: image_url.clone(),
                    title: title.clone(),
                    intro: String::new(),
                    time: time.clone(),
                    kind: kind.to_string(),
                    pinned: false,
                },
            );
            articles.push(NewsArticle {
                id,
                source: "official".to_string(),
                title,
                intro: String::new(),
                has_image: image_url.is_some(),
                time,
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

    pub async fn get_inline_image(
        &self,
        source: &str,
        image_key: &str,
    ) -> Result<Option<String>, NewsError> {
        let key = (source.to_string(), image_key.to_string());
        if let Some(cached) = self.image_cache.read().await.get(&key) {
            return Ok(Some(cached.clone()));
        }

        let image_url = {
            let guard = self.inline_images.read().await;
            guard.get(&key).cloned()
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

    pub async fn fetch_article_detail(
        &self,
        source: &str,
        article_id: &str,
        lang: &str,
    ) -> Result<NewsArticleDetail, NewsError> {
        let cache_key = (source.to_string(), article_id.to_string(), lang.to_string());
        if let Some(cached) = self.detail_cache.read().await.get(&cache_key) {
            return Ok(cached.clone());
        }

        let entry = {
            let guard = self.entries.read().await;
            guard
                .get(&(source.to_string(), article_id.to_string()))
                .cloned()
                .ok_or(NewsError::ArticleNotFound)?
        };

        let detail = match source {
            "bassaps" => {
                self.fetch_bassaps_article_detail_from_url(
                    DEFAULT_BASSAPS_ANNOUNCEMENTS_URL,
                    article_id,
                    &entry,
                )
                .await?
            }
            "official" => {
                if article_id.is_empty()
                    || article_id.len() > 32
                    || !article_id.chars().all(|c| c.is_ascii_digit())
                {
                    return Err(NewsError::ArticleNotFound);
                }
                let url = format!("{HOYOLAB_POST_FULL_BASE_URL}?post_id={article_id}");
                self.fetch_hoyolab_article_detail_from_url(&url, article_id, lang, &entry)
                    .await?
            }
            other => return Err(NewsError::UnsupportedSource(other.to_string())),
        };

        let mut cache = self.detail_cache.write().await;
        if cache.len() >= MAX_DETAIL_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(cache_key, detail.clone());
        Ok(detail)
    }

    async fn fetch_bassaps_article_detail_from_url(
        &self,
        url: &str,
        article_id: &str,
        entry: &ValidatedEntry,
    ) -> Result<NewsArticleDetail, NewsError> {
        let bytes = fetch_bounded_bytes(url, MAX_NEWS_JSON_BYTES, &[]).await?;
        let env: RawAnnouncementsEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| NewsError::InvalidPayload(e.to_string()))?;

        let now_ms = Utc::now().timestamp_millis();
        let found = env.items.into_iter().find(|item| {
            item.id == article_id
                && item.published
                && item
                    .published_at
                    .map(|ts| ts <= now_ms + (MAX_FUTURE_SKEW_SECS * 1000))
                    .unwrap_or(false)
        });

        let (title, body, kind, pinned) = match found {
            Some(a) => (
                truncate_chars(&a.title, 200),
                truncate_chars(&a.body, 20_000),
                if a.category.trim().is_empty() {
                    entry.kind.clone()
                } else {
                    truncate_chars(&a.category, 32)
                },
                a.pinned,
            ),
            None => (
                entry.title.clone(),
                entry.intro.clone(),
                entry.kind.clone(),
                entry.pinned,
            ),
        };

        Ok(NewsArticleDetail {
            id: article_id.to_string(),
            source: "bassaps".to_string(),
            title,
            time: entry.time.clone(),
            kind,
            pinned,
            has_cover_image: entry.image_url.is_some(),
            format: "markdown".to_string(),
            markdown: Some(body),
            blocks: Vec::new(),
            inline_image_keys: Vec::new(),
        })
    }

    async fn fetch_hoyolab_article_detail_from_url(
        &self,
        url: &str,
        article_id: &str,
        lang: &str,
        entry: &ValidatedEntry,
    ) -> Result<NewsArticleDetail, NewsError> {
        let rpc_lang = match lang {
            "en" => "en-us",
            _ => "ja-jp",
        };
        let headers = [
            ("x-rpc-language", rpc_lang),
            ("x-rpc-client_type", "4"),
            ("Origin", "https://www.hoyolab.com"),
            ("Referer", "https://www.hoyolab.com/"),
        ];
        let bytes = fetch_bounded_bytes(url, MAX_NEWS_JSON_BYTES, &headers).await?;
        let env: HoyoLabFullEnvelope = serde_json::from_slice(&bytes)
            .map_err(|e| NewsError::InvalidPayload(e.to_string()))?;
        if env.retcode != 0 {
            return Err(NewsError::InvalidPayload(format!(
                "hoyolab detail retcode {}",
                env.retcode
            )));
        }
        let wrapper = env
            .data
            .and_then(|d| d.post)
            .ok_or_else(|| NewsError::InvalidPayload("missing post payload".into()))?;
        let post = wrapper.post;

        let (mut blocks, inline_map) = parse_hoyolab_structured_content(
            article_id,
            &post.structured_content,
            &post.content,
            entry.image_url.as_deref(),
        );

        if inline_map.is_empty() && blocks.is_empty() && !wrapper.image_list.is_empty() {
            let mut fallback_map = HashMap::new();
            for (idx, img) in wrapper
                .image_list
                .iter()
                .take(MAX_INLINE_IMAGES_PER_ARTICLE)
                .enumerate()
            {
                if let Ok(valid) = validate_news_image_url("official", &img.url) {
                    let key = format!("official:{article_id}:img:{idx}");
                    fallback_map.insert(("official".to_string(), key.clone()), valid);
                    blocks.push(ArticleBlock::Image {
                        image_key: key,
                        alt: None,
                    });
                }
            }
            let keys: Vec<String> = fallback_map.keys().map(|(_, k)| k.clone()).collect();
            let mut img_guard = self.inline_images.write().await;
            if img_guard.len() > 200 {
                img_guard.clear();
            }
            img_guard.extend(fallback_map);
            return Ok(NewsArticleDetail {
                id: if post.post_id.is_empty() {
                    article_id.to_string()
                } else {
                    post.post_id
                },
                source: "official".to_string(),
                title: if post.subject.trim().is_empty() {
                    entry.title.clone()
                } else {
                    truncate_chars(&post.subject, 200)
                },
                time: if post.created_at > 0 {
                    format_unix_date(post.created_at)
                } else {
                    entry.time.clone()
                },
                kind: entry.kind.clone(),
                pinned: false,
                has_cover_image: entry.image_url.is_some(),
                format: "blocks".to_string(),
                markdown: None,
                blocks,
                inline_image_keys: keys,
            });
        }

        let inline_keys: Vec<String> = inline_map.keys().map(|(_, k)| k.clone()).collect();
        if !inline_map.is_empty() {
            let mut img_guard = self.inline_images.write().await;
            if img_guard.len() > 200 {
                img_guard.clear();
            }
            img_guard.extend(inline_map);
        }

        Ok(NewsArticleDetail {
            id: if post.post_id.is_empty() {
                article_id.to_string()
            } else {
                post.post_id
            },
            source: "official".to_string(),
            title: if post.subject.trim().is_empty() {
                entry.title.clone()
            } else {
                truncate_chars(&post.subject, 200)
            },
            time: if post.created_at > 0 {
                format_unix_date(post.created_at)
            } else {
                entry.time.clone()
            },
            kind: entry.kind.clone(),
            pinned: false,
            has_cover_image: entry.image_url.is_some(),
            format: "blocks".to_string(),
            markdown: None,
            blocks,
            inline_image_keys: inline_keys,
        })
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

fn push_line_block(
    blocks: &mut Vec<ArticleBlock>,
    line: &str,
    header_level: Option<u8>,
    list_kind: Option<&str>,
    is_quote: bool,
) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    let clean = truncate_chars(trimmed, 4000);
    if let Some(level) = header_level {
        blocks.push(ArticleBlock::Heading {
            level: level.clamp(1, 4),
            text: clean,
        });
        return;
    }
    if let Some(kind) = list_kind {
        let ordered = kind == "ordered";
        if let Some(ArticleBlock::List {
            ordered: prev_ordered,
            items,
        }) = blocks.last_mut()
        {
            if *prev_ordered == ordered {
                items.push(clean);
                return;
            }
        }
        blocks.push(ArticleBlock::List {
            ordered,
            items: vec![clean],
        });
        return;
    }
    if is_quote {
        blocks.push(ArticleBlock::Quote { text: clean });
        return;
    }
    blocks.push(ArticleBlock::Paragraph { text: clean });
}

fn strip_html_fallback(raw_html: &str) -> Vec<ArticleBlock> {
    let mut out = String::with_capacity(raw_html.len());
    let mut in_tag = false;
    for ch in raw_html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push('\n');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"");

    let mut blocks = Vec::new();
    for line in decoded.lines() {
        let t = line.trim();
        if !t.is_empty() {
            blocks.push(ArticleBlock::Paragraph {
                text: truncate_chars(t, 4000),
            });
        }
        if blocks.len() >= 120 {
            break;
        }
    }
    blocks
}

fn parse_hoyolab_structured_content(
    article_id: &str,
    structured_json: &str,
    fallback_html: &str,
    cover_url: Option<&str>,
) -> (Vec<ArticleBlock>, HashMap<(String, String), String>) {
    let mut blocks = Vec::new();
    let mut inline_map = HashMap::new();
    let mut seen_urls = HashSet::new();
    if let Some(c) = cover_url {
        seen_urls.insert(c.to_string());
    }

    let Ok(ops) = serde_json::from_str::<Vec<serde_json::Value>>(structured_json) else {
        return (strip_html_fallback(fallback_html), inline_map);
    };

    let mut current_line = String::new();
    let mut img_counter = 0usize;

    for op in ops.into_iter().take(600) {
        let attrs = op.get("attributes").and_then(|v| v.as_object());
        let header_level = attrs
            .and_then(|a| a.get("header"))
            .and_then(|v| v.as_u64())
            .map(|h| h.clamp(1, 4) as u8);
        let list_kind = attrs
            .and_then(|a| a.get("list"))
            .and_then(|v| v.as_str());
        let is_quote = attrs
            .and_then(|a| a.get("blockquote"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let Some(insert) = op.get("insert") else {
            continue;
        };

        if let Some(text) = insert.as_str() {
            if text == "\n" {
                push_line_block(&mut blocks, &current_line, header_level, list_kind, is_quote);
                current_line.clear();
            } else if text.contains('\n') {
                let mut parts = text.split('\n').peekable();
                while let Some(part) = parts.next() {
                    current_line.push_str(part);
                    if parts.peek().is_some() {
                        push_line_block(
                            &mut blocks,
                            &current_line,
                            if parts.peek() == Some(&"") {
                                header_level
                            } else {
                                None
                            },
                            list_kind,
                            is_quote,
                        );
                        current_line.clear();
                    }
                }
            } else {
                current_line.push_str(text);
            }
        } else if let Some(obj) = insert.as_object() {
            if !current_line.trim().is_empty() {
                push_line_block(&mut blocks, &current_line, None, None, false);
                current_line.clear();
            }
            if let Some(raw_img) = obj.get("image").and_then(|v| v.as_str()) {
                if img_counter < MAX_INLINE_IMAGES_PER_ARTICLE {
                    if let Ok(valid_url) = validate_news_image_url("official", raw_img) {
                        if seen_urls.insert(valid_url.clone()) {
                            let key = format!("official:{article_id}:inline:{img_counter}");
                            img_counter += 1;
                            inline_map.insert(("official".to_string(), key.clone()), valid_url);
                            blocks.push(ArticleBlock::Image {
                                image_key: key,
                                alt: None,
                            });
                        }
                    }
                }
            } else if obj.contains_key("divider") {
                blocks.push(ArticleBlock::Divider);
            } else if let Some(card) = obj.get("link_card").and_then(|v| v.as_object()) {
                if let Some(title) = card.get("title").and_then(|v| v.as_str()) {
                    push_line_block(&mut blocks, title, None, None, false);
                }
            }
        }

        if blocks.len() >= 180 {
            break;
        }
    }

    if !current_line.trim().is_empty() {
        push_line_block(&mut blocks, &current_line, None, None, false);
    }

    if blocks.is_empty() && !fallback_html.trim().is_empty() {
        return (strip_html_fallback(fallback_html), inline_map);
    }

    (blocks, inline_map)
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

    #[test]
    fn parses_hoyolab_quill_delta_and_filters_untrusted_images() {
        let delta = serde_json::json!([
            { "insert": { "image": "https://upload-os-bbs.hoyolab.com/upload/banner.png" } },
            { "insert": { "image": "https://evil.example/tracker.png" } },
            { "insert": "イベント概要" },
            { "insert": "\n", "attributes": { "header": 3 } },
            { "insert": "親愛なる開拓者様へ\n報酬を受け取れます。\n" },
            { "insert": "星玉×680" },
            { "insert": "\n", "attributes": { "list": "bullet" } },
            { "insert": "自塑樹脂×2" },
            { "insert": "\n", "attributes": { "list": "bullet" } }
        ])
        .to_string();

        let (blocks, img_map) = parse_hoyolab_structured_content("47868266", &delta, "", None);
        assert_eq!(img_map.len(), 1);
        assert!(matches!(&blocks[0], ArticleBlock::Image { .. }));
        assert!(matches!(
            &blocks[1],
            ArticleBlock::Heading { level: 3, text } if text == "イベント概要"
        ));
        assert!(matches!(
            &blocks[2],
            ArticleBlock::Paragraph { text } if text == "親愛なる開拓者様へ"
        ));
        assert!(matches!(
            blocks.last(),
            Some(ArticleBlock::List { ordered: false, items }) if items.len() == 2
        ));
    }

    #[tokio::test]
    async fn fetches_bassaps_announcement_full_markdown_body() {
        let now_ms = Utc::now().timestamp_millis();
        let payload = serde_json::json!({
            "items": [
                {
                    "id": "ann-1",
                    "title": "Launcher v1.2.0",
                    "body": "## 主な機能\n- 自動更新\n- パッチ適用",
                    "category": "update",
                    "pinned": true,
                    "published": true,
                    "publishedAt": now_ms - 5000
                }
            ]
        })
        .to_string();

        let app = Router::new().route("/ann", get(move || async move { payload.clone() }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let registry = NewsRegistry::default();
        let entry = ValidatedEntry {
            article_url: "https://register.bassaps.com/announcements#ann-1".into(),
            image_url: None,
            title: "Launcher v1.2.0".into(),
            intro: "short".into(),
            time: "2026-12-19".into(),
            kind: "notice".into(),
            pinned: true,
        };
        let detail = registry
            .fetch_bassaps_article_detail_from_url(
                &format!("http://127.0.0.1:{port}/ann"),
                "ann-1",
                &entry,
            )
            .await
            .unwrap();
        assert_eq!(detail.format, "markdown");
        assert_eq!(detail.kind, "update");
        assert!(detail.markdown.unwrap().contains("## 主な機能"));

        handle.abort();
    }
}
