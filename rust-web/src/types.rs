use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LinkItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub category_id: String,
    pub created_at: u64,
    pub pinned: Option<bool>,
    pub pinned_order: Option<i64>,
    pub order: Option<i64>,
    pub weight: Option<i64>,
    pub icon_type: Option<String>,
    pub icon_config: Option<Value>,
    pub custom_icon_url: Option<String>,
    pub edgeone_blob_url: Option<String>,
    pub cloudflare_r2_url: Option<String>,
    pub is_private: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub password: Option<String>,
    pub has_password: Option<bool>,
    pub clear_password: Option<bool>,
    pub parent_id: Option<String>,
    pub is_subcategory: Option<bool>,
    pub weight: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CacheData {
    pub links: Vec<LinkItem>,
    pub categories: Vec<Category>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageResponse {
    pub links: Vec<LinkItem>,
    pub categories: Vec<Category>,
    pub requires_auth: Option<bool>,
    pub token_valid: Option<bool>,
    pub totp_enabled: Option<bool>,
    pub capabilities: Option<Value>,
    pub configs: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest<'a> {
    pub password: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub totp: Option<&'a str>,
    pub client: &'static str,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoginResponse {
    pub success: Option<bool>,
    pub token: Option<String>,
    pub error: Option<String>,
    pub recovery: Option<String>,
    pub recovery_rotated: Option<bool>,
}
