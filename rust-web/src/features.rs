use std::collections::{HashMap, HashSet};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use gloo_net::http::Request;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{HtmlAnchorElement, HtmlInputElement};

use crate::api;
use crate::select_menu::{SelectMenu, SelectOption};
use crate::types::{Category, LinkItem};

const WEBDAV_KEY: &str = "fnav_webdav_config";

fn window() -> Option<web_sys::Window> {
    web_sys::window()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct WebDavConfig {
    enabled: bool,
    url: String,
    path: String,
    username: String,
    password: String,
    backup_password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BackupPayload {
    links: Vec<LinkItem>,
    categories: Vec<Category>,
}

#[derive(Serialize, Deserialize)]
struct EncryptedBackup {
    encrypted: bool,
    v: u32,
    salt: String,
    iv: String,
    data: String,
}

fn b64_encode(bytes: &[u8]) -> String {
    let binary = bytes.iter().map(|b| *b as char).collect::<String>();
    window().and_then(|w| w.btoa(&binary).ok()).unwrap_or_default()
}

fn b64_decode(value: &str) -> Result<Vec<u8>, String> {
    let binary = window()
        .and_then(|w| w.atob(value).ok())
        .ok_or_else(|| "Base64 解码失败".to_string())?;
    Ok(binary.chars().map(|c| c as u8).collect())
}

fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0_u8; N];
    let crypto = web_sys::window()
        .and_then(|w| w.crypto().ok())
        .ok_or_else(|| "浏览器不支持安全随机数".to_string())?;
    crypto
        .get_random_values_with_u8_array(&mut bytes)
        .map_err(|_| "生成随机密钥失败".to_string())?;
    Ok(bytes)
}

fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    pbkdf2::pbkdf2_hmac_array::<sha2::Sha256, 32>(password.as_bytes(), salt, 100_000)
}

fn encrypt_backup(payload: &BackupPayload, password: &str) -> Result<EncryptedBackup, String> {
    let plaintext = serde_json::to_vec(payload).map_err(|e| format!("备份序列化失败：{e}"))?;
    let salt = random_bytes::<16>()?;
    let iv = random_bytes::<12>()?;
    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("加密密钥无效：{e}"))?;
    let data = cipher
        .encrypt(Nonce::from_slice(&iv), plaintext.as_ref())
        .map_err(|_| "备份加密失败".to_string())?;
    Ok(EncryptedBackup {
        encrypted: true,
        v: 1,
        salt: b64_encode(&salt),
        iv: b64_encode(&iv),
        data: b64_encode(&data),
    })
}

fn decrypt_backup<T: for<'de> Deserialize<'de>>(
    encrypted: &EncryptedBackup,
    password: &str,
) -> Result<T, String> {
    let salt = b64_decode(&encrypted.salt)?;
    let iv = b64_decode(&encrypted.iv)?;
    let data = b64_decode(&encrypted.data)?;
    let key = derive_key(password, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("加密密钥无效：{e}"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&iv), data.as_ref())
        .map_err(|_| "备份密码错误或文件已损坏".to_string())?;
    serde_json::from_slice(&plaintext).map_err(|e| format!("备份内容解析失败：{e}"))
}

fn is_encrypted(value: &serde_json::Value) -> bool {
    value.get("encrypted").and_then(|v| v.as_bool()) == Some(true)
        && value.get("v").and_then(|v| v.as_u64()) == Some(1)
        && value.get("salt").is_some()
        && value.get("iv").is_some()
        && value.get("data").is_some()
}

fn merge_backup(
    local_links: Vec<LinkItem>,
    local_categories: Vec<Category>,
    backup_links: Vec<LinkItem>,
    backup_categories: Vec<Category>,
) -> BackupPayload {
    let mut category_ids = local_categories.iter().map(|c| c.id.clone()).collect::<HashSet<_>>();
    let mut categories = local_categories;
    for category in backup_categories {
        if !category.id.is_empty() && category_ids.insert(category.id.clone()) {
            categories.push(category);
        }
    }

    let mut link_ids = local_links.iter().map(|l| l.id.clone()).collect::<HashSet<_>>();
    let mut links = local_links;
    for link in backup_links {
        if !link.id.is_empty() && link_ids.insert(link.id.clone()) {
            links.push(link);
        }
    }
    BackupPayload { links, categories }
}

