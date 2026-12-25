use std::collections::HashMap;

use gloo_net::http::{Request, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::JsValue;
use web_sys::{window, Storage};

use crate::types::{
    CacheData, Category, LinkItem, LoginRequest, LoginResponse, StorageResponse,
};

pub const AUTH_TOKEN_KEY: &str = "cloudnav_auth_token";
pub const CACHE_KEY: &str = "cloudnav_data_cache";
pub const CATEGORY_TOKENS_KEY: &str = "category_unlock_tokens";
pub const PENDING_LINK_GROUPS_KEY: &str = "fnav_pending_link_groups";
pub const PENDING_CATEGORIES_KEY: &str = "fnav_pending_categories";

pub fn local_storage() -> Option<Storage> {
    window().and_then(|w| w.local_storage().ok()).flatten()
}

pub fn get_token() -> Option<String> {
    local_storage().and_then(|s| s.get_item(AUTH_TOKEN_KEY).ok()).flatten()
}

pub fn set_token(token: &str) -> Result<(), JsValue> {
    local_storage()
        .ok_or_else(|| JsValue::from_str("localStorage unavailable"))?
        .set_item(AUTH_TOKEN_KEY, token)
}

pub fn clear_token() {
    if let Some(storage) = local_storage() {
        let _ = storage.remove_item(AUTH_TOKEN_KEY);
    }
}

pub fn normalize_data(links: &mut Vec<LinkItem>, categories: &mut Vec<Category>) {
    if !categories.iter().any(|category| category.id == "common") {
        categories.insert(
            0,
            Category {
                id: "common".to_string(),
                name: "常用推荐".to_string(),
                icon: Some("Star".to_string()),
                ..Category::default()
            },
        );
    }

    let valid_ids = categories
        .iter()
        .map(|category| category.id.as_str())
        .collect::<std::collections::HashSet<_>>();

    for link in links.iter_mut() {
        let pinned = link.pinned.unwrap_or(false);
        if !pinned && link.category_id != "common" && !valid_ids.contains(link.category_id.as_str())
        {
            link.category_id = "common".to_string();
        }
    }
}

pub fn read_cache() -> Option<CacheData> {
    let raw = local_storage()?.get_item(CACHE_KEY).ok().flatten()?;
    let mut data = serde_json::from_str::<CacheData>(&raw).ok()?;
    normalize_data(&mut data.links, &mut data.categories);
    Some(data)
}

pub fn write_cache(data: &CacheData) {
    if let Some(storage) = local_storage() {
        if let Ok(raw) = serde_json::to_string(data) {
            let _ = storage.set_item(CACHE_KEY, &raw);
        }
    }
}

pub fn category_tokens() -> HashMap<String, String> {
    local_storage()
        .and_then(|storage| storage.get_item(CATEGORY_TOKENS_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str::<HashMap<String, String>>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_category_token(category_id: &str, token: &str) {
    if let Some(storage) = local_storage() {
        let mut tokens = category_tokens();
        tokens.insert(category_id.to_string(), token.to_string());
        if let Ok(raw) = serde_json::to_string(&tokens) {
            let _ = storage.set_item(CATEGORY_TOKENS_KEY, &raw);
        }
    }
}

pub fn clear_category_tokens() {
    if let Some(storage) = local_storage() {
        let _ = storage.remove_item(CATEGORY_TOKENS_KEY);
    }
}

pub fn pending_link_groups() -> HashMap<String, Vec<LinkItem>> {
    local_storage()
        .and_then(|storage| storage.get_item(PENDING_LINK_GROUPS_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn write_pending_link_groups(groups: &HashMap<String, Vec<LinkItem>>) {
    if let Some(storage) = local_storage() {
        if groups.is_empty() {
            let _ = storage.remove_item(PENDING_LINK_GROUPS_KEY);
        } else if let Ok(raw) = serde_json::to_string(groups) {
            let _ = storage.set_item(PENDING_LINK_GROUPS_KEY, &raw);
        }
    }
}

pub fn pending_categories() -> Vec<Category> {
    local_storage()
        .and_then(|storage| storage.get_item(PENDING_CATEGORIES_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn write_pending_categories(categories: Option<&[Category]>) {
    let Some(storage) = local_storage() else {
        return;
    };

    match categories.filter(|items| !items.is_empty()) {
        Some(items) => {
            if let Ok(raw) = serde_json::to_string(items) {
                let _ = storage.set_item(PENDING_CATEGORIES_KEY, &raw);
            }
        }
        None => {
            let _ = storage.remove_item(PENDING_CATEGORIES_KEY);
        }
    }
}

fn category_tokens_json() -> Option<String> {
    let tokens = category_tokens();
    if tokens.is_empty() {
        return None;
    }
    serde_json::to_string(&tokens).ok()
}

pub fn safe_bookmark_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let base = window()?.location().origin().ok()?;
    let parsed = web_sys::Url::new_with_base(trimmed, &base).ok()?;
    if matches!(parsed.protocol().as_str(), "http:" | "https:") {
        Some(parsed.href())
    } else {
        None
    }
}

fn with_auth(request: RequestBuilder, token: &Option<String>) -> RequestBuilder {
    match token {
        Some(token) if !token.is_empty() => {
            request.header("Authorization", &format!("Bearer {token}"))
        }
        _ => request,
    }
}

pub async fn check_auth(token: &Option<String>) -> Result<StorageResponse, String> {
    let request = with_auth(
        Request::get("/api/storage?checkAuth=true"),
        token,
    );
    let response = request
        .send()
        .await
        .map_err(|e| format!("认证检查网络失败：{e}"))?;

    if response.status() == 401 {
        return Ok(StorageResponse {
            requires_auth: Some(true),
            token_valid: Some(false),
            ..StorageResponse::default()
        });
    }
    if !response.ok() {
        return Err(format!("认证检查失败：HTTP {}", response.status()));
    }

    response
        .json::<StorageResponse>()
        .await
        .map_err(|e| format!("认证响应解析失败：{e}"))
}

pub async fn load_storage(token: &Option<String>) -> Result<StorageResponse, String> {
    // 后端仅在逗号批量配置路径返回 configs；单独的 true 只返回 links/categories。
    // 显式列出 Rust 端会读取的配置段，true 同时让后端返回完整聚合配置。
    let url = "/api/storage?getConfig=true,ai,website,ui,search&readOnly=true";
    let mut request = with_auth(Request::get(url), token);
    if let Some(tokens) = category_tokens_json() {
        request = request.header("X-Category-Tokens", &tokens);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("数据加载网络失败：{e}"))?;

    if response.status() == 401 {
        return Ok(StorageResponse {
            requires_auth: Some(true),
            token_valid: Some(false),
            ..StorageResponse::default()
        });
    }
    if !response.ok() {
        return Err(format!("数据加载失败：HTTP {}", response.status()));
    }

    response
        .json::<StorageResponse>()
        .await
        .map_err(|e| format!("数据响应解析失败：{e}"))
}

pub async fn fetch_daily_poem() -> Option<String> {
    let response = Request::get("https://v1.jinrishici.com/all.json")
        .send()
        .await
        .ok()?;
    if !response.ok() {
        return None;
    }

    let data = response.json::<Value>().await.ok()?;
    let content = data
        .get("content")
        .or_else(|| data.get("data")?.get("content"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if content.is_empty() {
        return None;
    }

    let author = data
        .get("author")
        .or_else(|| data.get("data")?.get("origin")?.get("author"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let title = data
        .get("title")
        .or_else(|| data.get("data")?.get("origin")?.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();

    if !author.is_empty() && !title.is_empty() {
        Some(format!("{content} —— {author}《{title}》"))
    } else if !author.is_empty() {
        Some(format!("{content} —— {author}"))
    } else {
        Some(content)
    }
}

#[derive(Debug, Deserialize)]
pub struct LinkMetadata {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

pub async fn fetch_link_metadata(raw_url: &str) -> Result<LinkMetadata, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("请先填写链接地址".to_string());
    }

    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let request_url = format!(
        "/api/metadata?url={}",
        js_sys::encode_uri_component(&normalized)
    );

    let response = Request::get(&request_url)
        .send()
        .await
        .map_err(|e| format!("提取描述网络失败：{e}"))?;

    if !response.ok() {
        if let Ok(data) = response.json::<LinkMetadata>().await {
            if let Some(error) = data.error.filter(|value| !value.trim().is_empty()) {
                return Err(error);
            }
        }
        return Err("提取失败，该网站可能禁止访问".to_string());
    }

    response
        .json::<LinkMetadata>()
        .await
        .map_err(|e| format!("网页信息解析失败：{e}"))
}

pub async fn upload_category_icon(
    file: &web_sys::File,
    category_name: &str,
    token: Option<String>,
) -> Result<String, String> {
    let form = web_sys::FormData::new()
        .map_err(|_| "当前浏览器不支持文件上传".to_string())?;
    form.append_with_blob_and_filename("file", file, "category-icon")
        .map_err(|_| "图标文件读取失败".to_string())?;
    form.append_with_str("categoryName", category_name)
        .map_err(|_| "图标分类信息写入失败".to_string())?;

    let request = with_auth(Request::post("/api/upload"), &token)
        .body(form)
        .map_err(|e| format!("上传请求构造失败：{e}"))?;
    let response = request
        .send()
        .await
        .map_err(|e| format!("图标上传网络失败：{e}"))?;

    let status = response.status();
    if !response.ok() {
        let text = response
            .text()
            .await
            .unwrap_or_else(|_| "服务器未返回详细信息".to_string());
        if let Ok(data) = serde_json::from_str::<Value>(&text) {
            if let Some(error) = data.get("error").and_then(Value::as_str) {
                if !error.trim().is_empty() {
                    return Err(error.to_string());
                }
            }
        }
        return Err(format!("图标上传失败：HTTP {status}"));
    }

    let data = response
        .json::<Value>()
        .await
        .map_err(|e| format!("上传响应解析失败：{e}"))?;
    data.get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "上传成功但未返回图标地址".to_string())
}

pub async fn unlock_category(
    category_id: &str,
    password: &str,
) -> Result<(Vec<LinkItem>, Option<String>), String> {
    let url = format!(
        "/api/storage?getConfig=links&category={}",
        js_sys::encode_uri_component(category_id)
    );
    let response = Request::get(&url)
        .header("X-Category-Password", password)
        .send()
        .await
        .map_err(|e| format!("分类解锁网络失败：{e}"))?;

    if response.status() == 403 {
        return Err("分类密码错误".to_string());
    }
    if !response.ok() {
        return Err(format!("分类解锁失败：HTTP {}", response.status()));
    }

    let token = response
        .headers()
        .get("X-Category-Token")
        .or_else(|| response.headers().get("x-category-token"));
    let links = response
        .json::<Vec<LinkItem>>()
        .await
        .map_err(|e| format!("分类书签解析失败：{e}"))?;
    Ok((links, token))
}

#[derive(Debug)]
pub enum SaveError {
    Unauthorized,
    Network(String),
    Rejected(u16, String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => write!(f, "登录已失效，请重新登录"),
            Self::Network(message) => write!(f, "网络异常，修改已保留在本机：{message}"),
            Self::Rejected(status, message) => {
                write!(f, "同步被服务器拒绝（HTTP {status}）：{message}")
            }
        }
    }
}

pub async fn save_snapshot(
    token: &str,
    data: &CacheData,
) -> Result<(), SaveError> {
    let response = Request::post("/api/storage")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .json(data)
        .map_err(|e| SaveError::Network(format!("请求构造失败：{e}")))?
        .send()
        .await
        .map_err(|e| SaveError::Network(e.to_string()))?;

    let status = response.status();
    if status == 401 {
        return Err(SaveError::Unauthorized);
    }
    if !response.ok() {
        let body = response
            .text()
            .await
            .unwrap_or_else(|_| "服务器未返回详细信息".to_string());
        return Err(SaveError::Rejected(status, body));
    }
    Ok(())
}

#[derive(Serialize)]
struct CategoryLinksSaveRequest<'a> {
    #[serde(rename = "saveConfig")]
    save_config: &'static str,
    #[serde(rename = "categoryId")]
    category_id: &'a str,
    links: &'a [LinkItem],
}

pub async fn save_category_links(
    token: &str,
    category_id: &str,
    links: &[LinkItem],
) -> Result<(), SaveError> {
    let body = CategoryLinksSaveRequest {
        save_config: "links",
        category_id,
        links,
    };
    let response = Request::post("/api/storage")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .json(&body)
        .map_err(|e| SaveError::Network(format!("请求构造失败：{e}")))?
        .send()
        .await
        .map_err(|e| SaveError::Network(e.to_string()))?;

    let status = response.status();
    if status == 401 {
        return Err(SaveError::Unauthorized);
    }
    if !response.ok() {
        let text = response
            .text()
            .await
            .unwrap_or_else(|_| "服务器未返回详细信息".to_string());
        return Err(SaveError::Rejected(status, text));
    }
    Ok(())
}

#[derive(Serialize)]
struct CategoriesSaveRequest<'a> {
    #[serde(rename = "saveConfig")]
    save_config: &'static str,
    categories: &'a [Category],
}

pub async fn save_categories(token: &str, categories: &[Category]) -> Result<(), SaveError> {
    let body = CategoriesSaveRequest {
        save_config: "categories",
        categories,
    };
    let response = Request::post("/api/storage")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .json(&body)
        .map_err(|e| SaveError::Network(format!("请求构造失败：{e}")))?
        .send()
        .await
        .map_err(|e| SaveError::Network(e.to_string()))?;

    let status = response.status();
    if status == 401 {
        return Err(SaveError::Unauthorized);
    }
    if !response.ok() {
        let text = response
            .text()
            .await
            .unwrap_or_else(|_| "服务器未返回详细信息".to_string());
        return Err(SaveError::Rejected(status, text));
    }
    Ok(())
}

pub async fn login(password: &str, totp: Option<&str>) -> Result<LoginResponse, String> {
    let body = LoginRequest {
        password,
        totp,
        client: "web",
    };
    let response = Request::post("/api/auth")
        .json(&body)
        .map_err(|e| format!("登录请求构造失败：{e}"))?
        .send()
        .await
        .map_err(|e| format!("登录网络失败：{e}"))?;

    let status = response.status();
    let data = response
        .json::<LoginResponse>()
        .await
        .unwrap_or_default();

    if response.ok() && data.success == Some(true) && data.token.is_some() {
        Ok(data)
    } else {
        Err(data.error.unwrap_or_else(|| format!("登录失败：HTTP {status}")))
    }
}

#[derive(Serialize)]
struct ConfigSaveRequest<'a> {
    #[serde(rename = "saveConfig")]
    save_config: &'a str,
    config: &'a serde_json::Value,
}

pub async fn save_config(
    token: &str,
    section: &str,
    config: &serde_json::Value,
) -> Result<(), SaveError> {
    let body = ConfigSaveRequest {
        save_config: section,
        config,
    };
    let response = Request::post("/api/storage")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .json(&body)
        .map_err(|e| SaveError::Network(format!("请求构造失败：{e}")))?
        .send()
        .await
        .map_err(|e| SaveError::Network(e.to_string()))?;

    if response.status() == 401 {
        return Err(SaveError::Unauthorized);
    }
    if !response.ok() {
        let message = response
            .text()
            .await
            .unwrap_or_else(|_| "服务器未返回详细信息".to_string());
        return Err(SaveError::Rejected(response.status(), message));
    }
    Ok(())
}