fn timestamp_name(prefix: &str, ext: &str) -> String {
    let date = js_sys::Date::new_0();
    let pad = |n: u32| format!("{n:02}");
    format!(
        "{prefix}_{}{}{}_{}{}{}.{ext}",
        date.get_full_year(),
        pad(date.get_month() + 1),
        pad(date.get_date()),
        pad(date.get_hours()),
        pad(date.get_minutes()),
        pad(date.get_seconds())
    )
}

fn download_text(filename: &str, content: &str) -> Result<(), String> {
    let blob = web_sys::Blob::new_with_str_sequence(&js_sys::Array::of1(
        &wasm_bindgen::JsValue::from_str(content),
    ))
    .map_err(|e| format!("创建下载文件失败：{e:?}"))?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|e| format!("创建下载链接失败：{e:?}"))?;
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| "浏览器文档不可用".to_string())?;
    let anchor = document
        .create_element("a")
        .map_err(|e| format!("创建下载元素失败：{e:?}"))?
        .dyn_into::<HtmlAnchorElement>()
        .map_err(|_| "下载元素类型错误".to_string())?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    anchor.click();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_bookmark_html(links: &[LinkItem], categories: &[Category]) -> String {
    let mut by_category: HashMap<&str, Vec<&LinkItem>> = HashMap::new();
    for link in links {
        by_category.entry(link.category_id.as_str()).or_default().push(link);
    }

    fn render_category(
        category: &Category,
        children: &[&Category],
        by_category: &HashMap<&str, Vec<&LinkItem>>,
        all_categories: &[Category],
    ) -> String {
        let mut html = format!(
            "<DT><H3>{}</H3><DL><p>\n",
            escape_html(&category.name)
        );
        if let Some(items) = by_category.get(category.id.as_str()) {
            for link in items {
                html.push_str(&format!(
                    "<DT><A HREF=\"{}\">{}</A>\n",
                    escape_html(&link.url),
                    escape_html(&link.title)
                ));
            }
        }
        for child in children {
            let grandchildren = all_categories
                .iter()
                .filter(|c| c.parent_id.as_deref() == Some(child.id.as_str()))
                .collect::<Vec<_>>();
            html.push_str(&render_category(child, &grandchildren, by_category, all_categories));
        }
        html.push_str("</DL><p>\n");
        html
    }

    let roots = categories
        .iter()
        .filter(|c| c.parent_id.as_deref().unwrap_or("").is_empty())
        .collect::<Vec<_>>();
    let mut body = String::new();
    for root in roots {
        let children = categories
            .iter()
            .filter(|c| c.parent_id.as_deref() == Some(root.id.as_str()))
            .collect::<Vec<_>>();
        body.push_str(&render_category(root, &children, &by_category, categories));
    }

    format!(
        r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>F-Nav Bookmarks</TITLE>
<H1>F-Nav Bookmarks</H1>
<DL><p>
{body}</DL><p>
"#
    )
}

async fn read_text_file(file: &web_sys::File) -> Result<String, String> {
    let text = JsFuture::from(file.text())
        .await
        .map_err(|e| format!("读取文件失败：{e:?}"))?;
    text.as_string().ok_or_else(|| "文件内容不是文本".to_string())
}

async fn webdav_call(
    token: &str,
    operation: &str,
    config: &WebDavConfig,
    payload: Option<serde_json::Value>,
    file_name: Option<&str>,
) -> Result<serde_json::Value, String> {
    let body = serde_json::json!({
        "operation": operation,
        "config": config,
        "payload": payload,
        "fileName": file_name,
    });
    let response = Request::post("/api/webdav")
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .json(&body)
        .map_err(|e| format!("WebDAV 请求构造失败：{e}"))?
        .send()
        .await
        .map_err(|e| format!("WebDAV 网络错误：{e}"))?;
    let value = response
        .json::<serde_json::Value>()
        .await
        .map_err(|e| format!("WebDAV 响应解析失败：{e}"))?;
    if !response.ok() || value.get("success").and_then(|v| v.as_bool()) != Some(true) {
        let message = value
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("WebDAV 请求失败");
        return Err(message.to_string());
    }
    Ok(value)
}

fn load_webdav_config() -> WebDavConfig {
    api::local_storage()
        .and_then(|s| s.get_item(WEBDAV_KEY).ok().flatten())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_webdav_config(config: &WebDavConfig) {
    if let Some(storage) = api::local_storage() {
        if let Ok(raw) = serde_json::to_string(config) {
            let _ = storage.set_item(WEBDAV_KEY, &raw);
        }
    }
}

#[component]
pub fn BackupSection(
    links: RwSignal<Vec<LinkItem>>,
    categories: RwSignal<Vec<Category>>,
    token: RwSignal<Option<String>>,
    on_restore: Callback<(Vec<LinkItem>, Vec<Category>)>,
) -> impl IntoView {
    let export_password = RwSignal::new(String::new());
    let import_password = RwSignal::new(String::new());
    let restore_mode = RwSignal::new("merge".to_string());
    let busy = RwSignal::new(false);
    let status = RwSignal::new(None::<(bool, String)>);
    let webdav = RwSignal::new(load_webdav_config());
    let files = RwSignal::new(Vec::<String>::new());
    let list_loaded = RwSignal::new(false);

    let set_ok = Callback::new(move |message: String| status.set(Some((true, message))));
    let set_err = Callback::new(move |message: String| status.set(Some((false, message))));

    let export_json = move |_| {
        let payload = BackupPayload {
            links: links.get_untracked(),
            categories: categories.get_untracked(),
        };
        let result = if export_password.get_untracked().trim().is_empty() {
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
        } else {
            encrypt_backup(&payload, export_password.get_untracked().trim())
                .and_then(|v| serde_json::to_string_pretty(&v).map_err(|e| e.to_string()))
        };
        match result {
            Ok(content) => {
                let name = timestamp_name("cloudnav_backup", "json");
                match download_text(&name, &content) {
                    Ok(()) => set_ok.run("JSON 备份已导出".to_string()),
                    Err(e) => set_err.run(e),
                }
            }
            Err(e) => set_err.run(e),
        }
    };

    let export_html = move |_| {
        let html = render_bookmark_html(&links.get_untracked(), &categories.get_untracked());
        let name = timestamp_name("bookmarks", "html");
        match download_text(&name, &html) {
            Ok(()) => set_ok.run("HTML 书签文件已导出".to_string()),
            Err(e) => set_err.run(e),
        }
    };

    let import_file = move |file: web_sys::File, input: HtmlInputElement| {
        busy.set(true);
        status.set(Some((true, "正在读取备份...".to_string())));
        spawn_local(async move {
            let outcome: Result<BackupPayload, String> = async {
                let text = read_text_file(&file).await?;
                let mut raw = serde_json::from_str::<serde_json::Value>(&text)
                    .map_err(|_| "备份文件不是有效的 JSON".to_string())?;
                if is_encrypted(&raw) {
                    let password = import_password.get_untracked();
                    if password.trim().is_empty() {
                        return Err("该备份已加密，请输入备份密码".to_string());
                    }
                    let encrypted: EncryptedBackup = serde_json::from_value(raw)
                        .map_err(|_| "加密备份格式不正确".to_string())?;
                    raw = decrypt_backup(&encrypted, password.trim())?;
                }
                serde_json::from_value(raw).map_err(|_| "备份缺少 links 或 categories".to_string())
            }
            .await;

            match outcome {
                Ok(payload) => {
                    let mode = restore_mode.get_untracked();
                    let confirmed = window()
                        .and_then(|w| {
                            w.confirm_with_message(&format!(
                                "确定{}导入 {} 个书签、{} 个分类吗？",
                                if mode == "overwrite" { "覆盖" } else { "合并" },
                                payload.links.len(),
                                payload.categories.len()
                            ))
                            .ok()
                        })
                        .unwrap_or(false);
                    if !confirmed {
                        busy.set(false);
                        input.set_value("");
                        return;
                    }

                    let final_payload = if mode == "overwrite" {
                        payload
                    } else {
                        merge_backup(
                            links.get_untracked(),
                            categories.get_untracked(),
                            payload.links,
                            payload.categories,
                        )
                    };
                    let message = if mode == "overwrite" {
                        format!(
                            "已恢复 {} 个书签、{} 个分类",
                            final_payload.links.len(),
                            final_payload.categories.len()
                        )
                    } else {
                        format!(
                            "合并完成：{} 个书签、{} 个分类",
                            final_payload.links.len(),
                            final_payload.categories.len()
                        )
                    };
                    on_restore.run((final_payload.links, final_payload.categories));
                    set_ok.run(message);
                }
                Err(message) => set_err.run(message),
            }
            busy.set(false);
            input.set_value("");
        });
    };

    let save_webdav = move |_| {
        let config = webdav.get_untracked();
        save_webdav_config(&config);
        set_ok.run("WebDAV 配置已保存在当前浏览器".to_string());
    };

    let test_webdav = move |_| {
        let Some(token) = token.get_untracked() else {
            set_err.run("请先登录管理员账号".to_string());
            return;
        };
        let config = webdav.get_untracked();
        busy.set(true);
        spawn_local(async move {
            match webdav_call(&token, "check", &config, None, None).await {
                Ok(_) => set_ok.run("WebDAV 连接成功".to_string()),
                Err(e) => set_err.run(format!("连接失败：{e}")),
            }
            busy.set(false);
        });
    };

    let list_webdav = move |_| {
        let Some(token) = token.get_untracked() else {
            set_err.run("请先登录管理员账号".to_string());
            return;
        };
        let config = webdav.get_untracked();
        busy.set(true);
        spawn_local(async move {
            match webdav_call(&token, "list", &config, None, None).await {
                Ok(value) => {
                    let names = value
                        .get("files")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    files.set(names);
                    list_loaded.set(true);
                    set_ok.run("备份列表已刷新".to_string());
                }
                Err(e) => set_err.run(format!("读取备份失败：{e}")),
            }
            busy.set(false);
        });
    };

    let upload_webdav = move |_| {
        let Some(token) = token.get_untracked() else {
            set_err.run("请先登录管理员账号".to_string());
            return;
        };
        let config = webdav.get_untracked();
        let password = config.backup_password.trim().to_string();
        if password.is_empty() {
            set_err.run("请先填写 WebDAV 备份加密密码".to_string());
            return;
        }
        let payload = BackupPayload {
            links: links.get_untracked(),
            categories: categories.get_untracked(),
        };
        let encrypted = match encrypt_backup(&payload, &password) {
            Ok(v) => v,
            Err(e) => {
                set_err.run(e);
                return;
            }
        };
        let file_name = timestamp_name("cloudnav_backup", "json");
        busy.set(true);
        status.set(Some((true, "正在上传 WebDAV 备份...".to_string())));
        spawn_local(async move {
            let payload_value = serde_json::to_value(encrypted).unwrap_or_default();
            match webdav_call(
                &token,
                "upload",
                &config,
                Some(payload_value),
                Some(&file_name),
            )
            .await
            {
                Ok(_) => set_ok.run(format!("已上传 {file_name}")),
                Err(e) => set_err.run(format!("上传失败：{e}")),
            }
            busy.set(false);
        });
    };

    let restore_cloud_file = Callback::new(move |file_name: String| {
        let Some(token) = token.get_untracked() else {
            set_err.run("请先登录管理员账号".to_string());
            return;
        };
        let config = webdav.get_untracked();
        let password = config.backup_password.trim().to_string();
        let mode = restore_mode.get_untracked();
        if !window()
            .and_then(|w| {
                w.confirm_with_message(&format!("确定{mode}云端备份 {file_name} 吗？"))
                    .ok()
            })
            .unwrap_or(false)
        {
            return;
        }
        busy.set(true);
        status.set(Some((true, "正在下载云端备份...".to_string())));
        spawn_local(async move {
            let result = async {
                let value = webdav_call(
                    &token,
                    "download",
                    &config,
                    None,
                    Some(&file_name),
                )
                .await?;
                let data = value.get("data").cloned().unwrap_or(value);
                let payload: BackupPayload = if is_encrypted(&data) {
                    if password.is_empty() {
                        return Err("请先填写备份密码".to_string());
                    }
                    let encrypted: EncryptedBackup = serde_json::from_value(data)
                        .map_err(|_| "加密备份格式不正确".to_string())?;
                    decrypt_backup(&encrypted, &password)?
                } else {
                    serde_json::from_value(data)
                        .map_err(|_| "备份缺少 links 或 categories".to_string())?
                };
                Ok::<BackupPayload, String>(payload)
            }
            .await;

            match result {
                Ok(payload) => {
                    let final_payload = if mode == "overwrite" {
                        payload
                    } else {
                        merge_backup(
                            links.get_untracked(),
                            categories.get_untracked(),
                            payload.links,
                            payload.categories,
                        )
                    };
                    let count_message = format!(
                        "云端备份已恢复：{} 个书签、{} 个分类",
                        final_payload.links.len(),
                        final_payload.categories.len()
                    );
                    on_restore.run((final_payload.links, final_payload.categories));
                    set_ok.run(count_message);
                }
                Err(e) => set_err.run(e),
            }
            busy.set(false);
        });
    });

    let download_cloud_file = Callback::new(move |file_name: String| {
        let Some(token) = token.get_untracked() else {
            set_err.run("请先登录管理员账号".to_string());
            return;
        };
        let config = webdav.get_untracked();
        busy.set(true);
        status.set(Some((true, "正在下载备份文件...".to_string())));
        spawn_local(async move {
            match webdav_call(&token, "download", &config, None, Some(&file_name)).await {
                Ok(value) => {
                    let data = value.get("data").cloned().unwrap_or(value);
                    match serde_json::to_string_pretty(&data) {
                        Ok(content) => match download_text(&file_name, &content) {
                            Ok(()) => set_ok.run("备份文件已下载".to_string()),
                            Err(e) => set_err.run(e),
                        },
                        Err(e) => set_err.run(format!("备份序列化失败：{e}")),
                    }
                }
                Err(e) => set_err.run(format!("下载失败：{e}")),
            }
            busy.set(false);
        });
    });

    let delete_cloud_file = Callback::new(move |file_name: String| {
        let Some(token) = token.get_untracked() else {
            set_err.run("请先登录管理员账号".to_string());
            return;
        };
        if !window()
            .and_then(|w| {
                w.confirm_with_message(&format!("确定删除云端备份 {file_name} 吗？此操作不可恢复。"))
                    .ok()
            })
            .unwrap_or(false)
        {
            return;
        }
        let config = webdav.get_untracked();
        busy.set(true);
        spawn_local(async move {
            match webdav_call(&token, "delete", &config, None, Some(&file_name)).await {
                Ok(_) => {
                    files.update(|list| list.retain(|name| name != &file_name));
                    set_ok.run("云端备份已删除".to_string());
                }
                Err(e) => set_err.run(format!("删除失败：{e}")),
            }
            busy.set(false);
        });
    });

    view! {
        <section class="settings-section backup-section">
            <h3>"备份、导入与 WebDAV"</h3>

            <div class="backup-block">
                <div class="settings-label">"本地备份"</div>
                <div class="backup-actions">
                    <input
                        type="password"
                        placeholder="导出加密密码（可留空）"
                        prop:value=move || export_password.get()
                        on:input=move |ev| export_password.set(event_target_value(&ev))
                    />
                    <button type="button" class="ghost-btn" on:click=export_json>"导出 JSON"</button>
                    <button type="button" class="ghost-btn" on:click=export_html>"导出 HTML"</button>
                </div>
                <div class="backup-actions">
                    <input
                        type="password"
                        placeholder="导入加密备份密码"
                        prop:value=move || import_password.get()
                        on:input=move |ev| import_password.set(event_target_value(&ev))
                    />
                    <SelectMenu
                        value=restore_mode
                        aria_label="JSON 导入方式"
                        options=Signal::stored(vec![
                            SelectOption::new("merge", "合并导入"),
                            SelectOption::new("overwrite", "覆盖导入"),
                        ])
                    />
                    <label class="primary-btn file-button">
                        "选择 JSON 导入"
                        <input
                            type="file"
                            accept=".json,application/json"
                            class="hidden-file"
                            on:change=move |ev| {
                                let input = event_target::<HtmlInputElement>(&ev);
                                if let Some(file) = input.files().and_then(|files| files.get(0)) {
                                    import_file(file, input);
                                }
                            }
                        />
                    </label>
                </div>
            </div>

            <div class="backup-block">
                <label class="webdav-toggle">
                    <input
                        type="checkbox"
                        prop:checked=move || webdav.get().enabled
                        on:change=move |ev| {
                            let checked = event_target::<web_sys::HtmlInputElement>(&ev).checked();
                            webdav.update(|c| c.enabled = checked);
                        }
                    />
                    <span>"启用 WebDAV（坚果云 / InfiniCloud 等）"</span>
                </label>
                <div class="backup-grid">
                    <input
                        placeholder="https://dav.example.com/dav/"
                        prop:value=move || webdav.get().url
                        on:input=move |ev| webdav.update(|c| c.url = event_target_value(&ev))
                    />
                    <input
                        placeholder="备份路径，如 fnav/backups"
                        prop:value=move || webdav.get().path
                        on:input=move |ev| webdav.update(|c| c.path = event_target_value(&ev))
                    />
                    <input
                        placeholder="用户名"
                        prop:value=move || webdav.get().username
                        on:input=move |ev| webdav.update(|c| c.username = event_target_value(&ev))
                    />
                    <input
                        type="password"
                        placeholder="WebDAV 应用密码"
                        prop:value=move || webdav.get().password
                        on:input=move |ev| webdav.update(|c| c.password = event_target_value(&ev))
                    />
                    <input
                        type="password"
                        placeholder="备份加密密码"
                        prop:value=move || webdav.get().backup_password
                        on:input=move |ev| webdav.update(|c| c.backup_password = event_target_value(&ev))
                    />
                </div>
                <div class="backup-actions wrap">
                    <button type="button" class="ghost-btn" disabled=move || busy.get() on:click=save_webdav>"保存配置"</button>
                    <button type="button" class="ghost-btn" disabled=move || busy.get() on:click=test_webdav>"测试连接"</button>
                    <button type="button" class="ghost-btn" disabled=move || busy.get() on:click=list_webdav>"加载备份"</button>
                    <button type="button" class="primary-btn" disabled=move || busy.get() on:click=upload_webdav>"立即加密备份"</button>
                </div>

                {move || list_loaded.get().then(|| {
                    view! {
                        <div class="webdav-files">
                            {move || if files.get().is_empty() {
                                view! { <div class="settings-hint">"暂无符合命名规则的云端备份"</div> }.into_any()
                            } else {
                                view! {
                                    <div>
                                        {files.get().into_iter().map(|name| {
                                            let download_name = name.clone();
                                            let restore_name = name.clone();
                                            let delete_name = name.clone();
                                            view! {
                                                <div class="webdav-file-row">
                                                    <span class="webdav-name">{name.clone()}</span>
                                                    <SelectMenu
                                                        value=restore_mode
                                                        aria_label="云端备份恢复方式"
                                                        options=Signal::stored(vec![
                                                            SelectOption::new("merge", "合并"),
                                                            SelectOption::new("overwrite", "覆盖"),
                                                        ])
                                                    />
                                                    <button type="button" class="ghost-btn" on:click=move |_| download_cloud_file.run(download_name.clone())>"下载"</button>
                                                    <button type="button" class="ghost-btn" on:click=move |_| restore_cloud_file.run(restore_name.clone())>"恢复"</button>
                                                    <button type="button" class="danger-text-btn" on:click=move |_| delete_cloud_file.run(delete_name.clone())>"删除"</button>
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                }.into_any()
                            }}
                        </div>
                    }
                })}
            </div>

            {move || status.get().map(|(ok, message)| {
                view! { <div class=if ok { "backup-msg ok" } else { "backup-msg error" }>{message}</div> }
            })}
        </section>
    }
}

#[component]
pub fn ExtensionSection() -> impl IntoView {
    let origin = window()
        .and_then(|browser_window| browser_window.location().origin().ok())
        .unwrap_or_default();

    view! {
        <section class="settings-section extension-section">
            <h3>"浏览器扩展"</h3>
            <div class="backup-block">
                <div class="settings-label">"在浏览器中快速保存书签"</div>
                <p class="settings-hint">
                    "支持 Chrome、Edge、Firefox 等浏览器。安装后可直接保存当前网页、选择分类，并查看分类下已有书签。"
                </p>

                <div class="extension-actions">
                    <a
                        class="primary-btn extension-link-btn"
                        href="https://chromewebstore.google.com/detail/nepjakfedadjkpjpideoaobngonilmoi"
                        target="_blank"
                        rel="noopener noreferrer"
                    >
                        "Chrome 商店安装"
                    </a>
                    <a
                        class="ghost-btn extension-link-btn"
                        href="https://addons.mozilla.org/zh-CN/firefox/addon/favorite-assistant/"
                        target="_blank"
                        rel="noopener noreferrer"
                    >
                        "Firefox 附加组件"
                    </a>
                    <a
                        class="ghost-btn extension-link-btn"
                        href="https://github.com/kinga-a/Fnav/tree/rust-edgeone/browser-extension"
                        target="_blank"
                        rel="noopener noreferrer"
                    >
                        "源码与开发者模式安装"
                    </a>
                </div>

                <ol class="extension-steps">
                    <li>
                        "打开扩展设置，服务地址填写 "
                        <code class="selectable-code">{origin.clone()}</code>
                        "，管理密码与本站登录密码相同。"
                    </li>
                    <li>"扩展使用独立的 extension 登录会话，保存书签时不会把当前网页登录态踢下线。"</li>
                    <li>
                        "若浏览器拦截扩展请求，可在 EdgeOne 环境变量配置 "
                        <code class="selectable-code">ALLOWED_EXTENSION_IDS</code>
                        "；仅本机调试时可临时设为 "
                        <code class="selectable-code">*</code>
                        "，正式使用建议改回扩展 ID 白名单。"
                    </li>
                </ol>
            </div>
        </section>
    }
}

#[component]
pub fn SecuritySection(token: RwSignal<Option<String>>) -> impl IntoView {
    let enabled = RwSignal::new(None::<bool>);
    let busy = RwSignal::new(false);
    let message = RwSignal::new(None::<(bool, String)>);
    let stage = RwSignal::new("idle".to_string());
    let secret = RwSignal::new(String::new());
    let otpauth = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let recovery = RwSignal::new(String::new());

    Effect::new(move |_| {
        let current = token.get();
        if current.is_none() {
            enabled.set(None);
            return;
        }
        spawn_local(async move {
            if let Ok(auth) = api::check_auth(&current).await {
                enabled.set(auth.totp_enabled);
            }
        });
    });

    let setup = move |_| {
        let Some(token) = token.get_untracked() else { return };
        busy.set(true);
        spawn_local(async move {
            let result = Request::post("/api/auth")
                .header("Content-Type", "application/json")
                .header("Authorization", &format!("Bearer {token}"))
                .json(&serde_json::json!({"action": "totp-setup"}))
                .unwrap()
                .send()
                .await;
            match result {
                Ok(response) => {
                    let value = response.json::<serde_json::Value>().await.unwrap_or_default();
                    if response.ok() {
                        secret.set(value.get("secret").and_then(|v| v.as_str()).unwrap_or("").to_string());
                        otpauth.set(value.get("otpauth").and_then(|v| v.as_str()).unwrap_or("").to_string());
                        stage.set("setup".to_string());
                    } else {
                        message.set(Some((false, value.get("error").and_then(|v| v.as_str()).unwrap_or("生成密钥失败").to_string())));
                    }
                }
                Err(e) => message.set(Some((false, e.to_string()))),
            }
            busy.set(false);
        });
    };

    let activate = move |_| {
        let Some(token) = token.get_untracked() else { return };
        let code_value = code.get_untracked();
        if code_value.len() != 6 {
            message.set(Some((false, "请输入 6 位动态码".to_string())));
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let response = Request::post("/api/auth")
                .header("Content-Type", "application/json")
                .header("Authorization", &format!("Bearer {token}"))
                .json(&serde_json::json!({"action": "totp-activate", "code": code_value}))
                .unwrap()
                .send()
                .await;
            match response {
                Ok(res) => {
                    let value = res.json::<serde_json::Value>().await.unwrap_or_default();
                    if res.ok() {
                        enabled.set(Some(true));
                        stage.set("recovery".to_string());
                        recovery.set(value.get("recovery").and_then(|v| v.as_str()).unwrap_or("").to_string());
                        message.set(Some((true, "两步验证已开启".to_string())));
                    } else {
                        message.set(Some((false, value.get("error").and_then(|v| v.as_str()).unwrap_or("验证失败").to_string())));
                    }
                }
                Err(e) => message.set(Some((false, e.to_string()))),
            }
            busy.set(false);
        });
    };

    let disable = move |_| {
        let Some(token) = token.get_untracked() else { return };
        if !window().and_then(|w| w.confirm_with_message("确定关闭两步验证吗？").ok()).unwrap_or(false) {
            return;
        }
        busy.set(true);
        spawn_local(async move {
            let response = Request::post("/api/auth")
                .header("Content-Type", "application/json")
                .header("Authorization", &format!("Bearer {token}"))
                .json(&serde_json::json!({"action": "totp-disable"}))
                .unwrap()
                .send()
                .await;
            if let Ok(res) = response {
                if res.ok() {
                    enabled.set(Some(false));
                    stage.set("idle".to_string());
                    secret.set(String::new());
                    otpauth.set(String::new());
                    code.set(String::new());
                    recovery.set(String::new());
                    message.set(Some((true, "两步验证已关闭".to_string())));
                }
            }
            busy.set(false);
        });
    };

    view! {
        <section class="settings-section">
            <h3>"两步验证"</h3>
            {move || match enabled.get() {
                Some(true) => view! {
                    <div class="settings-row">
                        <div>
                            <div class="settings-label">"TOTP 已开启"</div>
                            <div class="settings-hint">"登录时需要输入验证器动态码或恢复码"</div>
                        </div>
                        <button type="button" class="danger-btn" disabled=move || busy.get() on:click=disable>"关闭"</button>
                    </div>
                }.into_any(),
                Some(false) => match stage.get().as_str() {
                    "setup" => view! {
                        <div class="totp-box">
                            <p class="settings-hint">"在验证器中手动添加账户并粘贴密钥，然后输入 6 位动态码确认。"</p>
                            <code class="selectable-code">{move || secret.get()}</code>
                            <code class="selectable-code small">{move || otpauth.get()}</code>
                            <input
                                inputmode="numeric"
                                maxlength="6"
                                placeholder="6 位动态码"
                                prop:value=move || code.get()
                                on:input=move |ev| code.set(event_target_value(&ev))
                            />
                            <div class="backup-actions">
                                <button type="button" class="primary-btn" disabled=move || busy.get() on:click=activate>"确认开启"</button>
                                <button type="button" class="ghost-btn" on:click=move |_| stage.set("idle".to_string())>"取消"</button>
                            </div>
                        </div>
                    }.into_any(),
                    "recovery" => view! {
                        <div class="totp-box">
                            <div class="settings-label">"请保存一次性恢复码"</div>
                            <code class="selectable-code">{move || recovery.get()}</code>
                            <p class="settings-hint">"恢复码用于手机丢失时登录；使用后会自动轮换。"</p>
                            <button type="button" class="primary-btn" on:click=move |_| stage.set("idle".to_string())>"我已保存"</button>
                        </div>
                    }.into_any(),
                    _ => view! {
                        <div class="settings-row">
                            <div>
                                <div class="settings-label">"未开启 TOTP"</div>
                                <div class="settings-hint">"使用验证器 App 为管理员登录增加一层保护"</div>
                            </div>
                            <button type="button" class="primary-btn" disabled=move || busy.get() on:click=setup>"开启"</button>
                        </div>
                    }.into_any(),
                },
                None => view! { <div class="settings-hint">"登录后可管理两步验证"</div> }.into_any(),
            }}
            {move || message.get().map(|(ok, text)| {
                view! { <div class=if ok { "backup-msg ok" } else { "backup-msg error" }>{text}</div> }
            })}
        </section>
    }
}
