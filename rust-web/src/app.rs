use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::window;

use crate::api::{self, SaveError};
use crate::features::{BackupSection, ExtensionSection, SecuritySection};
use crate::select_menu::{SelectMenu, SelectOption};
use crate::types::{CacheData, Category, LinkItem};
use serde_json::{json, Value};

const CARD_VIEW_KEY: &str = "fnav_card_view";
const THEME_KEY: &str = "fnav_theme";
const SUBCATEGORY_LAYOUT_KEY: &str = "fnav_subcategory_layout";
const SEARCH_ENGINE_KEY: &str = "fnav_search_engine";
const CUSTOM_SEARCH_URL_KEY: &str = "fnav_custom_search_url";
const SITE_ICON_KEY: &str = "fnav_site_icon";
const SITE_NAME_KEY: &str = "fnav_site_name";
const DEFAULT_SITE_NAME: &str = "F-Nav";

fn initial_card_view() -> String {
    api::local_storage()
        .and_then(|storage| storage.get_item(CARD_VIEW_KEY).ok().flatten())
        .filter(|mode| mode == "compact" || mode == "detailed")
        .unwrap_or_else(|| "detailed".to_string())
}

fn initial_theme() -> String {
    api::local_storage()
        .and_then(|storage| storage.get_item(THEME_KEY).ok().flatten())
        .filter(|theme| theme == "light" || theme == "dark")
        .unwrap_or_else(|| "light".to_string())
}

fn initial_preference(key: &str, allowed: &[&str], fallback: &str) -> String {
    api::local_storage()
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .filter(|value| allowed.contains(&value.as_str()))
        .unwrap_or_else(|| fallback.to_string())
}

fn initial_text_preference(key: &str) -> String {
    api::local_storage()
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .unwrap_or_default()
}

const SEARCH_ENGINES: &[(&str, &str, &str)] = &[
    ("internal", "站内搜索", ""),
    ("google", "Google", "https://www.google.com/search?q="),
    ("bing", "Bing", "https://www.bing.com/search?q="),
    ("baidu", "百度", "https://www.baidu.com/s?wd="),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    ("custom", "自定义", ""),
];

async fn process_site_icon(file: &web_sys::File) -> Result<String, String> {
    if file.size() > 15.0 * 1024.0 * 1024.0 {
        return Err("图片不能超过 15MB".to_string());
    }

    let object_url = web_sys::Url::create_object_url_with_blob(file.as_ref())
        .map_err(|_| "无法读取图片文件".to_string())?;

    let process_result = async {
        let image = web_sys::HtmlImageElement::new()
            .map_err(|_| "当前浏览器不支持图片处理".to_string())?;
        image.set_src(&object_url);

        let decode_promise = image.decode();
        JsFuture::from(decode_promise)
            .await
            .map_err(|_| "图片加载失败，请更换图片".to_string())?;

        let source_width = image.natural_width();
        let source_height = image.natural_height();
        if source_width == 0 || source_height == 0 {
            return Err("图片尺寸无效".to_string());
        }

        let source_side = source_width.min(source_height) as f64;
        let source_x = (source_width as f64 - source_side) / 2.0;
        let source_y = (source_height as f64 - source_side) / 2.0;
        let output_size = 128_f64;

        let document = window()
            .and_then(|browser_window| browser_window.document())
            .ok_or_else(|| "无法创建图片画布".to_string())?;
        let canvas = document
            .create_element("canvas")
            .map_err(|_| "当前浏览器不支持图片压缩".to_string())?
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .map_err(|_| "图片画布初始化失败".to_string())?;
        canvas.set_width(output_size as u32);
        canvas.set_height(output_size as u32);

        let context = canvas
            .get_context("2d")
            .map_err(|_| "无法创建图片画布".to_string())?
            .ok_or_else(|| "无法创建图片画布".to_string())?
            .dyn_into::<web_sys::CanvasRenderingContext2d>()
            .map_err(|_| "图片画布初始化失败".to_string())?;

        context.clear_rect(0.0, 0.0, output_size, output_size);
        context
            .draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                &image,
                source_x,
                source_y,
                source_side,
                source_side,
                0.0,
                0.0,
                output_size,
                output_size,
            )
            .map_err(|_| "图片裁剪失败".to_string())?;

        canvas
            .to_data_url_with_type("image/png")
            .map_err(|_| "图标导出失败".to_string())
    }
    .await;

    let _ = web_sys::Url::revoke_object_url(&object_url);
    process_result
}

fn extract_site_icon(configs: &Value) -> Option<String> {
    // website 段存在图标字段时，空字符串也是有效状态：表示管理员已恢复默认，
    // 需要用它覆盖本机旧 data URL，而不是继续保留 localStorage 中的图标。
    if let Some(website) = configs.get("website") {
        if let Some(value) = website
            .get("faviconUrl")
            .or_else(|| website.get("siteIcon"))
        {
            return Some(value.as_str().unwrap_or_default().trim().to_string());
        }
    }

    // 兼容旧配置：仅当 website 没有显式图标字段时，才回退到 ai.faviconUrl。
    configs
        .get("ai")
        .and_then(|ai| ai.get("faviconUrl"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|icon| !icon.is_empty())
        .map(ToOwned::to_owned)
}

fn extract_site_name(configs: &Value) -> Option<String> {
    // 与站点图标相同：website 段显式返回空字符串时，表示恢复默认名称。
    if let Some(website) = configs.get("website") {
        if let Some(value) = website
            .get("title")
            .or_else(|| website.get("siteName"))
            .or_else(|| website.get("navigationName"))
        {
            return Some(value.as_str().unwrap_or_default().trim().to_string());
        }
    }

    // 兼容旧 React 配置；website 没有显式名称字段时才回退到 ai 段。
    configs
        .get("ai")
        .and_then(|ai| {
            ai.get("websiteTitle")
                .or_else(|| ai.get("navigationName"))
        })
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
}

fn display_site_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        DEFAULT_SITE_NAME.to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_remote_site_icon(value: &str) -> bool {
    let value = value.trim();
    value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("//")
        || value.starts_with('/')
}

fn is_apple_raster_icon(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    if value.starts_with("data:image/png")
        || value.starts_with("data:image/jpeg")
        || value.starts_with("data:image/jpg")
    {
        return true;
    }

    let path = value.split(['?', '#']).next().unwrap_or_default();
    path.ends_with(".png") || path.ends_with(".jpg") || path.ends_with(".jpeg")
}

fn apple_icon_href(icon: &str) -> String {
    let icon = icon.trim();
    if icon.is_empty() || !is_apple_raster_icon(icon) {
        "/apple-touch-icon.png".to_string()
    } else {
        icon.to_string()
    }
}

#[derive(Debug, Clone)]
struct LinkFormInput {
    id: Option<String>,
    title: String,
    url: String,
    description: String,
    category_id: String,
    is_private: bool,
    pinned: bool,
    icon: Option<String>,
    icon_type: String,
    keep_open: bool,
}

#[derive(Clone, Copy)]
struct BatchSelection {
    active: RwSignal<bool>,
    selected_ids: RwSignal<HashSet<String>>,
    toggle: Callback<String>,
}

#[component]
fn LinkCard(
    link: LinkItem,
    view_mode: RwSignal<String>,
    auth_token: RwSignal<Option<String>>,
    on_manage: Callback<String>,
    #[prop(optional)] batch: Option<BatchSelection>,
) -> impl IntoView {
    let icon = link
        .icon
        .clone()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let initial = link
        .title
        .chars()
        .next()
        .unwrap_or('?')
        .to_string();
    let description = link.description.clone().unwrap_or_default();
    let host = link
        .url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string();
    let context_id = link.id.clone();
    let selected_id = link.id.clone();
    let check_id = link.id.clone();
    let click_id = link.id.clone();
    let touch_id = link.id.clone();
    let press_timer = StoredValue::new(None::<i32>);
    let press_start = StoredValue::new((0_i32, 0_i32));
    let long_pressed = StoredValue::new(false);

    let clear_press_timer = move || {
        if let Some(Some(timer_id)) = press_timer.try_get_value() {
            if let Some(window) = window() {
                window.clear_timeout_with_handle(timer_id);
            }
        }
        press_timer.set_value(None);
    };

    view! {
        <div
            class=move || {
                let mut classes = vec!["link-card"];
                if view_mode.get() == "compact" {
                    classes.push("compact");
                } else {
                    classes.push("detailed");
                }
                if link.is_private.unwrap_or(false) {
                    classes.push("is-private");
                }
                if let Some(batch) = batch {
                    if batch.active.get() {
                        classes.push("batch-selectable");
                        if batch.selected_ids.get().contains(&selected_id) {
                            classes.push("batch-selected");
                        }
                    }
                }
                classes.join(" ")
            }
            on:contextmenu=move |event| {
                if batch.is_some_and(|batch| batch.active.get_untracked())
                    || auth_token.get_untracked().is_none()
                {
                    return;
                }
                event.prevent_default();
                on_manage.run(context_id.clone());
            }
            on:pointerdown=move |event| {
                if batch.is_some_and(|batch| batch.active.get_untracked())
                    || auth_token.get_untracked().is_none()
                    || event.pointer_type() != "touch"
                {
                    return;
                }
                let x = event.client_x();
                let y = event.client_y();
                let id = touch_id.clone();
                press_start.set_value((x, y));
                long_pressed.set_value(false);
                clear_press_timer();

                let callback = Closure::once(move || {
                    long_pressed.set_value(true);
                    on_manage.run(id);
                });
                if let Some(window) = window() {
                    if let Ok(timer_id) = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                        callback.as_ref().unchecked_ref(),
                        550,
                    ) {
                        press_timer.set_value(Some(timer_id));
                    }
                }
                callback.forget();
            }
            on:pointerup=move |_| clear_press_timer()
            on:pointercancel=move |_| clear_press_timer()
            on:pointermove=move |event| {
                if event.pointer_type() != "touch" {
                    return;
                }
                if press_timer.try_get_value().flatten().is_some() {
                    let (start_x, start_y) = press_start.get_value();
                    let delta_x = (event.client_x() - start_x).abs();
                    let delta_y = (event.client_y() - start_y).abs();
                    if delta_x > 10 || delta_y > 10 {
                        clear_press_timer();
                    }
                }
            }
        >
            {move || {
                let Some(batch) = batch else {
                    return ().into_any();
                };
                if !batch.active.get() {
                    return ().into_any();
                }
                let toggle_id = check_id.clone();
                let checked_id = check_id.clone();
                view! {
                    <span class="batch-check" aria-hidden="true">
                        <input
                            type="checkbox"
                            aria-label="选择书签"
                            prop:checked=move || batch.selected_ids.get().contains(&checked_id)
                            on:click=move |event| event.stop_propagation()
                            on:change=move |_| batch.toggle.run(toggle_id.clone())
                        />
                    </span>
                }
                .into_any()
            }}
            {link.is_private.unwrap_or(false).then(|| view! {
                <span class="private-lock card-private-lock" title="私人书签" aria-label="私人书签"></span>
            })}
            <a
                class="link-main"
                href=api::safe_bookmark_url(&link.url)
                    .unwrap_or_else(|| "about:blank#blocked".to_string())
                target="_blank"
                rel="noreferrer noopener"
                on:click=move |event| {
                    if let Some(batch) = batch {
                        if batch.active.get_untracked() {
                            event.prevent_default();
                            event.stop_propagation();
                            batch.toggle.run(click_id.clone());
                            return;
                        }
                    }
                    if long_pressed.get_value() {
                        event.prevent_default();
                        event.stop_propagation();
                        long_pressed.set_value(false);
                    }
                }
            >
                <div class="link-icon">
                    {match icon {
                        Some(src) => view! { <img src=src alt="" loading="lazy" /> }.into_any(),
                        None => view! { <span>{initial}</span> }.into_any(),
                    }}
                </div>
                <div class="link-text">
                    <div class="link-title-line">
                        <span class="link-title">{link.title}</span>
                    </div>
                    {(!description.is_empty()).then(|| view! {
                        <div class="link-desc">{description.clone()}</div>
                    })}
                    <div class="link-url">{host}</div>
                </div>
            </a>
        </div>
    }
}

fn normalize_site_url(raw: &str) -> String {
    let value = raw.trim();
    if value.starts_with("http://") || value.starts_with("https://") {
        value.to_string()
    } else {
        format!("https://{value}")
    }
}

fn has_explicit_url_scheme(value: &str) -> bool {
    let Some(scheme_end) = value.find("://") else {
        return false;
    };
    let scheme = &value[..scheme_end];
    let mut chars = scheme.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

// Keep this aligned with src/utils/urlDuplicate.ts in the React version.
fn normalize_url_for_dedup(raw: &str) -> String {
    let trimmed = raw.trim();
    let value = if has_explicit_url_scheme(trimmed) {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };

    match web_sys::Url::new(&value) {
        Ok(url) => {
            let hostname = url.hostname().to_lowercase();
            let _ = url.set_hostname(&hostname);

            let protocol = url.protocol();
            let port = url.port();
            if (protocol == "https:" && port == "443")
                || (protocol == "http:" && port == "80")
            {
                let _ = url.set_port("");
            }

            let mut href = url.href();
            if url.pathname() == "/"
                && url.search().is_empty()
                && url.hash().is_empty()
                && href.ends_with('/')
            {
                href.pop();
            }
            href
        }
        Err(_) => value.to_lowercase(),
    }
}

fn site_origin_and_domain(raw_url: &str) -> (String, String) {
    let normalized = normalize_site_url(raw_url);
    let without_scheme = normalized
        .strip_prefix("https://")
        .or_else(|| normalized.strip_prefix("http://"))
        .unwrap_or(&normalized);
    let host = without_scheme.split(['/', '?', '#']).next().unwrap_or(without_scheme);
    let scheme = if normalized.starts_with("http://") { "http" } else { "https" };
    (format!("{scheme}://{host}"), host.to_string())
}

fn icon_url_for_source(source: &str, raw_url: &str) -> Option<String> {
    if raw_url.trim().is_empty() || source == "letter" {
        return None;
    }
    let normalized = normalize_site_url(raw_url);
    let (origin, domain) = site_origin_and_domain(&normalized);
    match source {
        "google" => Some(format!(
            "https://www.google.com/s2/favicons?domain={domain}&sz=128"
        )),
        "favicon" => Some(format!("{origin}/favicon.ico")),
        "xinac" => Some(format!(
            "https://api.xinac.net/icon/?url={}",
            js_sys::encode_uri_component(&normalized)
        )),
        _ => None,
    }
}

fn detect_icon_source(link: &LinkItem) -> String {
    if let Some(icon_type) = link.icon_type.as_deref() {
        let mapped = match icon_type {
            "google" => Some("google"),
            "xinac" => Some("xinac"),
            "origin" | "favicon" => Some("favicon"),
            "none" | "letter" => Some("letter"),
            _ => None,
        };
        if let Some(source) = mapped {
            return source.to_string();
        }
    }

    let Some(icon) = link.icon.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return "letter".to_string();
    };

    if icon.contains("google.com/s2/favicons") || icon.contains("/api/favicon?domain=") {
        "google".to_string()
    } else if icon.contains("api.xinac.net/icon") {
        "xinac".to_string()
    } else if icon.contains("/favicon.ico") {
        "favicon".to_string()
    } else {
        "custom".to_string()
    }
}

#[component]
fn LinkForm(
    categories: Vec<Category>,
    default_category: String,
    initial: Option<LinkItem>,
    on_submit: Callback<LinkFormInput, Result<(), String>>,
    on_cancel: Callback<()>,
    on_delete: Option<Callback<String>>,
    dirty_state: RwSignal<bool>,
) -> impl IntoView {
    let editing_id = initial.as_ref().map(|link| link.id.clone());
    let initial_title = initial.as_ref().map(|link| link.title.clone()).unwrap_or_default();
    let initial_url = initial.as_ref().map(|link| link.url.clone()).unwrap_or_default();
    let initial_description = initial
        .as_ref()
        .and_then(|link| link.description.clone())
        .unwrap_or_default();
    let preferred_category_id = initial
        .as_ref()
        .map(|link| link.category_id.clone())
        .unwrap_or_else(|| default_category.clone());
    let category_options = category_select_options(&categories);
    let initial_category_id = if category_options
        .iter()
        .any(|option| option.value == preferred_category_id)
    {
        preferred_category_id
    } else {
        category_options
            .first()
            .map(|option| option.value.clone())
            .unwrap_or(preferred_category_id)
    };
    let initial_is_private = initial
        .as_ref()
        .and_then(|link| link.is_private)
        .unwrap_or(false);
    let initial_is_pinned = initial
        .as_ref()
        .and_then(|link| link.pinned)
        .unwrap_or(false);
    let initial_source = initial
        .as_ref()
        .map(detect_icon_source)
        .unwrap_or_else(|| "xinac".to_string());

    let title = RwSignal::new(initial_title.clone());
    let url = RwSignal::new(initial_url.clone());
    let description = RwSignal::new(initial_description.clone());
    let category_id = RwSignal::new(initial_category_id.clone());
    let is_private = RwSignal::new(initial_is_private);
    let is_pinned = RwSignal::new(initial_is_pinned);
    let source = RwSignal::new(initial_source.clone());
    let existing_icon = initial
        .as_ref()
        .and_then(|link| link.icon.clone())
        .unwrap_or_default();
    let is_editing = editing_id.is_some();
    let preview_icon = existing_icon.clone();
    let submit_icon = existing_icon;
    let submit_id = editing_id.clone();
    let extracting_metadata = RwSignal::new(false);
    let metadata_message = RwSignal::new(None::<(String, bool)>);
    let batch_mode = RwSignal::new(false);
    let show_qr = RwSignal::new(false);

    let qr_code_src = Memo::new(move |_| {
        if !show_qr.get() {
            return None;
        }
        let raw_url = url.get().trim().to_string();
        if raw_url.is_empty() {
            return Some(Err("请先填写链接地址，再生成二维码。".to_string()));
        }

        let code = match qrcode::QrCode::new(raw_url.as_bytes()) {
            Ok(code) => code,
            Err(error) => return Some(Err(format!("二维码生成失败：{error}"))),
        };
        let width = code.width();
        let cell_size = 8;
        let margin = 4;
        let canvas_size = (width + margin * 2) * cell_size;
        let mut rects = String::new();

        for y in 0..width {
            for x in 0..width {
                if code[(x, y)] == qrcode::Color::Dark {
                    let x_pos = (x + margin) * cell_size;
                    let y_pos = (y + margin) * cell_size;
                    rects.push_str(&format!(
                        "<rect x=\"{x_pos}\" y=\"{y_pos}\" width=\"{cell_size}\" height=\"{cell_size}\"/>"
                    ));
                }
            }
        }

        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {canvas_size} {canvas_size}\" width=\"240\" height=\"240\" shape-rendering=\"crispEdges\"><rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>{rects}</svg>"
        );
        let encoded = js_sys::encode_uri_component(&svg)
            .as_string()
            .unwrap_or_default();
        Some(Ok(format!(
            "data:image/svg+xml;charset=utf-8,{encoded}"
        )))
    });

    Effect::new(move |_| {
        let is_dirty = title.get() != initial_title
            || url.get() != initial_url
            || description.get() != initial_description
            || category_id.get() != initial_category_id
            || is_private.get() != initial_is_private
            || is_pinned.get() != initial_is_pinned
            || source.get() != initial_source;
        dirty_state.set(is_dirty);
    });

    let extract_description = move |_| {
        if extracting_metadata.get_untracked() {
            return;
        }

        let raw_url = url.get().trim().to_string();
        if raw_url.is_empty() {
            metadata_message.set(Some(("请先填写链接地址，再提取描述。".to_string(), true)));
            return;
        }

        extracting_metadata.set(true);
        metadata_message.set(None);
        spawn_local(async move {
            match api::fetch_link_metadata(&raw_url).await {
                Ok(metadata) => {
                    let description_value = metadata
                        .description
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    if description_value.is_empty() {
                        metadata_message.set(Some((
                            "该网页没有提供可提取的描述信息。".to_string(),
                            false,
                        )));
                    } else {
                        description.set(description_value);
                        metadata_message
                            .set(Some(("已提取网页描述，可继续编辑。".to_string(), false)));
                    }
                }
                Err(error) => metadata_message.set(Some((error, true))),
            }
            extracting_metadata.set(false);
        });
    };

    let icon_preview = Memo::new(move |_| {
        if source.get() == "custom" {
            Some(preview_icon.clone()).filter(|value| !value.trim().is_empty())
        } else {
            icon_url_for_source(&source.get(), &url.get())
        }
    });

    let submit = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let title_value = title.get().trim().to_string();
        let url_value = url.get().trim().to_string();
        if title_value.is_empty() || url_value.is_empty() {
            return;
        }
        let icon_type = source.get();
        let icon = if icon_type == "custom" {
            Some(submit_icon.clone()).filter(|value| !value.trim().is_empty())
        } else {
            icon_url_for_source(&icon_type, &url_value)
        };
        let keep_open = batch_mode.get() && !is_editing;
        if let Err(message) = on_submit.run(LinkFormInput {
            id: submit_id.clone(),
            title: title_value,
            url: url_value,
            description: description.get().trim().to_string(),
            category_id: category_id.get(),
            is_private: is_private.get(),
            pinned: is_pinned.get(),
            icon,
            icon_type,
            keep_open,
        }) {
            metadata_message.set(Some((message, true)));
            return;
        }

        if keep_open {
            title.set(String::new());
            url.set(String::new());
            description.set(String::new());
            is_private.set(false);
            is_pinned.set(false);
            metadata_message.set(Some((
                "已保存，可继续添加下一条。".to_string(),
                false,
            )));
        }
    });

    let request_delete = Callback::new(move |_: ()| {
        let Some(delete_id) = editing_id.clone() else {
            return;
        };
        let confirmed = window()
            .and_then(|w| w.confirm_with_message("确定删除这个书签吗？").ok())
            .unwrap_or(false);
        if confirmed {
            if let Some(callback) = on_delete {
                callback.run(delete_id);
            }
        }
    });

    view! {
        {move || if show_qr.get() {
            let qr_title = title.get().trim().to_string();
            let qr_url = url.get().trim().to_string();
            let qr_title_text = if qr_title.is_empty() {
                "未命名书签".to_string()
            } else {
                qr_title.clone()
            };
            let qr_url_text = qr_url.clone();
            view! {
                <div class="qr-panel">
                    <div class="link-form-head">
                        <div class="form-title">"链接二维码"</div>
                        <button
                            type="button"
                            class="modal-close link-form-close"
                            aria-label="关闭二维码"
                            on:click=move |_| on_cancel.run(())
                        ></button>
                    </div>
                    <div class="qr-body">
                        <h4 title=qr_title>{qr_title_text}</h4>
                        <p title=qr_url>{qr_url_text}</p>
                        {move || match qr_code_src.get() {
                            Some(Ok(src)) => view! {
                                <img class="qr-image" src=src alt="链接二维码" />
                            }.into_any(),
                            Some(Err(message)) => view! {
                                <div class="qr-message is-error">{message}</div>
                            }.into_any(),
                            None => view! {
                                <div class="qr-message">"正在生成二维码…"</div>
                            }.into_any(),
                        }}
                    </div>
                    <div class="form-actions qr-actions">
                        <button type="button" class="ghost-btn" on:click=move |_| show_qr.set(false)>
                            "返回编辑"
                        </button>
                        <button type="button" class="primary-btn" on:click=move |_| on_cancel.run(())>
                            "关闭"
                        </button>
                    </div>
                </div>
            }.into_any()
        } else {
            view! {
        <form class="add-form link-edit-form" on:submit=move |ev| submit.run(ev)>
            <div class="link-form-head">
                <div class="form-title title-with-delete">
                    <span>{if is_editing { "编辑链接" } else { "添加新链接" }}</span>
                    {is_editing.then(|| view! {
                        <button
                            type="button"
                            class="title-delete-btn"
                            title="删除书签"
                            on:click=move |_| request_delete.run(())
                        >
                            <span class="title-delete-icon" aria-hidden="true"></span>
                            "删除"
                        </button>
                    })}
                </div>
                <div class="link-head-actions">
                    <button
                        type="button"
                        class=move || if is_pinned.get() { "head-chip is-active pin-chip" } else { "head-chip pin-chip" }
                        aria-pressed=move || is_pinned.get().to_string()
                        title=move || if is_pinned.get() { "取消置顶" } else { "置顶" }
                        on:click=move |_| is_pinned.update(|value| *value = !*value)
                    >
                        <span class="head-chip-icon pin-icon" aria-hidden="true"></span>
                        <span>"置顶"</span>
                    </button>
                    <button
                        type="button"
                        class=move || if is_private.get() { "head-chip is-active private-chip" } else { "head-chip private-chip" }
                        aria-pressed=move || is_private.get().to_string()
                        title=move || if is_private.get() { "取消私人书签" } else { "设为私人书签" }
                        on:click=move |_| is_private.update(|value| *value = !*value)
                    >
                        <span class="head-chip-icon lock-icon" aria-hidden="true"></span>
                        <span>"私人"</span>
                    </button>
                    {(!is_editing).then(|| view! {
                        <label class="batch-toggle">
                            <input
                                type="checkbox"
                                prop:checked=move || batch_mode.get()
                                on:change=move |ev| batch_mode.set(event_target_checked(&ev))
                            />
                            <span>"批量添加"</span>
                        </label>
                    })}
                    {is_editing.then(|| view! {
                        <button
                            type="button"
                            class="head-chip qr-chip qr-link-btn"
                            title="生成二维码"
                            on:click=move |_| show_qr.set(true)
                        >
                            <span class="head-chip-icon qr-icon" aria-hidden="true"></span>
                            <span>"二维码"</span>
                        </button>
                    })}
                    <button
                        type="button"
                        class="modal-close link-form-close"
                        aria-label="关闭"
                        on:click=move |_| on_cancel.run(())
                    ></button>
                </div>
            </div>

            <div class="link-icon-editor">
                <div class="link-icon-preview">
                    {move || match icon_preview.get() {
                        Some(src) if !src.is_empty() => view! {
                            <img src=src alt="" loading="lazy" />
                        }.into_any(),
                        _ => {
                            let initial_char = title.get().chars().next().unwrap_or('?').to_string();
                            view! { <span>{initial_char}</span> }.into_any()
                        }
                    }}
                </div>
                <label class="icon-source-field">
                    <span>"图标源"</span>
                    <SelectMenu
                        value=source
                        aria_label="图标源"
                        options=Signal::derive(move || {
                            let mut options = vec![
                                SelectOption::new("xinac", "Xinac（默认）"),
                                SelectOption::new("google", "Google Favicon"),
                                SelectOption::new("favicon", "网站 Favicon"),
                                SelectOption::new("letter", "标题首字"),
                            ];
                            if source.get() == "custom" {
                                options.push(SelectOption::new("custom", "已有自定义图标"));
                            }
                            options
                        })
                    />
                </label>
            </div>

            <div class="form-row">
                <input
                    required
                    placeholder="书签标题"
                    prop:value=move || title.get()
                    on:input=move |ev| title.set(event_target_value(&ev))
                />
                <input
                    required
                    type="url"
                    placeholder="https://example.com"
                    prop:value=move || url.get()
                    on:input=move |ev| url.set(event_target_value(&ev))
                />
            </div>
            <textarea
                class="description-input"
                rows="4"
                placeholder="描述（可选）"
                prop:value=move || description.get()
                on:input=move |ev| description.set(event_target_value(&ev))
            ></textarea>
            <div class="form-row category-extract-row">
                <SelectMenu
                    value=category_id
                    aria_label="书签分类"
                    options=Signal::stored(category_options.clone())
                />
                <button
                    type="button"
                    class=move || {
                        if extracting_metadata.get() {
                            "extract-desc-btn is-loading"
                        } else {
                            "extract-desc-btn"
                        }
                    }
                    disabled=move || extracting_metadata.get()
                    on:click=extract_description
                >
                    <span class="extract-desc-icon" aria-hidden="true"></span>
                    {move || if extracting_metadata.get() { "正在提取…" } else { "提取链接描述" }}
                </button>
            </div>
            {move || metadata_message.get().map(|(message, is_error)| {
                view! {
                    <div class=if is_error { "form-inline-message is-error" } else { "form-inline-message is-success" }>
                        {message}
                    </div>
                }
            })}
            <div class="form-actions edit-actions">
                <button type="button" class="ghost-btn" on:click=move |_| on_cancel.run(())>
                    "取消"
                </button>
                <button type="submit" class="primary-btn">
                    {if is_editing { "保存修改" } else { "添加书签" }}
                </button>
            </div>
        </form>
            }.into_any()
        }}
    }
}

#[component]
fn LoginPanel(
    token: RwSignal<Option<String>>,
    needs_login: RwSignal<bool>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let password = RwSignal::new(String::new());
    let totp = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if loading.get() {
            return;
        }

        let password_value = password.get();
        let totp_value = totp.get().trim().to_string();
        loading.set(true);
        error.set(None);

        spawn_local(async move {
            let totp_arg = if totp_value.is_empty() {
                None
            } else {
                Some(totp_value.as_str())
            };
            match api::login(&password_value, totp_arg).await {
                Ok(result) => {
                    if let Some(new_token) = result.token {
                        let _ = api::set_token(&new_token);
                        token.set(Some(new_token));
                        password.set(String::new());
                        totp.set(String::new());
                        needs_login.set(false);
                    } else {
                        error.set(Some("登录响应缺少 token".to_string()));
                    }
                }
                Err(message) => error.set(Some(message)),
            }
            loading.set(false);
        });
    };

    view! {
        <div class="login-card">
            <div class="login-head">
                <h3>管理员登录</h3>
                <button
                    type="button"
                    class="login-close"
                    aria-label="关闭登录窗口"
                    on:click=move |_| on_cancel.run(())
                ></button>
            </div>
            <form on:submit=submit>
                <input
                    type="password"
                    placeholder="访问密码"
                    autocomplete="current-password"
                    prop:value=move || password.get()
                    on:input=move |ev| password.set(event_target_value(&ev))
                />
                <input
                    type="text"
                    inputmode="numeric"
                    placeholder="两步验证码（未开启可留空）"
                    prop:value=move || totp.get()
                    on:input=move |ev| totp.set(event_target_value(&ev))
                />
                <div class="login-actions">
                    <button type="submit" disabled=move || loading.get()>
                        {move || if loading.get() { "登录中..." } else { "登录" }}
                    </button>
                    <button type="button" class="ghost-btn" on:click=move |_| on_cancel.run(())>
                        "稍后"
                    </button>
                </div>
                {move || error.get().map(|message| view! { <div class="error">{message}</div> })}
            </form>
        </div>
    }
}

#[component]
fn CategoryNav(
    category: Category,
    categories: RwSignal<Vec<Category>>,
    active: RwSignal<String>,
    count: usize,
    locked: bool,
    child: bool,
    has_children: bool,
    collapsed: Signal<bool>,
    on_select: Callback<String>,
) -> impl IntoView {
    let id = category.id.clone();
    let initial_label = category.name.clone();
    let initial_icon = category.icon.clone().unwrap_or_default();
    let button_id = id.clone();
    let is_common = id == "common";
    let label = Memo::new({
        let id = id.clone();
        let initial_label = initial_label.clone();
        move |_| {
            categories
                .get()
                .iter()
                .find(|item| item.id == id)
                .map(|item| item.name.clone())
                .unwrap_or_else(|| initial_label.clone())
        }
    });
    let icon_source = Memo::new({
        let id = id.clone();
        move |_| {
            categories
                .get()
                .iter()
                .find(|item| item.id == id)
                .and_then(|item| item.icon.clone())
                .unwrap_or_else(|| initial_icon.clone())
        }
    });

    view! {
        <div class=move || if child { "nav-row is-child-row" } else { "nav-row" }>
            <button
                type="button"
                class=move || {
                    let mut classes = vec!["nav-item"];
                    if active.get() == id {
                        classes.push("active");
                    }
                    if child {
                        classes.push("is-child");
                    }
                    if has_children {
                        classes.push("has-children");
                    }
                    if has_children && !collapsed.get() {
                        classes.push("is-expanded");
                    }
                    classes.join(" ")
                }
                aria-expanded=move || {
                    has_children.then(|| (!collapsed.get()).to_string())
                }
                on:click=move |_| on_select.run(button_id.clone())
            >
                {move || {
                    if is_common {
                        view! {
                            <span class="nav-leading-icon nav-star-icon" aria-hidden="true"></span>
                        }
                        .into_any()
                    } else if !child {
                        let current_label = label.get();
                        let current_icon = icon_source.get();
                        if is_image_category_icon(&current_icon) {
                            view! {
                                <span class="nav-leading-icon nav-category-image" aria-hidden="true">
                                    <img src=current_icon alt="" />
                                </span>
                            }
                            .into_any()
                        } else {
                            let icon_key =
                                category_icon_key(&current_label, Some(current_icon.as_str()));
                            view! {
                                <span
                                    class=format!("nav-leading-icon cat-icon-{icon_key}")
                                    aria-hidden="true"
                                ></span>
                            }
                            .into_any()
                        }
                    } else {
                        ().into_any()
                    }
                }}
                <span class="nav-label">{move || label.get()}</span>
                {locked.then(|| view! { <span class="nav-lock" aria-hidden="true"></span> })}
                <span class="nav-count">{count}</span>
                {has_children.then(|| view! {
                    <span
                        class=move || if collapsed.get() {
                            "nav-branch-caret is-collapsed"
                        } else {
                            "nav-branch-caret"
                        }
                        aria-hidden="true"
                    ></span>
                })}
            </button>
        </div>
    }
}

#[component]
fn CategoryIconPicker(value: RwSignal<String>) -> impl IntoView {
    let url_draft = RwSignal::new(String::new());
    let uploading = RwSignal::new(false);
    let message = RwSignal::new(None::<(String, bool)>);

    Effect::new(move |_| {
        let icon = value.get();
        if is_image_category_icon(&icon) {
            url_draft.set(icon);
        } else {
            url_draft.set(String::new());
        }
    });

    let select_preset = Callback::new(move |key: &'static str| {
        value.set(key.to_string());
        url_draft.set(String::new());
        message.set(None);
    });

    let apply_url = Callback::new(move |_| {
        let raw = url_draft.get().trim().to_string();
        if raw.is_empty() {
            message.set(Some(("请先输入图片 URL。".to_string(), true)));
            return;
        }
        if !is_image_category_icon(&raw) {
            message.set(Some((
                "请输入 http(s) 图片地址、站内图片路径或 data:image 图片。".to_string(),
                true,
            )));
            return;
        }
        value.set(raw.clone());
        url_draft.set(raw);
        message.set(Some(("图片 URL 已应用。".to_string(), false)));
    });

    let upload_file = Callback::new(move |file: web_sys::File| {
        if uploading.get_untracked() {
            return;
        }
        if file.size() > 2.0 * 1024.0 * 1024.0 {
            message.set(Some(("图标不能超过 2MB。".to_string(), true)));
            return;
        }
        let Some(token) = api::get_token() else {
            message.set(Some(("请先登录管理员后再上传图标。".to_string(), true)));
            return;
        };

        uploading.set(true);
        message.set(None);
        spawn_local(async move {
            match api::upload_category_icon(&file, "category-icons", Some(token)).await {
                Ok(url) => {
                    value.set(url.clone());
                    url_draft.set(url);
                    message.set(Some(("图标已上传并应用。".to_string(), false)));
                }
                Err(error) => message.set(Some((error, true))),
            }
            uploading.set(false);
        });
    });

    view! {
        <div class="category-icon-control">
            <div class="category-icon-picker" role="radiogroup" aria-label="预设分类图标">
                <For
                    each=move || CATEGORY_ICONS.iter().copied()
                    key=|(key, _)| key.to_string()
                    children=move |(key, label)| {
                        let glyph_class = format!("category-icon-glyph cat-icon-{key}");
                        view! {
                            <button
                                type="button"
                                role="radio"
                                aria-checked=move || (value.get() == key).to_string()
                                title=label
                                aria-label=label
                                class=move || {
                                    if value.get() == key {
                                        "category-icon-option active"
                                    } else {
                                        "category-icon-option"
                                    }
                                }
                                on:click=move |_| select_preset.run(key)
                            >
                                <span class=glyph_class aria-hidden="true"></span>
                            </button>
                        }
                    }
                />
            </div>

            <div class="category-icon-custom">
                <div class="category-icon-url-row">
                    <span class="category-custom-preview" aria-hidden="true">
                        {move || {
                            let icon = value.get();
                            if is_image_category_icon(&icon) {
                                view! { <img src=icon alt="" /> }.into_any()
                            } else {
                                let key = category_icon_key("", Some(&icon));
                                view! {
                                    <span class=format!("category-icon-glyph cat-icon-{key}")></span>
                                }
                                .into_any()
                            }
                        }}
                    </span>
                    <input
                        type="url"
                        inputmode="url"
                        placeholder="自定义图片 URL"
                        aria-label="分类图片 URL"
                        prop:value=move || url_draft.get()
                        disabled=move || uploading.get()
                        on:input=move |ev| url_draft.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" {
                                ev.prevent_default();
                                apply_url.run(());
                            }
                        }
                    />
                    <button
                        type="button"
                        class="category-icon-apply"
                        disabled=move || uploading.get()
                        on:click=move |_| apply_url.run(())
                    >
                        "应用"
                    </button>
                    <label class=move || {
                        if uploading.get() {
                            "category-icon-upload file-button is-disabled"
                        } else {
                            "category-icon-upload file-button"
                        }
                    }>
                        {move || if uploading.get() { "上传中" } else { "上传" }}
                        <input
                            type="file"
                            accept="image/png,image/jpeg,image/gif,image/webp,image/svg+xml,image/x-icon"
                            class="hidden-file"
                            disabled=move || uploading.get()
                            on:change=move |ev| {
                                let input = event_target::<web_sys::HtmlInputElement>(&ev);
                                if let Some(file) = input.files().and_then(|files| files.get(0)) {
                                    upload_file.run(file);
                                }
                                input.set_value("");
                            }
                        />
                    </label>
                </div>
                {move || message.get().map(|(text, is_error)| {
                    view! {
                        <div class=if is_error {
                            "category-icon-message is-error"
                        } else {
                            "category-icon-message is-success"
                        }>
                            {text}
                        </div>
                    }
                })}
            </div>
        </div>
    }
}

fn category_is_protected(category: &Category) -> bool {
    category.has_password == Some(true)
        || category
            .password
            .as_deref()
            .is_some_and(|password| !password.trim().is_empty())
}

const CATEGORY_ICONS: &[(&str, &str)] = &[
    ("folder", "文件夹"),
    ("star", "星标"),
    ("wrench", "工具"),
    ("globe", "网络"),
    ("image", "图片"),
    ("cpu", "AI"),
    ("server", "服务器"),
    ("cloud", "云服务"),
    ("code", "代码开发"),
    ("book", "阅读文档"),
    ("media", "影音"),
    ("shield", "安全加密"),
    ("flask", "测试"),
];

fn is_image_category_icon(value: &str) -> bool {
    let value = value.trim();
    value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("//")
        || value.starts_with('/')
        || value.starts_with("data:image/")
}

fn infer_category_icon_key(name: &str) -> &'static str {
    let value = name.to_lowercase();
    let matches_any = |needles: &[&str]| needles.iter().any(|needle| value.contains(needle));

    if matches_any(&["常用", "推荐", "star", "favorite"]) {
        "star"
    } else if matches_any(&["图片", "图像", "照片", "壁纸", "image", "photo", "picture"]) {
        "image"
    } else if matches_any(&["网络", "网址", "网站", "链接", "network", "internet", "web", "globe"]) {
        "globe"
    } else if matches_any(&["人工智能", "智能", "机器人", "ai", "gpt", "llm"]) {
        "cpu"
    } else if matches_any(&["服务器", "服务", "server", "database", "数据库"]) {
        "server"
    } else if matches_any(&["云", "cloud"]) {
        "cloud"
    } else if matches_any(&["代码", "开发", "程序", "编程", "code", "dev", "api"]) {
        "code"
    } else if matches_any(&["书", "阅读", "文档", "book", "read", "doc"]) {
        "book"
    } else if matches_any(&["视频", "音乐", "影音", "电影", "media", "music", "video", "film"]) {
        "media"
    } else if matches_any(&["加密", "密码", "安全", "私人", "encrypt", "password", "security"]) {
        "shield"
    } else if matches_any(&["测试", "test", "demo", "lab"]) {
        "flask"
    } else if matches_any(&["工具", "tool", "app"]) {
        "wrench"
    } else {
        "folder"
    }
}

fn category_icon_key(name: &str, icon: Option<&str>) -> String {
    let raw = icon.unwrap_or("").trim();

    // Historical data used a generic Folder icon. Infer from the category name
    // once, while explicit lowercase "folder" remains the user's manual choice.
    if raw.is_empty() || raw == "Folder" {
        return infer_category_icon_key(name).to_string();
    }

    let normalized = raw.to_ascii_lowercase();
    let known = CATEGORY_ICONS
        .iter()
        .any(|(key, _)| *key == normalized);
    if known {
        normalized
    } else if is_image_category_icon(raw) {
        "folder".to_string()
    } else {
        infer_category_icon_key(name).to_string()
    }
}

fn descendant_ids(category_id: &str, categories: &[Category]) -> HashSet<String> {
    let mut ids = HashSet::from([category_id.to_string()]);
    let mut changed = true;
    while changed {
        changed = false;
        for category in categories {
            if let Some(parent_id) = category.parent_id.as_deref() {
                if ids.contains(parent_id) && ids.insert(category.id.clone()) {
                    changed = true;
                }
            }
        }
    }
    ids
}

fn category_weight(category: &Category) -> i64 {
    category.weight.unwrap_or(0)
}

fn root_category_id(category_id: &str, categories: &[Category]) -> String {
    let mut current = category_id.to_string();
    for _ in 0..16 {
        let Some(parent_id) = categories
            .iter()
            .find(|category| category.id == current)
            .and_then(|category| category.parent_id.clone())
            .filter(|parent_id| !parent_id.is_empty())
        else {
            break;
        };
        current = parent_id;
    }
    current
}

fn scroll_to_category_section(category_id: &str) {
    let Some(window) = window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let element = document
        .get_element_by_id(&format!("category-subsection-{category_id}"))
        .or_else(|| document.get_element_by_id(&format!("category-section-{category_id}")));
    if let Some(element) = element {
        element.scroll_into_view();
    }
}

fn scroll_to_top_smooth() {
    if let Some(browser_window) = window() {
        let _ = browser_window.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

fn is_narrow_drawer_layout() -> bool {
    window()
        .and_then(|browser_window| browser_window.inner_width().ok())
        .and_then(|width| width.as_f64())
        .is_some_and(|width| width <= 900.0)
}

fn normalized_parent_id(category: &Category) -> Option<&str> {
    category
        .parent_id
        .as_deref()
        .map(str::trim)
        .filter(|parent_id| !parent_id.is_empty())
}

fn order_categories(categories: &[Category]) -> Vec<Category> {
    let mut ordered = Vec::with_capacity(categories.len());
    let mut visited = HashSet::new();

    let append_children = |parent_id: Option<&str>, ordered: &mut Vec<Category>, visited: &mut HashSet<String>| {
        let mut children = categories
            .iter()
            .filter(|category| {
                if visited.contains(&category.id) {
                    return false;
                }
                match parent_id {
                    Some(parent_id) => normalized_parent_id(category) == Some(parent_id),
                    None => {
                        normalized_parent_id(category).is_none()
                            && !category.is_subcategory.unwrap_or(false)
                    }
                }
            })
            .collect::<Vec<_>>();
        children.sort_by_key(|category| category_weight(category));

        for category in children {
            visited.insert(category.id.clone());
            ordered.push(category.clone());

            let mut grandchildren = categories
                .iter()
                .filter(|child| {
                    !visited.contains(&child.id)
                        && normalized_parent_id(child) == Some(category.id.as_str())
                })
                .collect::<Vec<_>>();
            grandchildren.sort_by_key(|child| category_weight(child));
            for child in grandchildren {
                visited.insert(child.id.clone());
                ordered.push(child.clone());
            }
        }
    };

    append_children(None, &mut ordered, &mut visited);

    // 兼容异常数据：parentId 指向已删除分类或层级字段不一致时，不丢失分类入口。
    let mut remaining = categories
        .iter()
        .filter(|category| !visited.contains(&category.id))
        .cloned()
        .collect::<Vec<_>>();
    remaining.sort_by_key(category_weight);
    ordered.extend(remaining);
    ordered
}

fn category_path_names(category: &Category, categories: &[Category]) -> Vec<String> {
    let mut names = Vec::new();
    let mut current = Some(category.clone());
    let mut guard = 0;

    while let Some(item) = current {
        names.push(item.name.clone());
        guard += 1;
        if guard > 16 {
            break;
        }
        current = normalized_parent_id(&item).and_then(|parent_id| {
            categories
                .iter()
                .find(|parent| parent.id == parent_id)
                .cloned()
        });
    }

    names.reverse();
    names
}

fn append_category_select_options(
    parent_id: Option<&str>,
    depth: usize,
    categories: &[Category],
    visited: &mut HashSet<String>,
    options: &mut Vec<SelectOption>,
) {
    let mut children = categories
        .iter()
        .filter(|category| {
            !visited.contains(&category.id)
                && match parent_id {
                    Some(parent_id) => normalized_parent_id(category) == Some(parent_id),
                    None => {
                        normalized_parent_id(category).is_none()
                            && !category.is_subcategory.unwrap_or(false)
                    }
                }
        })
        .collect::<Vec<_>>();
    children.sort_by_key(|category| category_weight(category));

    for category in children {
        visited.insert(category.id.clone());

        let label = if depth == 0 {
            category.name.clone()
        } else {
            category_path_names(category, categories).join(" > ")
        };
        options.push(SelectOption::new(category.id.clone(), label).with_depth(depth));

        append_category_select_options(
            Some(category.id.as_str()),
            depth + 1,
            categories,
            visited,
            options,
        );
    }
}

fn category_select_options(categories: &[Category]) -> Vec<SelectOption> {
    let mut visited = HashSet::new();
    let mut options = Vec::with_capacity(categories.len());

    append_category_select_options(None, 0, categories, &mut visited, &mut options);

    let mut remaining = categories
        .iter()
        .filter(|category| !visited.contains(&category.id))
        .cloned()
        .collect::<Vec<_>>();
    remaining.sort_by_key(category_weight);

    for category in remaining {
        let path = category_path_names(&category, categories);
        let depth = path.len().saturating_sub(1);
        let label = if depth == 0 {
            category.name.clone()
        } else {
            path.join(" > ")
        };
        options.push(SelectOption::new(category.id.clone(), label).with_depth(depth));
    }

    options
}

#[component]
fn BookmarkGrid(
    #[prop(into)] links: Signal<Vec<LinkItem>>,
    view_mode: RwSignal<String>,
    auth_token: RwSignal<Option<String>>,
    on_manage: Callback<String>,
    batch: BatchSelection,
) -> impl IntoView {
    view! {
        <div class=move || {
            if view_mode.get() == "compact" {
                "grid compact-grid"
            } else {
                "grid detailed-grid"
            }
        }>
            <For
                each=move || links.get()
                key=|link| link.id.clone()
                children=move |link| {
                    view! {
                        <LinkCard
                            link=link
                            view_mode=view_mode
                            auth_token=auth_token
                            on_manage=on_manage
                            batch=batch
                        />
                    }
                }
            />
        </div>
    }
}

#[component]
fn CategorySection(
    category: Category,
    #[prop(into)] all_links: Signal<Vec<LinkItem>>,
    categories: RwSignal<Vec<Category>>,
    active_parent: RwSignal<String>,
    active_child: RwSignal<Option<String>>,
    view_mode: RwSignal<String>,
    subcategory_layout: RwSignal<String>,
    auth_token: RwSignal<Option<String>>,
    unlock_tokens: RwSignal<HashMap<String, String>>,
    on_manage: Callback<String>,
    on_select_category: Callback<String>,
    batch: BatchSelection,
) -> impl IntoView {
    let parent_id = category.id.clone();
    let parent_name = category.name.clone();
    let protected = category_is_protected(&category);
    let selected_child = Memo::new({
        let parent_id = parent_id.clone();
        move |_| {
            if active_parent.get() == parent_id {
                active_child.get()
            } else {
                None
            }
        }
    });

    let locked = Signal::derive({
        let parent_id = parent_id.clone();
        move || {
            protected
                && auth_token.get().is_none()
                && !unlock_tokens.get().contains_key(&parent_id)
        }
    });

    let section_links = Signal::derive({
        let parent_id = parent_id.clone();
        move || {
            let category_list = categories.get();
            let scope = descendant_ids(&parent_id, &category_list);
            all_links
                .get()
                .into_iter()
                .filter(|link| scope.contains(&link.category_id))
                .collect::<Vec<_>>()
        }
    });

    let child_tabs = Signal::derive({
        let parent_id = parent_id.clone();
        move || {
            let category_list = categories.get();
            let links = all_links.get();
            category_list
                .iter()
                .filter(|child| child.parent_id.as_deref() == Some(parent_id.as_str()))
                .filter_map(|child| {
                    let child_scope = descendant_ids(&child.id, &category_list);
                    let count = links
                        .iter()
                        .filter(|link| child_scope.contains(&link.category_id))
                        .count();
                    let child_locked = category_is_protected(child)
                        && auth_token.get().is_none()
                        && !unlock_tokens.get().contains_key(&child.id);
                    (count > 0 || child_locked).then(|| (child.clone(), count))
                })
                .collect::<Vec<_>>()
        }
    });

    let total_count = Signal::derive(move || section_links.get().len());

    let direct_links = Signal::derive({
        let parent_id = parent_id.clone();
        move || {
            section_links
                .get()
                .into_iter()
                .filter(|link| link.category_id == parent_id)
                .collect::<Vec<_>>()
        }
    });

    let active_tab_id = Memo::new({
        let parent_id = parent_id.clone();
        move |_| {
            if let Some(child_id) = selected_child.get() {
                let child_exists = child_tabs
                    .get()
                    .iter()
                    .any(|(child, _)| child.id == child_id);
                if child_exists {
                    return child_id;
                }
            }

            if !direct_links.get().is_empty() {
                parent_id.clone()
            } else {
                child_tabs
                    .get()
                    .first()
                    .map(|(child, _)| child.id.clone())
                    .unwrap_or_else(|| parent_id.clone())
            }
        }
    });

    let visible_links = Signal::derive({
        let parent_id = parent_id.clone();
        move || {
            let active_id = active_tab_id.get();
            if active_id == parent_id {
                return direct_links.get();
            }

            let category_list = categories.get();
            let scope = descendant_ids(&active_id, &category_list);
            section_links
                .get()
                .into_iter()
                .filter(|link| scope.contains(&link.category_id))
                .collect::<Vec<_>>()
        }
    });

    let section_id = format!("category-section-{}", category.id);
    let tabs_parent = parent_id.clone();

    view! {
        <section class="category-section" id=section_id>
            <div class="category-section-head">
                {protected.then(|| view! {
                    <span class="section-lock-icon" aria-hidden="true"></span>
                })}
                <h2>{category.name.clone()}</h2>
                <span class="category-section-count">{move || total_count.get()}</span>
            </div>

            {move || {
                if locked.get() {
                    let unlock_id = parent_id.clone();
                    return view! {
                        <div class="category-locked-panel">
                            <span class="category-lock-illustration" aria-hidden="true"></span>
                            <strong>"该分类已加密"</strong>
                            <p>"输入分类访问密码后，才会显示其中的书签。"</p>
                            <button
                                type="button"
                                class="primary-btn"
                                on:click=move |_| on_select_category.run(unlock_id.clone())
                            >
                                "输入密码解锁"
                            </button>
                        </div>
                    }
                    .into_any();
                }

                if subcategory_layout.get() == "vertical" {
                    return view! {
                        <div class="subcategory-vertical-layout">
                            {move || {
                                (!direct_links.get().is_empty()).then(|| view! {
                                    <BookmarkGrid
                                        links=direct_links
                                        view_mode=view_mode
                                        auth_token=auth_token
                                        on_manage=on_manage
                                        batch=batch
                                    />
                                })
                            }}
                            <div class="subcategory-vertical-list">
                                <For
                                    each=move || child_tabs.get()
                                    key=|(child, _)| child.id.clone()
                                    children=move |(child, count)| {
                                        let child_id = child.id.clone();
                                        let anchor_id = format!("category-subsection-{}", child.id);
                                        let unlock_id = child.id.clone();
                                        let child_locked = category_is_protected(&child)
                                            && auth_token.get().is_none()
                                            && !unlock_tokens.get().contains_key(&child.id);
                                        let child_links = Signal::derive({
                                            let child_id = child_id.clone();
                                            move || {
                                                let category_list = categories.get();
                                                let scope = descendant_ids(&child_id, &category_list);
                                                section_links
                                                    .get()
                                                    .into_iter()
                                                    .filter(|link| scope.contains(&link.category_id))
                                                    .collect::<Vec<_>>()
                                            }
                                        });
                                        view! {
                                            <div class="subcategory-group" id=anchor_id>
                                                <h3 class="subcategory-heading">
                                                    <span>{child.name.clone()}</span>
                                                    <span class="subcategory-count">{count}</span>
                                                </h3>
                                                {if child_locked {
                                                    view! {
                                                        <div class="category-locked-panel is-compact">
                                                            <strong>"子分类已加密"</strong>
                                                            <button
                                                                type="button"
                                                                class="ghost-btn"
                                                                on:click=move |_| on_select_category.run(unlock_id.clone())
                                                            >
                                                                "输入密码解锁"
                                                            </button>
                                                        </div>
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <BookmarkGrid
                                                            links=child_links
                                                            view_mode=view_mode
                                                            auth_token=auth_token
                                                            on_manage=on_manage
                                                            batch=batch
                                                        />
                                                    }.into_any()
                                                }}
                                            </div>
                                        }
                                    }
                                />
                            </div>
                        </div>
                    }
                    .into_any();
                }

                let parent_tab_id = tabs_parent.clone();
                let parent_tab_name = parent_name.clone();
                view! {
                    <>
                        {(!child_tabs.get().is_empty()).then(move || {
                            let parent_tab_id = parent_tab_id.clone();
                            let parent_tab_name = parent_tab_name.clone();
                            view! {
                                <div class="subcategory-tabs" role="tablist" aria-label="子分类">
                                    {(!direct_links.get().is_empty()).then({
                                        let parent_tab_id = parent_tab_id.clone();
                                        let parent_tab_name = parent_tab_name.clone();
                                        move || {
                                            let tab_id = parent_tab_id.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    role="tab"
                                                    class=move || {
                                                        if active_tab_id.get() == tab_id { "active" } else { "" }
                                                    }
                                                    on:click=move |_| {
                                                        active_parent.set(parent_tab_id.clone());
                                                        active_child.set(None);
                                                    }
                                                >
                                                    <span>{parent_tab_name.clone()}</span>
                                                    <span class="subcategory-count">
                                                        {move || direct_links.get().len()}
                                                    </span>
                                                </button>
                                            }
                                        }
                                    })}
                                    <For
                                        each=move || child_tabs.get()
                                        key=|(child, _)| child.id.clone()
                                        children=move |(child, count)| {
                                            let tab_id = child.id.clone();
                                            let active_tab_value = tab_id.clone();
                                            view! {
                                                <button
                                                    type="button"
                                                    role="tab"
                                                    class=move || {
                                                        if active_tab_id.get() == active_tab_value {
                                                            "active"
                                                        } else {
                                                            ""
                                                        }
                                                    }
                                                    on:click=move |_| {
                                                        on_select_category.run(tab_id.clone());
                                                    }
                                                >
                                                    <span>{child.name.clone()}</span>
                                                    <span class="subcategory-count">{count}</span>
                                                </button>
                                            }
                                        }
                                    />
                                </div>
                            }
                        })}
                        <BookmarkGrid
                            links=visible_links
                            view_mode=view_mode
                            auth_token=auth_token
                            on_manage=on_manage
                            batch=batch
                        />
                    </>
                }
                .into_any()
            }}
        </section>
    }
}

#[component]
fn CategoryUnlockModal(
    category: Category,
    on_unlock: Callback<(String, String, Vec<LinkItem>)>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let category_id = category.id.clone();
    let category_name = category.name.clone();

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if loading.get() || password.get().trim().is_empty() {
            return;
        }
        loading.set(true);
        error.set(None);
        let id = category_id.clone();
        let value = password.get();

        spawn_local(async move {
            match api::unlock_category(&id, value.trim()).await {
                Ok((links, Some(token))) => {
                    password.set(String::new());
                    on_unlock.run((id, token, links));
                }
                Ok((_, None)) => {
                    error.set(Some("服务器未返回分类解锁令牌".to_string()));
                }
                Err(message) => error.set(Some(message)),
            }
            loading.set(false);
        });
    };

    view! {
        <div class="modal-backdrop" role="presentation">
            <div class="login-card category-unlock-card">
                <div class="login-head">
                    <h3>{format!("解锁「{category_name}」")}</h3>
                    <button
                        type="button"
                        class="login-close"
                        aria-label="关闭分类解锁"
                        on:click=move |_| on_cancel.run(())
                    ></button>
                </div>
                <p class="hint">"该分类受密码保护，请输入分类访问密码。"</p>
                <form on:submit=submit>
                    <input
                        type="password"
                        placeholder="分类密码"
                        autocomplete="off"
                        prop:value=move || password.get()
                        on:input=move |ev| password.set(event_target_value(&ev))
                    />
                    {move || error.get().map(|message| view! { <div class="error">{message}</div> })}
                    <div class="login-actions">
                        <button type="submit" disabled=move || loading.get()>
                            {move || if loading.get() { "验证中..." } else { "解锁" }}
                        </button>
                        <button type="button" class="ghost-btn" on:click=move |_| on_cancel.run(())>
                            "取消"
                        </button>
                    </div>
                </form>
            </div>
        </div>
    }
}

#[component]
fn CategoryManagerModal(
    initial_categories: Vec<Category>,
    on_save: Callback<Vec<Category>>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let draft = RwSignal::new(initial_categories);
    let editing_id = RwSignal::new(None::<String>);
    let edit_name = RwSignal::new(String::new());
    let edit_parent = RwSignal::new(String::new());
    let edit_icon = RwSignal::new("folder".to_string());
    let edit_password = RwSignal::new(String::new());
    let edit_clear_password = RwSignal::new(false);
    let edit_weight = RwSignal::new(0_i64);

    let new_name = RwSignal::new(String::new());
    let new_parent = RwSignal::new(String::new());
    let new_icon = RwSignal::new("folder".to_string());
    let new_password = RwSignal::new(String::new());

    let ordered_categories = Memo::new(move |_| order_categories(&draft.get()));

    let parent_options = move |exclude_id: Option<String>| {
        draft
            .get()
            .into_iter()
            .filter(move |cat| {
                cat.parent_id.is_none()
                    && !cat.is_subcategory.unwrap_or(false)
                    && exclude_id.as_deref() != Some(cat.id.as_str())
            })
            .collect::<Vec<_>>()
    };

    let start_edit = Callback::new(move |category: Category| {
        editing_id.set(Some(category.id.clone()));
        edit_name.set(category.name.clone());
        edit_parent.set(category.parent_id.clone().unwrap_or_default());
        let icon_source = category.icon.clone().unwrap_or_default();
        edit_icon.set(if is_image_category_icon(&icon_source) {
            icon_source
        } else {
            category_icon_key(&category.name, category.icon.as_deref())
        });
        edit_password.set(String::new());
        edit_clear_password.set(false);
        edit_weight.set(category.weight.unwrap_or(0));
    });

    let cancel_edit = Callback::new(move |_: ()| {
        editing_id.set(None);
        edit_password.set(String::new());
        edit_clear_password.set(false);
    });

    let save_edit = Callback::new(move |id: String| {
        let name = edit_name.get().trim().to_string();
        if name.is_empty() {
            return;
        }
        let parent_id = edit_parent.get();
        let icon = edit_icon.get();
        let password = edit_password.get();
        let clear_password = edit_clear_password.get();
        let weight = edit_weight.get();

        draft.update(|categories| {
            if let Some(category) = categories.iter_mut().find(|cat| cat.id == id) {
                category.name = name;
                category.icon = Some(icon.clone());
                category.parent_id = if parent_id.is_empty() { None } else { Some(parent_id) };
                category.is_subcategory = Some(!category.parent_id.as_deref().unwrap_or_default().is_empty());
                category.weight = Some(weight);
                category.clear_password = Some(clear_password);
                if clear_password {
                    category.password = None;
                    category.has_password = Some(false);
                } else if !password.trim().is_empty() {
                    category.password = Some(password.trim().to_string());
                    category.has_password = Some(true);
                }
            }
        });
        editing_id.set(None);
        edit_password.set(String::new());
        edit_clear_password.set(false);
    });

    let move_category = Callback::new(move |(id, direction): (String, i32)| {
        draft.update(|categories| {
            let Some(index) = categories.iter().position(|cat| cat.id == id) else {
                return;
            };
            let parent_id = categories[index].parent_id.clone();
            let mut siblings = categories
                .iter()
                .enumerate()
                .filter(|(_, cat)| cat.parent_id == parent_id)
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            siblings.sort_by_key(|index| categories[*index].weight.unwrap_or(0));
            let Some(position) = siblings.iter().position(|sibling_index| *sibling_index == index) else {
                return;
            };
            let target_position = position as i32 + direction;
            if target_position < 0 || target_position as usize >= siblings.len() {
                return;
            }
            let target_index = siblings[target_position as usize];
            let current_weight = categories[index].weight.unwrap_or(0);
            let target_weight = categories[target_index].weight.unwrap_or(0);
            categories[index].weight = Some(target_weight);
            categories[target_index].weight = Some(current_weight);
        });
    });

    let delete_category = Callback::new(move |id: String| {
        let categories = draft.get_untracked();
        let Some(category) = categories.iter().find(|cat| cat.id == id) else {
            return;
        };
        let ids = descendant_ids(&id, &categories);
        let confirmed = window()
            .and_then(|w| {
                w.confirm_with_message(&format!(
                    "确定删除「{}」及其子分类吗？其下书签会移动到常用推荐。",
                    category.name
                ))
                .ok()
            })
            .unwrap_or(false);
        if confirmed {
            draft.update(|categories| categories.retain(|cat| !ids.contains(&cat.id)));
            if editing_id.get().as_deref() == Some(id.as_str()) {
                editing_id.set(None);
            }
        }
    });

    let add_category = Callback::new(move |_: ()| {
        let name = new_name.get().trim().to_string();
        if name.is_empty() {
            return;
        }
        let parent_id = new_parent.get();
        let icon = new_icon.get();
        let password = new_password.get().trim().to_string();
        let max_weight = draft
            .get_untracked()
            .iter()
            .map(|cat| cat.weight.unwrap_or(0))
            .max()
            .unwrap_or(0);
        let now = js_sys::Date::now() as u64;
        let random = (js_sys::Math::random() * 1_000_000.0) as u32;

        let has_password = !password.is_empty();
        let is_subcategory = !parent_id.is_empty();
        draft.update(|categories| {
            categories.push(Category {
                id: format!("{now}-{random}"),
                name,
                icon: Some(icon),
                password: if has_password { Some(password) } else { None },
                has_password: Some(has_password),
                parent_id: if is_subcategory { Some(parent_id) } else { None },
                is_subcategory: Some(is_subcategory),
                weight: Some(max_weight + 1),
                ..Category::default()
            });
        });
        new_name.set(String::new());
        new_parent.set(String::new());
        new_icon.set("folder".to_string());
        new_password.set(String::new());
    });

    view! {
        <div class="modal-backdrop category-backdrop" role="presentation">
            <div class="category-modal" role="dialog" aria-modal="true">
                <div class="category-modal-head">
                    <h3>"分类管理"</h3>
                    <button
                        type="button"
                        class="login-close"
                        aria-label="关闭分类管理"
                        on:click=move |_| on_cancel.run(())
                    ></button>
                </div>

                <div class="category-list">
                    <For
                        each=move || ordered_categories.get()
                        key=|category| category.id.clone()
                        children=move |category| {
                            let id = category.id.clone();
                            let editing_check_id = id.clone();
                            let parent_exclude_id = id.clone();
                            let is_common = id == "common";
                            let editing = move || {
                                editing_id.get().as_deref() == Some(editing_check_id.as_str())
                            };
                            let indent = category.parent_id.is_some()
                                || category.is_subcategory.unwrap_or(false);
                            let has_password = category_is_protected(&category);
                            let row_icon_source = category.icon.clone().unwrap_or_default();
                            let row_is_image = is_image_category_icon(&row_icon_source);
                            let row_icon_key =
                                category_icon_key(&category.name, category.icon.as_deref());

                            view! {
                                <div class=if indent { "category-row is-child" } else { "category-row" }>
                                    {move || if editing() {
                                        let edit_id = id.clone();
                                        view! {
                                            <div class="category-edit">
                                                <div class="category-edit-line">
                                                    <input
                                                        class="cat-name-input"
                                                        prop:value=move || edit_name.get()
                                                        on:input=move |ev| edit_name.set(event_target_value(&ev))
                                                    />
                                                </div>
                                                <div class="category-edit-line category-icon-field">
                                                    <span>"分类图标"</span>
                                                    <CategoryIconPicker value=edit_icon />
                                                </div>
                                                <div class="category-edit-line">
                                                    <label>"父分类"</label>
                                                    <SelectMenu
                                                        value=edit_parent
                                                        aria_label="编辑分类父级"
                                                        options=Signal::derive({
                                                            let exclude_id = parent_exclude_id.clone();
                                                            move || {
                                                                let mut options = vec![SelectOption::new("", "顶级分类")];
                                                                options.extend(
                                                                    parent_options(Some(exclude_id.clone()))
                                                                        .into_iter()
                                                                        .map(|parent| SelectOption::new(parent.id, parent.name)),
                                                                );
                                                                options
                                                            }
                                                        })
                                                    />
                                                </div>
                                                <div class="category-edit-line">
                                                    <span class="inline-lock" aria-hidden="true"></span>
                                                    <input
                                                        type="password"
                                                        placeholder=if has_password { "留空保持原密码不变" } else { "分类密码（可选）" }
                                                        disabled=move || edit_clear_password.get()
                                                        prop:value=move || edit_password.get()
                                                        on:input=move |ev| edit_password.set(event_target_value(&ev))
                                                    />
                                                </div>
                                                {has_password.then(|| view! {
                                                    <label class="clear-password">
                                                        <input
                                                            type="checkbox"
                                                            prop:checked=move || edit_clear_password.get()
                                                            on:change=move |ev| edit_clear_password.set(event_target_checked(&ev))
                                                        />
                                                        "移除密码"
                                                    </label>
                                                })}
                                                <div class="category-edit-actions">
                                                    <span class="weight-label">"排序:"</span>
                                                    <input
                                                        class="weight-input"
                                                        type="number"
                                                        min="0"
                                                        prop:value=move || edit_weight.get().to_string()
                                                        on:input=move |ev| edit_weight.set(event_target_value(&ev).parse().unwrap_or(0))
                                                    />
                                                    <span class="weight-hint">"越小越靠前"</span>
                                                    <button
                                                        type="button"
                                                        class="cat-check"
                                                        aria-label="保存分类"
                                                        title="保存"
                                                        on:click=move |_| save_edit.run(edit_id.clone())
                                                    ></button>
                                                    <button
                                                        type="button"
                                                        class="cat-cancel"
                                                        aria-label="取消编辑"
                                                        title="取消"
                                                        on:click=move |_| cancel_edit.run(())
                                                    ></button>
                                                </div>
                                            </div>
                                        }.into_any()
                                    } else {
                                        let up_id = id.clone();
                                        let down_id = id.clone();
                                        view! {
                                            <div class="category-view">
                                                <div class="category-name">
                                                    {indent.then(|| view! { <span class="child-mark">"└"</span> })}
                                                    {(!indent).then(|| {
                                                        if row_is_image {
                                                            view! {
                                                                <span class="category-row-icon category-row-image" aria-hidden="true">
                                                                    <img src=row_icon_source.clone() alt="" />
                                                                </span>
                                                            }
                                                            .into_any()
                                                        } else {
                                                            view! {
                                                                <span
                                                                    class=format!("category-row-icon cat-icon-{row_icon_key}")
                                                                    aria-hidden="true"
                                                                ></span>
                                                            }
                                                            .into_any()
                                                        }
                                                    })}
                                                    {has_password.then(|| view! { <span class="inline-lock" aria-hidden="true"></span> })}
                                                    <span>{category.name.clone()}</span>
                                                    <span class="weight-badge">{format!("w:{}", category.weight.unwrap_or(0))}</span>
                                                </div>
                                                <div class="category-ops">
                                                    <button type="button" title="上移" on:click=move |_| move_category.run((up_id.clone(), -1))>"↑"</button>
                                                    <button type="button" title="下移" on:click=move |_| move_category.run((down_id.clone(), 1))>"↓"</button>
                                                    {(!is_common).then(|| {
                                                        let edit_category = category.clone();
                                                        let delete_id = id.clone();
                                                        view! {
                                                            <>
                                                                <button type="button" title="编辑" on:click=move |_| start_edit.run(edit_category.clone())>"✎"</button>
                                                                <button type="button" class="danger" title="删除" on:click=move |_| delete_category.run(delete_id.clone())>"×"</button>
                                                            </>
                                                        }
                                                    })}
                                                </div>
                                            </div>
                                        }.into_any()
                                    }}
                                </div>
                            }
                        }
                    />
                </div>

                <div class="category-add">
                    <div class="category-add-title">"新增分类"</div>
                    <div class="category-add-name-row">
                        <input
                            placeholder="分类名称"
                            prop:value=move || new_name.get()
                            on:input=move |ev| new_name.set(event_target_value(&ev))
                            on:keydown=move |ev| {
                                if ev.key() == "Enter" {
                                    ev.prevent_default();
                                    add_category.run(());
                                }
                            }
                        />
                        <button type="button" class="add-category-btn" on:click=move |_| add_category.run(())>
                            <span class="category-action-full">"添加分类"</span>
                            <span class="category-action-compact">"添加"</span>
                        </button>
                    </div>
                    <div class="category-edit-line category-icon-field">
                        <span>"分类图标"</span>
                        <CategoryIconPicker value=new_icon />
                    </div>
                    <div class="category-meta-grid">
                        <div class="category-meta-field">
                            <span class="category-meta-label">"父分类"</span>
                            <SelectMenu
                                value=new_parent
                                aria_label="新增分类父级"
                                options=Signal::derive(move || {
                                    let mut options = vec![SelectOption::new("", "顶级分类")];
                                    options.extend(
                                        parent_options(None)
                                            .into_iter()
                                            .map(|parent| SelectOption::new(parent.id, parent.name)),
                                    );
                                    options
                                })
                            />
                        </div>
                        <div class="category-meta-field">
                            <span class="category-meta-label">
                                <span class="inline-lock" aria-hidden="true"></span>
                                <span class="category-label-full">"分类密码"</span>
                                <span class="category-label-compact">"密码"</span>
                            </span>
                            <input
                                type="password"
                                placeholder="可选"
                                prop:value=move || new_password.get()
                                on:input=move |ev| new_password.set(event_target_value(&ev))
                            />
                        </div>
                    </div>
                </div>

                <div class="category-modal-foot">
                    <button type="button" class="ghost-btn" on:click=move |_| on_cancel.run(())>"取消"</button>
                    <button
                        type="button"
                        class="primary-btn"
                        on:click=move |_| on_save.run(draft.get_untracked())
                    >
                        "保存分类更改"
                    </button>
                </div>
            </div>
        </div>
    }
}

#[component]
pub fn App() -> impl IntoView {
    let initial_cache = api::read_cache().unwrap_or_default();
    let initial_pending_link_groups = api::pending_link_groups();
    let has_pending_link_groups = !initial_pending_link_groups.is_empty();
    let initial_pending_categories = api::pending_categories();
    let has_pending_categories = !initial_pending_categories.is_empty();
    let has_pending_local_changes = has_pending_link_groups || has_pending_categories;
    let token = RwSignal::new(api::get_token());
    let links = RwSignal::new(initial_cache.links.clone());
    let categories = RwSignal::new(initial_cache.categories.clone());
    let loading = RwSignal::new(links.get_untracked().is_empty());
    let error = RwSignal::new(None::<String>);
    let save_error = RwSignal::new(None::<String>);
    let pending_snapshot = RwSignal::new(
        has_pending_local_changes.then(|| initial_cache.clone()),
    );
    let needs_login = RwSignal::new(false);
    let show_login = RwSignal::new(false);
    let active = RwSignal::new("all".to_string());
    let query = RwSignal::new(String::new());
    let show_search_engines = RwSignal::new(false);
    let show_back_to_top = RwSignal::new(false);
    let card_view = RwSignal::new(initial_card_view());
    let theme = RwSignal::new(initial_theme());
    let subcategory_layout = RwSignal::new(initial_preference(
        SUBCATEGORY_LAYOUT_KEY,
        &["tab", "vertical"],
        "tab",
    ));
    let search_engine = RwSignal::new(initial_preference(
        SEARCH_ENGINE_KEY,
        &["internal", "google", "bing", "baidu", "duckduckgo", "custom"],
        "internal",
    ));
    let custom_search_url = RwSignal::new(initial_text_preference(CUSTOM_SEARCH_URL_KEY));
    let expiry_value = RwSignal::new("1".to_string());
    let expiry_unit = RwSignal::new("week".to_string());
    let single_device = RwSignal::new(true);
    let ui_config = RwSignal::new(json!({}));
    let search_config = RwSignal::new(json!({}));
    let website_config = RwSignal::new(json!({}));
    let site_name = RwSignal::new(initial_text_preference(SITE_NAME_KEY));
    let initial_site_icon = initial_text_preference(SITE_ICON_KEY);
    let site_icon = RwSignal::new(initial_site_icon.clone());
    let site_icon_url = RwSignal::new(
        is_remote_site_icon(&initial_site_icon)
            .then_some(initial_site_icon)
            .unwrap_or_default(),
    );
    let site_icon_busy = RwSignal::new(false);
    let site_icon_message = RwSignal::new(None::<(String, bool)>);
    let daily_poem = RwSignal::new("行到水穷处，坐看云起时".to_string());
    let settings_busy = RwSignal::new(false);
    let settings_message = RwSignal::new(None::<String>);
    let active_child_tab = RwSignal::new(None::<String>);
    let collapsed_categories = RwSignal::new(HashSet::<String>::new());
    let default_collapse_applied = RwSignal::new(false);
    let show_settings = RwSignal::new(false);
    let show_form = RwSignal::new(false);
    let editing_id = RwSignal::new(None::<String>);
    let form_dirty = RwSignal::new(false);
    let batch_mode = RwSignal::new(false);
    let selected_link_ids = RwSignal::new(HashSet::<String>::new());
    let batch_move_target = RwSignal::new(String::new());
    let batch_notice = RwSignal::new(None::<String>);
    let toolbar_tools_open = RwSignal::new(false);
    let show_categories = RwSignal::new(false);
    let mobile_nav_open = RwSignal::new(false);
    let unlock_target = RwSignal::new(None::<Category>);
    let category_tokens = RwSignal::new(api::category_tokens());
    let pending_link_groups = RwSignal::new(initial_pending_link_groups);
    let pending_categories = RwSignal::new(
        has_pending_categories.then(|| initial_pending_categories),
    );
    let reload = RwSignal::new(0_u64);

    let sync_cloud = move |snapshot: CacheData| {
        pending_snapshot.set(Some(snapshot.clone()));
        save_error.set(None);

        let Some(auth_token) = token.get() else {
            needs_login.set(true);
            show_login.set(true);
            save_error.set(Some("当前未登录，修改已保存在本机，登录后会自动同步。".to_string()));
            return;
        };
        if auth_token.is_empty() {
            needs_login.set(true);
            show_login.set(true);
            save_error.set(Some("当前未登录，修改已保存在本机，登录后会自动同步。".to_string()));
            return;
        }

        spawn_local(async move {
            match api::save_snapshot(&auth_token, &snapshot).await {
                Ok(()) => {
                    pending_snapshot.set(None);
                    save_error.set(None);
                    reload.update(|value| *value += 1);
                }
                Err(SaveError::Unauthorized) => {
                    api::clear_token();
                    token.set(None);
                    needs_login.set(true);
                    show_login.set(true);
                    save_error.set(Some(SaveError::Unauthorized.to_string()));
                }
                Err(message) => save_error.set(Some(message.to_string())),
            }
        });
    };

    let restore_backup = Callback::new(
        move |(next_links, next_categories): (Vec<LinkItem>, Vec<Category>)| {
            links.set(next_links.clone());
            categories.set(next_categories.clone());
            let snapshot = CacheData {
                links: next_links.clone(),
                categories: next_categories.clone(),
            };
            api::write_cache(&snapshot);
            pending_snapshot.set(Some(snapshot));
            save_error.set(None);

            let Some(auth_token) = token.get() else {
                needs_login.set(true);
                show_login.set(true);
                save_error.set(Some("当前未登录，备份已保存在本机，登录后会自动同步。".to_string()));
                return;
            };

            let groups = next_categories
                .iter()
                .map(|category| {
                    let group = next_links
                        .iter()
                        .filter(|link| link.category_id == category.id)
                        .cloned()
                        .collect::<Vec<_>>();
                    (category.id.clone(), group)
                })
                .collect::<Vec<_>>();

            spawn_local(async move {
                let mut failed: Option<SaveError> = None;
                for (category_id, group) in groups {
                    if let Err(error) =
                        api::save_category_links(&auth_token, &category_id, &group).await
                    {
                        failed = Some(error);
                        break;
                    }
                }

                if failed.is_none() {
                    if let Err(error) =
                        api::save_categories(&auth_token, &next_categories).await
                    {
                        failed = Some(error);
                    }
                }

                match failed {
                    None => {
                        pending_snapshot.set(None);
                        save_error.set(None);
                    }
                    Some(SaveError::Unauthorized) => {
                        api::clear_token();
                        token.set(None);
                        needs_login.set(true);
                        show_login.set(true);
                        save_error.set(Some(SaveError::Unauthorized.to_string()));
                    }
                    Some(error) => save_error.set(Some(error.to_string())),
                }
            });
        },
    );

    let flush_pending_categories = move || {
        let Some(categories) = pending_categories.get_untracked() else {
            return;
        };

        let Some(auth_token) = token.get().filter(|token| !token.is_empty()) else {
            needs_login.set(true);
            show_login.set(true);
            save_error.set(Some("当前未登录，分类修改已保存在本机，登录后会自动同步。".to_string()));
            return;
        };

        spawn_local(async move {
            match api::save_categories(&auth_token, &categories).await {
                Ok(()) => {
                    pending_categories.set(None);
                    api::write_pending_categories(None);

                    if pending_link_groups.get_untracked().is_empty() {
                        pending_snapshot.set(None);
                        save_error.set(None);
                        reload.update(|value| *value += 1);
                    }
                }
                Err(SaveError::Unauthorized) => {
                    api::clear_token();
                    token.set(None);
                    needs_login.set(true);
                    show_login.set(true);
                    save_error.set(Some(SaveError::Unauthorized.to_string()));
                }
                Err(message) => save_error.set(Some(message.to_string())),
            }
        });
    };

    let flush_pending_link_groups = move || {
        let groups = pending_link_groups.get_untracked();
        if groups.is_empty() {
            return;
        }

        let Some(auth_token) = token.get().filter(|token| !token.is_empty()) else {
            needs_login.set(true);
            show_login.set(true);
            save_error.set(Some("当前未登录，修改已保存在本机，登录后会自动同步。".to_string()));
            return;
        };

        let ordered_groups = groups.into_iter().collect::<Vec<_>>();
        spawn_local(async move {
            let mut failed: Option<SaveError> = None;
            let mut succeeded = Vec::new();

            for (category_id, group) in ordered_groups {
                match api::save_category_links(&auth_token, &category_id, &group).await {
                    Ok(()) => succeeded.push(category_id),
                    Err(error) => {
                        failed = Some(error);
                        break;
                    }
                }
            }

            pending_link_groups.update(|groups| {
                for category_id in &succeeded {
                    groups.remove(category_id);
                }
                api::write_pending_link_groups(groups);
            });

            match failed {
                None => {
                    if pending_link_groups.get_untracked().is_empty() {
                        if pending_categories.get_untracked().is_some() {
                            flush_pending_categories();
                        } else {
                            pending_snapshot.set(None);
                            save_error.set(None);
                            reload.update(|value| *value += 1);
                        }
                    }
                }
                Some(SaveError::Unauthorized) => {
                    api::clear_token();
                    token.set(None);
                    needs_login.set(true);
                    show_login.set(true);
                    save_error.set(Some(SaveError::Unauthorized.to_string()));
                }
                Some(message) => save_error.set(Some(message.to_string())),
            }
        });
    };

    let persist_links = move |next_links: Vec<LinkItem>, changed_category_ids: Vec<String>| {
        links.set(next_links.clone());
        let snapshot = CacheData {
            links: next_links.clone(),
            categories: categories.get_untracked(),
        };
        api::write_cache(&snapshot);
        pending_snapshot.set(Some(snapshot));
        save_error.set(None);

        let mut category_ids = changed_category_ids;
        category_ids.sort();
        category_ids.dedup();
        let groups = category_ids
            .into_iter()
            .map(|category_id| {
                let group = next_links
                    .iter()
                    .filter(|link| link.category_id == category_id)
                    .cloned()
                    .collect::<Vec<_>>();
                (category_id, group)
            })
            .collect::<Vec<_>>();

        pending_link_groups.update(|pending| {
            for (category_id, group) in groups {
                pending.insert(category_id, group);
            }
            api::write_pending_link_groups(pending);
        });

        flush_pending_link_groups();
    };

    let persist_category_changes = move |
        next_links: Vec<LinkItem>,
        next_categories: Vec<Category>,
        changed_link_groups: HashMap<String, Vec<LinkItem>>,
    | {
        links.set(next_links.clone());
        categories.set(next_categories.clone());
        let snapshot = CacheData {
            links: next_links,
            categories: next_categories.clone(),
        };
        api::write_cache(&snapshot);
        pending_snapshot.set(Some(snapshot));
        save_error.set(None);

        if !changed_link_groups.is_empty() {
            pending_link_groups.update(|pending| {
                for (category_id, group) in changed_link_groups {
                    pending.insert(category_id, group);
                }
                api::write_pending_link_groups(pending);
            });
        }

        pending_categories.set(Some(next_categories.clone()));
        api::write_pending_categories(Some(&next_categories));

        if !pending_link_groups.get_untracked().is_empty() {
            flush_pending_link_groups();
        } else {
            flush_pending_categories();
        }
    };

    Effect::new(move |_| {
        let current_token = token.get();
        let _ = reload.get();

        // Do not let a pre-login cloud read overwrite optimistic local writes.
        // A successful sync clears the pending snapshot and bumps reload.
        if pending_snapshot.get_untracked().is_some() {
            loading.set(false);
            return;
        }

        loading.set(links.get_untracked().is_empty());
        error.set(None);

        spawn_local(async move {
            match api::check_auth(&current_token).await {
                Ok(auth) => {
                    let auth_required = auth.requires_auth == Some(true)
                        && auth.token_valid != Some(true);
                    if auth_required {
                        if current_token.is_some() {
                            api::clear_token();
                            token.set(None);
                        }
                        needs_login.set(true);
                    }
                }
                Err(message) => {
                    if links.get_untracked().is_empty() {
                        error.set(Some(message));
                    }
                }
            }

            match api::load_storage(&current_token).await {
                Ok(data) => {
                    if data.requires_auth == Some(true) && data.token_valid != Some(true) {
                        needs_login.set(true);
                    }

                    if !data.links.is_empty() || !data.categories.is_empty() {
                        let mut next_links = data.links;
                        let mut next_categories = data.categories;
                        api::normalize_data(&mut next_links, &mut next_categories);
                        let snapshot = CacheData {
                            links: next_links.clone(),
                            categories: next_categories.clone(),
                        };
                        api::write_cache(&snapshot);
                        links.set(next_links);
                        categories.set(next_categories);
                    }

                    if let Some(configs) = data.configs {
                        if let Some(title) = extract_site_name(&configs) {
                            site_name.set(title);
                        }

                        if let Some(icon) = extract_site_icon(&configs) {
                            site_icon_url.set(
                                is_remote_site_icon(&icon)
                                    .then(|| icon.clone())
                                    .unwrap_or_default(),
                            );
                            site_icon.set(icon);
                        }

                        if let Some(ui) = configs.get("ui") {
                            ui_config.set(ui.clone());
                            if let Some(layout) = ui
                                .get("subcategoryLayout")
                                .and_then(Value::as_str)
                                .filter(|value| *value == "tab" || *value == "vertical")
                            {
                                subcategory_layout.set(layout.to_string());
                            }
                        }
                        if let Some(search) = configs.get("search") {
                            search_config.set(search.clone());
                            if let Some(engine) = search
                                .get("defaultEngine")
                                .and_then(Value::as_str)
                                .filter(|value| {
                                    SEARCH_ENGINES.iter().any(|(id, _, _)| id == value)
                                })
                            {
                                search_engine.set(engine.to_string());
                            }
                            if let Some(url) =
                                search.get("customEngineUrl").and_then(Value::as_str)
                            {
                                custom_search_url.set(url.to_string());
                            }
                        }
                        if let Some(website) = configs.get("website") {
                            website_config.set(website.clone());
                            if let Some(expiry) = website.get("passwordExpiry") {
                                if let Some(value) = expiry.get("value") {
                                    if let Some(number) = value.as_u64() {
                                        expiry_value.set(number.to_string());
                                    } else if let Some(text) = value.as_str() {
                                        expiry_value.set(text.to_string());
                                    }
                                }
                                if let Some(unit) = expiry
                                    .get("unit")
                                    .and_then(Value::as_str)
                                    .filter(|unit| {
                                        matches!(*unit, "day" | "week" | "month" | "year")
                                    })
                                {
                                    expiry_unit.set(unit.to_string());
                                }
                            }
                            if let Some(enabled) = website.get("singleDevice").and_then(Value::as_bool) {
                                single_device.set(enabled);
                            }
                        }
                    }
                }
                Err(message) => {
                    if links.get_untracked().is_empty() {
                        error.set(Some(message));
                    }
                }
            }

            loading.set(false);
        });
    });

    Effect::new(move |_| {
        if token.get().is_some() {
            show_login.set(false);
            if pending_link_groups.get_untracked().is_empty()
                && pending_categories.get_untracked().is_none()
            {
                save_error.set(None);
            }
            if !pending_link_groups.get_untracked().is_empty() {
                flush_pending_link_groups();
            } else if pending_categories.get_untracked().is_some() {
                flush_pending_categories();
            } else if let Some(snapshot) = pending_snapshot.get_untracked() {
                sync_cloud(snapshot);
            }
        }
    });

    Effect::new(move |_| {
        let mode = card_view.get();
        if let Some(storage) = api::local_storage() {
            let _ = storage.set_item(CARD_VIEW_KEY, &mode);
        }
    });

    Effect::new(move |_| {
        let layout = subcategory_layout.get();
        if let Some(storage) = api::local_storage() {
            let _ = storage.set_item(SUBCATEGORY_LAYOUT_KEY, &layout);
        }
    });

    Effect::new(move |_| {
        let engine = search_engine.get();
        let url = custom_search_url.get();
        if let Some(storage) = api::local_storage() {
            let _ = storage.set_item(SEARCH_ENGINE_KEY, &engine);
            let _ = storage.set_item(CUSTOM_SEARCH_URL_KEY, &url);
        }
    });

    Effect::new(move |_| {
        let mode = theme.get();
        if let Some(storage) = api::local_storage() {
            let _ = storage.set_item(THEME_KEY, &mode);
        }
        if let Some(document) = window().and_then(|w| w.document()) {
            if let Some(element) = document.document_element() {
                let _ = element.set_attribute("data-theme", &mode);
            }
            if let Ok(Some(meta)) = document.query_selector("meta[name='theme-color']") {
                let color = if mode == "dark" { "#0f172a" } else { "#f8fafc" };
                let _ = meta.set_attribute("content", color);
            }
        }
    });

    Effect::new(move |_| {
        let name = site_name.get();
        if let Some(storage) = api::local_storage() {
            let _ = storage.set_item(SITE_NAME_KEY, &name);
        }
        if let Some(document) = window().and_then(|browser_window| browser_window.document()) {
            let _ = document.set_title(&display_site_name(&name));
        }
    });

    Effect::new(move |_| {
        let icon = site_icon.get();
        if let Some(storage) = api::local_storage() {
            let _ = storage.set_item(SITE_ICON_KEY, &icon);
        }

        let Some(document) = window().and_then(|w| w.document()) else {
            return;
        };
        let href = if icon.trim().is_empty() {
            "/favicon.ico".to_string()
        } else {
            icon.clone()
        };
        let existing = document
            .get_element_by_id("fnav-dynamic-icon")
            .or_else(|| {
                document
                    .query_selector("link[rel~='icon']")
                    .ok()
                    .flatten()
            });
        let link = if let Some(element) = existing {
            element
        } else {
            let Ok(element) = document.create_element("link") else {
                return;
            };
            let _ = element.set_attribute("id", "fnav-dynamic-icon");
            let _ = element.set_attribute("type", "image/png");
            if let Some(head) = document.head() {
                let _ = head.append_child(&element);
            }
            element
        };
        let _ = link.set_attribute("rel", "icon");
        let _ = link.set_attribute("href", &href);

        let apple_href = apple_icon_href(&icon);
        let apple_existing = document
            .get_element_by_id("fnav-dynamic-apple-icon")
            .or_else(|| {
                document
                    .query_selector("link[rel='apple-touch-icon']")
                    .ok()
                    .flatten()
            });
        let apple_link = if let Some(element) = apple_existing {
            element
        } else {
            let Ok(element) = document.create_element("link") else {
                return;
            };
            let _ = element.set_attribute("id", "fnav-dynamic-apple-icon");
            let _ = element.set_attribute("rel", "apple-touch-icon");
            if let Some(head) = document.head() {
                let _ = head.append_child(&element);
            }
            element
        };
        let _ = apple_link.set_attribute("id", "fnav-dynamic-apple-icon");
        let _ = apple_link.set_attribute("rel", "apple-touch-icon");
        let _ = apple_link.set_attribute("href", &apple_href);
    });

    let overlay_scroll_locked = Memo::new(move |_| {
        mobile_nav_open.get()
            || show_form.get()
            || show_settings.get()
            || show_login.get()
            || show_categories.get()
            || unlock_target.get().is_some()
    });
    let locked_scroll_y = StoredValue::new(None::<f64>);
    let pending_scroll_target = StoredValue::new(None::<String>);

    Effect::new(move |_| {
        let locked = overlay_scroll_locked.get();
        let Some(browser_window) = window() else {
            return;
        };
        let Some(document) = browser_window.document() else {
            return;
        };
        let Some(body) = document.body() else {
            return;
        };

        if locked {
            if locked_scroll_y.get_value().is_none() {
                let scroll_y = browser_window.scroll_y().unwrap_or(0.0);
                locked_scroll_y.set_value(Some(scroll_y));

                let style = body.style();
                let _ = style.set_property("position", "fixed");
                let _ = style.set_property("top", &format!("-{scroll_y}px"));
                let _ = style.set_property("left", "0");
                let _ = style.set_property("right", "0");
                let _ = style.set_property("width", "100%");
                let _ = style.set_property("overflow", "hidden");
                let _ = body.set_attribute("data-fnav-scroll-lock", "");
            }
        } else if let Some(scroll_y) = locked_scroll_y.get_value() {
            let style = body.style();
            for property in ["position", "top", "left", "right", "width", "overflow"] {
                let _ = style.remove_property(property);
            }
            let _ = body.remove_attribute("data-fnav-scroll-lock");
            locked_scroll_y.set_value(None);

            let pending_target = pending_scroll_target.get_value();
            pending_scroll_target.set_value(None);

            if let Some(target) = pending_target {
                // 抽屉关闭并解除 body fixed 后再定位，避免滚动被旧位置恢复覆盖。
                let scroll_window = browser_window.clone();
                if target == "top" {
                    if let Some(html) = document.document_element() {
                        let _ = html.set_attribute("data-fnav-instant-scroll", "");
                    }
                    let _ = scroll_window.scroll_to_with_x_and_y(0.0, scroll_y);

                    let restore_window = scroll_window.clone();
                    let restore_callback = Closure::once(Box::new(move || {
                        if let Some(html) = restore_window.document().and_then(|doc| doc.document_element()) {
                            let _ = html.remove_attribute("data-fnav-instant-scroll");
                        }

                        let top_callback = Closure::once(Box::new(move || {
                            scroll_to_top_smooth();
                        }));
                        let _ = restore_window.request_animation_frame(
                            top_callback.as_ref().unchecked_ref(),
                        );
                        top_callback.forget();
                    }));
                    let _ = browser_window.request_animation_frame(
                        restore_callback.as_ref().unchecked_ref(),
                    );
                    restore_callback.forget();
                } else {
                    let scroll_callback = Closure::once(Box::new(move || {
                        scroll_to_category_section(&target);
                    }));
                    let _ = browser_window.request_animation_frame(
                        scroll_callback.as_ref().unchecked_ref(),
                    );
                    scroll_callback.forget();
                }
            } else {
                if let Some(html) = document.document_element() {
                    let _ = html.set_attribute("data-fnav-instant-scroll", "");
                }
                let _ = browser_window.scroll_to_with_x_and_y(0.0, scroll_y);
                if let Some(html) = document.document_element() {
                    let _ = html.remove_attribute("data-fnav-instant-scroll");
                }
            }
        }
    });

    let request_category_scroll = move |target: String| {
        if overlay_scroll_locked.get_untracked() {
            pending_scroll_target.set_value(Some(target));
        } else if target == "top" {
            scroll_to_top_smooth();
        } else {
            scroll_to_category_section(&target);
        }
    };

    Effect::new(move |_| {
        let Some(browser_window) = window() else {
            return;
        };
        let update_visibility = Closure::wrap(Box::new(move || {
            let scroll_y = window()
                .and_then(|w| w.scroll_y().ok())
                .unwrap_or_default();
            show_back_to_top.set(scroll_y > 360.0);
        }) as Box<dyn Fn()>);
        let _ = browser_window.add_event_listener_with_callback(
            "scroll",
            update_visibility.as_ref().unchecked_ref(),
        );
        update_visibility.forget();
    });

    Effect::new(move |_| {
        spawn_local(async move {
            if let Some(poem) = api::fetch_daily_poem().await {
                daily_poem.set(poem);
            }
        });
    });

    let display_links = Memo::new(move |_| {
        let is_admin = token.get().is_some();
        let unlocked_tokens = category_tokens.get();
        let category_map = categories
            .get()
            .into_iter()
            .map(|category| (category.id.clone(), category))
            .collect::<HashMap<_, _>>();

        links
            .get()
            .into_iter()
            .filter(|link| {
                if !is_admin && link.is_private == Some(true) {
                    return false;
                }
                if !is_admin {
                    if let Some(category) = category_map.get(&link.category_id) {
                        if category_is_protected(category)
                            && !unlocked_tokens.contains_key(&category.id)
                        {
                            return false;
                        }
                    }
                }
                true
            })
            .collect::<Vec<_>>()
    });

    let is_internal_search = Memo::new(move |_| search_engine.get() == "internal");
    let is_searching = Memo::new(move |_| {
        is_internal_search.get() && !query.get().trim().is_empty()
    });

    let search_links = Memo::new(move |_| {
        let keyword = query.get().trim().to_lowercase();
        if keyword.is_empty() {
            return Vec::new();
        }

        display_links
            .get()
            .into_iter()
            .filter(|link| {
                link.title.to_lowercase().contains(&keyword)
                    || link.url.to_lowercase().contains(&keyword)
                    || link
                        .description
                        .as_deref()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&keyword)
            })
            .collect::<Vec<_>>()
    });

    let pinned_links = Memo::new(move |_| {
        let mut pinned = display_links
            .get()
            .into_iter()
            .filter(|link| link.pinned == Some(true))
            .collect::<Vec<_>>();
        pinned.sort_by_key(|link| link.pinned_order.unwrap_or(0));
        pinned
    });

    let batch_scope_links = Memo::new(move |_| {
        if is_searching.get() {
            search_links.get()
        } else {
            display_links.get()
        }
    });

    let selected_batch_links = Memo::new(move |_| {
        let selected = selected_link_ids.get();
        links
            .get()
            .into_iter()
            .filter(|link| selected.contains(&link.id))
            .collect::<Vec<_>>()
    });

    let batch_has_selection =
        Memo::new(move |_| !selected_batch_links.get().is_empty());
    let batch_all_selected = Memo::new(move |_| {
        let scope = batch_scope_links.get();
        !scope.is_empty()
            && scope
                .iter()
                .all(|link| selected_link_ids.get().contains(&link.id))
    });
    let batch_all_pinned = Memo::new(move |_| {
        let selected = selected_batch_links.get();
        !selected.is_empty() && selected.iter().all(|link| link.pinned == Some(true))
    });
    let batch_all_private = Memo::new(move |_| {
        let selected = selected_batch_links.get();
        !selected.is_empty() && selected.iter().all(|link| link.is_private == Some(true))
    });
    let batch_category_options =
        Memo::new(move |_| category_select_options(&categories.get()));

    let category_sections = Memo::new(move |_| {
        let ordered_categories = order_categories(&categories.get());
        let all_links = display_links.get();
        let is_admin = token.get().is_some();
        let unlocked_tokens = category_tokens.get();

        ordered_categories
            .into_iter()
            .filter(|category| {
                category.parent_id.is_none() && !category.is_subcategory.unwrap_or(false)
            })
            .filter_map(|category| {
                let scope = descendant_ids(&category.id, &categories.get());
                let links = all_links
                    .iter()
                    .filter(|link| scope.contains(&link.category_id))
                    .cloned()
                    .collect::<Vec<_>>();

                let child_tabs = categories
                    .get()
                    .iter()
                    .filter(|child| child.parent_id.as_deref() == Some(category.id.as_str()))
                    .filter_map(|child| {
                        let child_scope = descendant_ids(&child.id, &categories.get());
                        let count = all_links
                            .iter()
                            .filter(|link| child_scope.contains(&link.category_id))
                            .count();
                        (count > 0).then(|| (child.clone(), count))
                    })
                    .collect::<Vec<_>>();

                let locked = category_is_protected(&category)
                    && !is_admin
                    && !unlocked_tokens.contains_key(&category.id);

                (!links.is_empty() || locked).then(|| (category, links, child_tabs))
            })
            .collect::<Vec<_>>()
    });

    let nav_categories = Memo::new(move |_| order_categories(&categories.get()));
    let visible_nav_categories = Memo::new(move |_| {
        let collapsed = collapsed_categories.get();
        nav_categories
            .get()
            .into_iter()
            .filter(|category| {
                category
                    .parent_id
                    .as_deref()
                    .map(|parent_id| !collapsed.contains(parent_id))
                    .unwrap_or(true)
            })
            .collect::<Vec<_>>()
    });

    Effect::new(move |_| {
        if default_collapse_applied.get_untracked() {
            return;
        }

        let root_ids = categories
            .get()
            .into_iter()
            .filter(|category| {
                let is_root = category
                    .parent_id
                    .as_deref()
                    .map_or(true, |parent_id| parent_id.is_empty())
                    && !category.is_subcategory.unwrap_or(false);
                is_root
            })
            .map(|category| category.id)
            .collect::<HashSet<_>>();

        if root_ids.is_empty() {
            return;
        }

        collapsed_categories.set(root_ids);
        default_collapse_applied.set(true);
    });

    let editing_link = Memo::new(move |_| {
        let id = editing_id.get()?;
        links.get().into_iter().find(|link| link.id == id)
    });

    let default_category = Memo::new(move |_| {
        let current = active.get();
        if current != "all"
            && categories
                .get()
                .iter()
                .any(|category| category.id == current)
        {
            current
        } else if categories
            .get()
            .iter()
            .any(|category| category.id == "common")
        {
            "common".to_string()
        } else {
            categories
                .get()
                .first()
                .map(|category| category.id.clone())
                .unwrap_or_else(|| "common".to_string())
        }
    });

    let submit_link = Callback::new(move |input: LinkFormInput| -> Result<(), String> {
        let LinkFormInput {
            id: edit_id,
            title,
            url: raw_url,
            description,
            category_id,
            is_private,
            pinned,
            icon,
            icon_type,
            keep_open,
        } = input;
        let url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url
        } else {
            format!("https://{raw_url}")
        };

        let normalized_url = normalize_url_for_dedup(&url);
        if let Some(duplicate) = links.get_untracked().iter().find(|link| {
            edit_id
                .as_ref()
                .map_or(true, |current_id| &link.id != current_id)
                && normalize_url_for_dedup(&link.url) == normalized_url
        }) {
            return Err(format!(
                "链接已存在：「{}」({})",
                duplicate.title, duplicate.url
            ));
        }

        let description = if description.is_empty() {
            None
        } else {
            Some(description)
        };

        let old_category_id = edit_id.as_ref().and_then(|id| {
            links
                .get_untracked()
                .iter()
                .find(|link| &link.id == id)
                .map(|link| link.category_id.clone())
        });
        let mut affected_category_ids = vec![category_id.clone()];
        if let Some(old_category_id) = old_category_id {
            if old_category_id != category_id {
                affected_category_ids.push(old_category_id);
            }
        }

        let mut next_links = links.get_untracked();
        let next_pinned_order = next_links
            .iter()
            .filter(|link| link.pinned == Some(true))
            .filter_map(|link| link.pinned_order)
            .max()
            .map(|order| order + 1)
            .unwrap_or(0);

        if let Some(id) = edit_id {
            if let Some(existing) = next_links.iter_mut().find(|link| link.id == id) {
                existing.title = title;
                existing.url = url;
                existing.description = description;
                existing.category_id = category_id;
                existing.is_private = Some(is_private);
                existing.pinned = Some(pinned);
                existing.pinned_order = if pinned {
                    Some(existing.pinned_order.unwrap_or(next_pinned_order))
                } else {
                    None
                };
                existing.icon = icon.clone();
                existing.icon_type = Some(icon_type.clone());
            }
        } else {
            let now = js_sys::Date::now() as u64;
            let random = (js_sys::Math::random() * 1_000_000_000.0) as u32;
            next_links.insert(
                0,
                LinkItem {
                    id: format!("{now}-{random}"),
                    title,
                    url,
                    description,
                    category_id,
                    created_at: now,
                    pinned: Some(pinned),
                    pinned_order: pinned.then_some(next_pinned_order),
                    is_private: Some(is_private),
                    icon,
                    icon_type: Some(icon_type),
                    ..LinkItem::default()
                },
            );
        }

        persist_links(next_links, affected_category_ids);
        form_dirty.set(false);
        if !keep_open {
            show_form.set(false);
            editing_id.set(None);
        }
        Ok(())
    });

    let start_edit = Callback::new(move |id: String| {
        form_dirty.set(false);
        editing_id.set(Some(id));
        show_form.set(true);
    });

    let cancel_form = Callback::new(move |_| {
        form_dirty.set(false);
        show_form.set(false);
        editing_id.set(None);
    });

    let request_cancel_form = Callback::new(move |_| {
        if form_dirty.get_untracked() {
            let confirmed = window()
                .and_then(|w| {
                    w.confirm_with_message("当前内容尚未保存，确定放弃修改并关闭吗？")
                        .ok()
                })
                .unwrap_or(false);
            if !confirmed {
                return;
            }
        }
        cancel_form.run(());
    });

    let open_add_form = Callback::new(move |_| {
        form_dirty.set(false);
        editing_id.set(None);
        show_form.set(true);
    });

    let delete_link = Callback::new(move |id: String| {
        let category_id = links
            .get_untracked()
            .iter()
            .find(|link| link.id == id)
            .map(|link| link.category_id.clone())
            .unwrap_or_else(|| "common".to_string());
        let next_links = links
            .get_untracked()
            .into_iter()
            .filter(|link| link.id != id)
            .collect::<Vec<_>>();
        persist_links(next_links, vec![category_id]);
    });

    let delete_and_close_link = Callback::new(move |id: String| {
        delete_link.run(id);
        cancel_form.run(());
    });

    let exit_batch_mode = Callback::new(move |_: ()| {
        batch_mode.set(false);
        selected_link_ids.set(HashSet::new());
        batch_move_target.set(String::new());
        batch_notice.set(None);
    });

    let toggle_batch_mode = Callback::new(move |_: ()| {
        if batch_mode.get_untracked() {
            exit_batch_mode.run(());
        } else {
            batch_notice.set(None);
            batch_move_target.set(String::new());
            toolbar_tools_open.set(true);
            batch_mode.set(true);
        }
    });

    let toggle_batch_selection = Callback::new(move |id: String| {
        batch_notice.set(None);
        selected_link_ids.update(|selected| {
            if !selected.insert(id.clone()) {
                selected.remove(&id);
            }
        });
    });

    let toggle_select_all = Callback::new(move |_: ()| {
        batch_notice.set(None);
        if batch_all_selected.get_untracked() {
            selected_link_ids.set(HashSet::new());
        } else {
            let ids = batch_scope_links
                .get_untracked()
                .into_iter()
                .map(|link| link.id)
                .collect::<HashSet<_>>();
            selected_link_ids.set(ids);
        }
    });

    let delete_selected_links = Callback::new(move |_: ()| {
        let selected = selected_batch_links.get_untracked();
        if selected.is_empty() {
            return;
        }
        let confirmed = window()
            .and_then(|w| {
                w.confirm_with_message(&format!(
                    "确定删除选中的 {} 个书签吗？",
                    selected.len()
                ))
                .ok()
            })
            .unwrap_or(false);
        if !confirmed {
            return;
        }

        let selected_ids = selected
            .iter()
            .map(|link| link.id.clone())
            .collect::<HashSet<_>>();
        let changed_categories = selected
            .iter()
            .map(|link| link.category_id.clone())
            .collect::<Vec<_>>();
        let next_links = links
            .get_untracked()
            .into_iter()
            .filter(|link| !selected_ids.contains(&link.id))
            .collect::<Vec<_>>();
        persist_links(next_links, changed_categories);
        exit_batch_mode.run(());
    });

    let move_selected_links = Callback::new(move |target_category_id: String| {
        let target_category_id = target_category_id.trim().to_string();
        let selected = selected_batch_links.get_untracked();
        if target_category_id.is_empty() || selected.is_empty() {
            batch_move_target.set(String::new());
            return;
        }

        let selected_ids = selected
            .iter()
            .map(|link| link.id.clone())
            .collect::<HashSet<_>>();
        let mut changed_categories = selected
            .iter()
            .map(|link| link.category_id.clone())
            .collect::<HashSet<_>>();
        changed_categories.insert(target_category_id.clone());

        let next_links = links
            .get_untracked()
            .into_iter()
            .map(|mut link| {
                if selected_ids.contains(&link.id) {
                    link.category_id = target_category_id.clone();
                }
                link
            })
            .collect::<Vec<_>>();
        persist_links(next_links, changed_categories.into_iter().collect());
        exit_batch_mode.run(());
    });

    let pin_selected_links = Callback::new(move |_: ()| {
        let selected = selected_batch_links.get_untracked();
        if selected.is_empty() {
            return;
        }
        let next_pinned = !batch_all_pinned.get_untracked();
        let selected_ids = selected
            .iter()
            .map(|link| link.id.clone())
            .collect::<HashSet<_>>();
        let changed_categories = selected
            .iter()
            .map(|link| link.category_id.clone())
            .collect::<Vec<_>>();
        let next_links = links
            .get_untracked()
            .into_iter()
            .map(|mut link| {
                if selected_ids.contains(&link.id) {
                    link.pinned = Some(next_pinned);
                }
                link
            })
            .collect::<Vec<_>>();
        persist_links(next_links, changed_categories);
        batch_notice.set(Some(if next_pinned {
            format!("已置顶 {} 个书签", selected.len())
        } else {
            format!("已取消置顶 {} 个书签", selected.len())
        }));
    });

    let private_selected_links = Callback::new(move |_: ()| {
        let selected = selected_batch_links.get_untracked();
        if selected.is_empty() {
            return;
        }
        let next_private = !batch_all_private.get_untracked();
        let selected_ids = selected
            .iter()
            .map(|link| link.id.clone())
            .collect::<HashSet<_>>();
        let changed_categories = selected
            .iter()
            .map(|link| link.category_id.clone())
            .collect::<Vec<_>>();
        let next_links = links
            .get_untracked()
            .into_iter()
            .map(|mut link| {
                if selected_ids.contains(&link.id) {
                    link.is_private = Some(next_private);
                }
                link
            })
            .collect::<Vec<_>>();
        persist_links(next_links, changed_categories);
        batch_notice.set(Some(if next_private {
            format!("已设为私人书签 {} 个", selected.len())
        } else {
            format!("已取消私人标记 {} 个", selected.len())
        }));
    });

    let copy_selected_links = Callback::new(move |_: ()| {
        let selected = selected_batch_links.get_untracked();
        let count = selected.len();
        let urls = selected
            .into_iter()
            .map(|link| link.url)
            .collect::<Vec<_>>()
            .join("\n");

        let Some(browser_window) = window() else {
            batch_notice.set(Some("当前浏览器不支持自动复制".to_string()));
            return;
        };
        let clipboard = browser_window.navigator().clipboard();

        spawn_local(async move {
            match JsFuture::from(clipboard.write_text(&urls)).await {
                Ok(_) => batch_notice
                    .set(Some(format!("已复制 {count} 个链接地址"))),
                Err(_) => batch_notice.set(Some("复制失败，请重试".to_string())),
            }
        });
    });

    let batch_selection = BatchSelection {
        active: batch_mode,
        selected_ids: selected_link_ids,
        toggle: toggle_batch_selection,
    };

    let open_settings = Callback::new(move |_: ()| {
        mobile_nav_open.set(false);
        show_settings.set(true);
    });
    let close_settings = Callback::new(move |_: ()| show_settings.set(false));

    let select_category = Callback::new(move |category_id: String| {
        query.set(String::new());

        if category_id == "all" {
            active.set("all".to_string());
            active_child_tab.set(None);
            request_category_scroll("top".to_string());
            return;
        }

        let all_categories = categories.get_untracked();
        let clicked_category = all_categories
            .iter()
            .find(|category| category.id == category_id)
            .cloned();
        let parent_id = clicked_category
            .as_ref()
            .and_then(|category| category.parent_id.clone())
            .filter(|parent_id| !parent_id.is_empty())
            .unwrap_or_else(|| category_id.clone());
        let root_id = root_category_id(&category_id, &all_categories);

        // The sidebar is an accordion: selecting any item in a root category
        // expands that branch and collapses the other root categories.
        collapsed_categories.update(|collapsed| {
            collapsed.clear();
            for category in &all_categories {
                let is_root = category
                    .parent_id
                    .as_deref()
                    .map_or(true, |parent_id| parent_id.is_empty())
                    && !category.is_subcategory.unwrap_or(false);
                if is_root && category.id != root_id {
                    collapsed.insert(category.id.clone());
                }
            }
        });

        let is_admin = token.get_untracked().is_some();
        let protected_category = clicked_category.filter(category_is_protected);
        let unlocked = category_tokens
            .get_untracked()
            .contains_key(&category_id);

        if !is_admin && !unlocked {
            if let Some(category) = protected_category {
                unlock_target.set(Some(category));
                return;
            }
        }

        active.set(parent_id.clone());
        let is_child_selection = parent_id != category_id;
        active_child_tab.set(is_child_selection.then_some(category_id.clone()));
        let scroll_id = if is_child_selection && subcategory_layout.get() == "vertical" {
            category_id
        } else {
            parent_id
        };
        request_category_scroll(scroll_id);
    });

    let handle_nav_select = Callback::new(move |category_id: String| {
        let all_categories = categories.get_untracked();
        let clicked_category = all_categories
            .iter()
            .find(|category| category.id == category_id);
        let is_root_with_children = clicked_category
            .map(|category| {
                let is_root = normalized_parent_id(category).is_none()
                    && !category.is_subcategory.unwrap_or(false);
                let has_children = all_categories.iter().any(|item| {
                    normalized_parent_id(item) == Some(category_id.as_str())
                });
                let protected = category_is_protected(category);
                is_root && has_children && !protected
            })
            .unwrap_or(false);

        // 窄屏抽屉中，含子分类的顶级分类第一次点击只展开分支；
        // 选择具体子分类或叶子分类后再关闭抽屉并滚动定位。
        if is_narrow_drawer_layout() && is_root_with_children {
            collapsed_categories.update(|collapsed| {
                let is_collapsed = collapsed.contains(&category_id);
                if is_collapsed {
                    collapsed.remove(&category_id);
                } else {
                    collapsed.insert(category_id.clone());
                }

                for category in &all_categories {
                    let is_other_root = category.id != category_id
                        && normalized_parent_id(category).is_none()
                        && !category.is_subcategory.unwrap_or(false);
                    if is_other_root {
                        collapsed.insert(category.id.clone());
                    }
                }
            });
            return;
        }

        select_category.run(category_id);
        mobile_nav_open.set(false);
    });

    let unlock_category = Callback::new(
        move |(category_id, unlock_token, unlocked_links): (String, String, Vec<LinkItem>)| {
            let target_id = category_id.clone();
            api::save_category_token(&category_id, &unlock_token);
            category_tokens.update(|tokens| {
                tokens.insert(category_id.clone(), unlock_token);
            });

            let mut next_links = links
                .get_untracked()
                .into_iter()
                .filter(|link| link.category_id != category_id)
                .collect::<Vec<_>>();
            next_links.extend(unlocked_links);
            links.set(next_links.clone());
            let all_categories = categories.get_untracked();
            api::write_cache(&CacheData {
                links: next_links,
                categories: all_categories.clone(),
            });

            let parent_id = all_categories
                .into_iter()
                .find(|category| category.id == target_id)
                .and_then(|category| category.parent_id)
                .filter(|parent_id| !parent_id.is_empty())
                .unwrap_or_else(|| target_id.clone());

            request_category_scroll(parent_id.clone());
            unlock_target.set(None);
            active.set(parent_id.clone());
            active_child_tab.set((parent_id != target_id).then_some(target_id));
            reload.update(|value| *value += 1);
        },
    );

    let save_categories = Callback::new(move |next_categories: Vec<Category>| {
        let old_ids = categories
            .get_untracked()
            .into_iter()
            .map(|category| category.id)
            .collect::<HashSet<_>>();
        let new_ids = next_categories
            .iter()
            .map(|category| category.id.clone())
            .collect::<HashSet<_>>();
        let removed_ids = old_ids.difference(&new_ids).cloned().collect::<HashSet<_>>();

        let old_links = links.get_untracked();
        let old_category_by_link = old_links
            .iter()
            .map(|link| (link.id.clone(), link.category_id.clone()))
            .collect::<HashMap<_, _>>();

        let next_links = old_links
            .into_iter()
            .map(|mut link| {
                if removed_ids.contains(&link.category_id) {
                    link.category_id = "common".to_string();
                }
                link
            })
            .collect::<Vec<_>>();

        let mut affected_category_ids = HashSet::new();
        for link in &next_links {
            let previous_category_id = old_category_by_link.get(&link.id);
            if previous_category_id != Some(&link.category_id) {
                affected_category_ids.insert(link.category_id.clone());
                if let Some(previous_id) = previous_category_id {
                    affected_category_ids.insert(previous_id.clone());
                }
            }
        }

        let changed_link_groups = affected_category_ids
            .into_iter()
            .map(|category_id| {
                let group = next_links
                    .iter()
                    .filter(|link| link.category_id == category_id)
                    .cloned()
                    .collect::<Vec<_>>();
                (category_id, group)
            })
            .collect::<HashMap<_, _>>();

        persist_category_changes(next_links, next_categories, changed_link_groups);
        show_categories.set(false);
    });

    let open_category_manager = Callback::new(move |_: ()| {
        mobile_nav_open.set(false);
        if token.get_untracked().is_some() {
            show_categories.set(true);
        } else {
            needs_login.set(true);
            show_login.set(true);
            save_error.set(Some("登录管理员后才能管理分类。".to_string()));
        }
    });

    let close_category_manager = Callback::new(move |_: ()| show_categories.set(false));
    let close_unlock = Callback::new(move |_: ()| unlock_target.set(None));

    let retry_sync = move |_| {
        if !pending_link_groups.get_untracked().is_empty() {
            flush_pending_link_groups();
        } else if pending_categories.get_untracked().is_some() {
            flush_pending_categories();
        } else if let Some(snapshot) = pending_snapshot.get_untracked() {
            sync_cloud(snapshot);
        }
    };

    let execute_search = Callback::new(move |_| {
        let keyword = query.get().trim().to_string();
        if keyword.is_empty() || search_engine.get() == "internal" {
            return;
        }
        let engine = search_engine.get();
        let base = if engine == "custom" {
            custom_search_url.get()
        } else {
            SEARCH_ENGINES
                .iter()
                .find(|(id, _, _)| *id == engine)
                .map(|(_, _, url)| (*url).to_string())
                .unwrap_or_default()
        };
        if base.trim().is_empty() {
            settings_message.set(Some("请先在设置中填写自定义搜索 URL。".to_string()));
            show_settings.set(true);
            return;
        }
        let search_url = format!("{}{}", base, js_sys::encode_uri_component(&keyword));
        if let Some(browser_window) = window() {
            let _ = browser_window.open_with_url(&search_url);
        }
    });

    let select_search_engine = Callback::new(move |engine: String| {
        search_engine.set(engine.clone());
        show_search_engines.set(false);

        let keyword = query.get().trim().to_string();
        if !keyword.is_empty() && engine != "internal" {
            execute_search.run(());
        }
    });

    let select_site_icon = Callback::new(move |file: web_sys::File| {
        site_icon_busy.set(true);
        site_icon_message.set(Some(("正在处理图标…".to_string(), false)));
        spawn_local(async move {
            match process_site_icon(&file).await {
                Ok(data_url) => {
                    site_icon.set(data_url);
                    site_icon_url.set(String::new());
                    site_icon_message.set(Some((
                        "图标已更新，点击“保存偏好设置”可同步到云端。".to_string(),
                        false,
                    )));
                }
                Err(error) => {
                    site_icon_message.set(Some((error, true)));
                }
            }
            site_icon_busy.set(false);
        });
    });

    let apply_site_icon_url = Callback::new(move |_| {
        let url = site_icon_url.get().trim().to_string();
        if url.is_empty() {
            site_icon_message.set(Some(("请先输入图片 URL。".to_string(), true)));
            return;
        }
        if !is_remote_site_icon(&url) {
            site_icon_message.set(Some((
                "仅支持 http(s)、协议相对地址或以 / 开头的站内图片路径。".to_string(),
                true,
            )));
            return;
        }
        site_icon.set(url.clone());
        site_icon_url.set(url);
        site_icon_message.set(Some((
            "图标 URL 已应用，点击“保存偏好设置”可同步到云端。".to_string(),
            false,
        )));
    });

    let clear_site_icon = Callback::new(move |_| {
        site_icon.set(String::new());
        site_icon_url.set(String::new());
        site_icon_message.set(Some((
            "已恢复默认图标，点击“保存偏好设置”可同步到云端。".to_string(),
            false,
        )));
    });

    let save_preferences = Callback::new(move |_| {
        let Some(auth_token) = token.get() else {
            settings_message.set(Some("浏览偏好已保存在本机；登录管理员后可同步登录安全与搜索配置。".to_string()));
            show_login.set(true);
            return;
        };

        let expiry_number = expiry_value
            .get()
            .trim()
            .parse::<u64>()
            .unwrap_or(1)
            .max(1);
        let mut ui = ui_config.get_untracked();
        if !ui.is_object() {
            ui = json!({});
        }
        if let Some(object) = ui.as_object_mut() {
            object.insert(
                "subcategoryLayout".to_string(),
                Value::String(subcategory_layout.get()),
            );
        }

        let mut search = search_config.get_untracked();
        if !search.is_object() {
            search = json!({});
        }
        if let Some(object) = search.as_object_mut() {
            object.insert(
                "defaultEngine".to_string(),
                Value::String(search_engine.get()),
            );
            object.insert(
                "customEngineUrl".to_string(),
                Value::String(custom_search_url.get()),
            );
        }

        let mut website = website_config.get_untracked();
        if !website.is_object() {
            website = json!({});
        }
        if let Some(object) = website.as_object_mut() {
            object.insert(
                "passwordExpiry".to_string(),
                json!({ "value": expiry_number, "unit": expiry_unit.get() }),
            );
            object.insert("singleDevice".to_string(), Value::Bool(single_device.get()));
            object.insert(
                "faviconUrl".to_string(),
                Value::String(site_icon.get()),
            );
            object.insert(
                "title".to_string(),
                Value::String(site_name.get().trim().to_string()),
            );
        }

        settings_busy.set(true);
        settings_message.set(None);
        spawn_local(async move {
            let result = async {
                api::save_config(&auth_token, "ui", &ui).await?;
                api::save_config(&auth_token, "search", &search).await?;
                api::save_config(&auth_token, "website", &website).await?;
                Ok::<(), api::SaveError>(())
            }
            .await;

            settings_busy.set(false);
            match result {
                Ok(()) => {
                    ui_config.set(ui);
                    search_config.set(search);
                    website_config.set(website);
                    settings_message.set(Some("设置已保存并同步。".to_string()));
                }
                Err(api::SaveError::Unauthorized) => {
                    api::clear_token();
                    token.set(None);
                    needs_login.set(true);
                    show_login.set(true);
                    settings_message.set(Some("登录已失效，请重新登录后保存。".to_string()));
                }
                Err(error) => settings_message.set(Some(error.to_string())),
            }
        });
    });

    let open_login = Callback::new(move |_: ()| {
        mobile_nav_open.set(false);
        show_login.set(true);
    });
    let cancel_login = Callback::new(move |_: ()| show_login.set(false));
    let logout = Callback::new(move |_: ()| {
        let public_categories = categories.get_untracked();
        api::write_cache(&CacheData {
            links: Vec::new(),
            categories: public_categories,
        });
        links.set(Vec::new());
        api::clear_category_tokens();
        category_tokens.set(HashMap::new());
        exit_batch_mode.run(());
        toolbar_tools_open.set(false);
        api::clear_token();
        token.set(None);
        active.set("all".to_string());
        needs_login.set(true);
        show_login.set(true);
        reload.update(|value| *value += 1);
    });

    view! {
        <div class=move || {
            let mut classes = vec!["app"];
            if mobile_nav_open.get() {
                classes.push("nav-open");
            }
            if batch_mode.get() {
                classes.push("batch-active");
            }
            classes.join(" ")
        }>
            <div class="shell">
                <div
                    class="sidebar-backdrop"
                    aria-hidden="true"
                    on:click=move |_| mobile_nav_open.set(false)
                ></div>
                <aside
                    id="mobile-category-drawer"
                    class=move || if mobile_nav_open.get() { "sidebar mobile-drawer-open" } else { "sidebar" }
                    aria-label="分类导航"
                >
                    <div class="sidebar-profile">
                        <span class="profile-glow profile-glow-one" aria-hidden="true"></span>
                        <span class="profile-glow profile-glow-two" aria-hidden="true"></span>
                        <div class="profile-primary">
                            <div class="profile-avatar" aria-hidden="true">
                                {move || {
                                    let icon = site_icon.get();
                                    if icon.trim().is_empty() {
                                        display_site_name(&site_name.get()).chars().next().unwrap_or('F').to_string().into_any()
                                    } else {
                                        view! {
                                            <img class="profile-avatar-image" src=icon alt="" />
                                        }
                                        .into_any()
                                    }
                                }}
                            </div>
                            <div class="profile-name" title=move || display_site_name(&site_name.get())>
                                {move || display_site_name(&site_name.get())}
                            </div>
                            <button
                                type="button"
                                class="drawer-close profile-close"
                                aria-label="关闭分类抽屉"
                                on:click=move |_| mobile_nav_open.set(false)
                            ></button>
                        </div>
                        <div class="profile-meta">
                            <span class="profile-count">
                                <strong>{move || display_links.get().len()}</strong>
                                " 个书签"
                            </span>
                            <span class="profile-divider" aria-hidden="true"></span>
                            <span class="profile-poem" title=move || daily_poem.get()>
                                {move || daily_poem.get()}
                            </span>
                        </div>
                    </div>
                    <nav class="nav-list">
                        <button
                            type="button"
                            class=move || if active.get() == "all" {
                                "nav-item nav-pinned-item active"
                            } else {
                                "nav-item nav-pinned-item"
                            }
                            on:click=move |_| handle_nav_select.run("all".to_string())
                        >
                            <span class="nav-leading-icon nav-grid-icon" aria-hidden="true"></span>
                            <span class="nav-label">"置顶"</span>
                            <span class="nav-count">{move || pinned_links.get().len()}</span>
                        </button>

                        <div class="nav-directory-head">
                            <span>"分类目录"</span>
                            {move || token.get().is_some().then(|| view! {
                                <button
                                    type="button"
                                    class="nav-directory-settings"
                                    title="管理分类"
                                    aria-label="管理分类"
                                    on:click=move |_| open_category_manager.run(())
                                ></button>
                            })}
                        </div>

                        <For
                            each=move || visible_nav_categories.get()
                            key=|category| category.id.clone()
                            children=move |category| {
                                let count_id = category.id.clone();
                                let child = category.parent_id.is_some()
                                    || category.is_subcategory.unwrap_or(false);
                                let has_children = categories
                                    .get_untracked()
                                    .iter()
                                    .any(|item| {
                                        item.parent_id.as_deref() == Some(count_id.as_str())
                                    });
                                let collapsed = {
                                    let collapsed_id = count_id.clone();
                                    Signal::derive(move || {
                                        collapsed_categories
                                            .get()
                                            .contains(&collapsed_id)
                                    })
                                };
                                let locked = !token.get().is_some()
                                    && category_is_protected(&category)
                                    && !category_tokens.get().contains_key(&category.id);
                                let scope_ids = descendant_ids(
                                    &count_id,
                                    &categories.get_untracked(),
                                );
                                let count = display_links
                                    .get()
                                    .iter()
                                    .filter(|link| scope_ids.contains(&link.category_id))
                                    .count();
                                view! {
                                    <CategoryNav
                                        category=category
                                        categories=categories
                                        active=active
                                        count=count
                                        locked=locked
                                        child=child
                                        has_children=has_children
                                        collapsed=collapsed
                                        on_select=handle_nav_select
                                    />
                                }
                            }
                        />
                    </nav>

                    <div class="sidebar-footer">
                        {move || {
                            if token.get().is_some() {
                                view! {
                                    <div class="sidebar-account-row">
                                        <button
                                            type="button"
                                            class="sidebar-footer-icon-btn"
                                            title="设置"
                                            aria-label="设置"
                                            on:click=move |_| open_settings.run(())
                                        >
                                            <span class="footer-settings-icon" aria-hidden="true"></span>
                                        </button>
                                        <button
                                            type="button"
                                            class="sidebar-account-btn is-logout"
                                            on:click=move |_| logout.run(())
                                        >
                                            <span class="account-icon" aria-hidden="true"></span>
                                            <span>"退出登录"</span>
                                        </button>
                                    </div>
                                }.into_any()
                            } else {
                                view! {
                                    <button
                                        type="button"
                                        class="sidebar-account-btn is-login"
                                        on:click=move |_| open_login.run(())
                                    >
                                        <span class="account-icon" aria-hidden="true"></span>
                                        <span>"管理员登录"</span>
                                    </button>
                                }.into_any()
                            }
                        }}
                    </div>
                </aside>

                <main class="content">
                    <div class="content-toolbar">
                        <button
                            type="button"
                            class="mobile-nav-btn"
                            aria-label="打开分类抽屉"
                            aria-controls="mobile-category-drawer"
                            on:click=move |_| mobile_nav_open.set(true)
                        >
                            <span aria-hidden="true"></span>
                        </button>
                        <div class="search content-search">
                            <button
                                type="button"
                                class="search-icon search-submit search-engine-trigger"
                                aria-haspopup="menu"
                                aria-expanded=move || show_search_engines.get().to_string()
                                aria-label=move || {
                                    let engine_name = SEARCH_ENGINES
                                        .iter()
                                        .find(|(id, _, _)| *id == search_engine.get().as_str())
                                        .map(|(_, name, _)| *name)
                                        .unwrap_or("搜索引擎");
                                    format!("当前为{engine_name}，点击切换搜索引擎")
                                }
                                title="切换搜索引擎"
                                on:click=move |_| {
                                    show_search_engines.update(|open| *open = !*open);
                                }
                            ></button>
                            {move || show_search_engines.get().then(|| view! {
                                <div
                                    class="search-engine-dismiss"
                                    aria-hidden="true"
                                    on:click=move |_| show_search_engines.set(false)
                                ></div>
                                <div class="search-engine-menu" role="menu" aria-label="选择搜索引擎">
                                    {SEARCH_ENGINES.iter().map(|(id, name, _)| {
                                        let engine_id = id.to_string();
                                        let active_id = engine_id.clone();
                                        let select_id = engine_id.clone();
                                        view! {
                                            <button
                                                type="button"
                                                role="menuitemradio"
                                                class=move || {
                                                    if search_engine.get() == active_id {
                                                        "search-engine-option is-active"
                                                    } else {
                                                        "search-engine-option"
                                                    }
                                                }
                                                aria-checked=move || {
                                                    (search_engine.get() == engine_id).to_string()
                                                }
                                                on:click=move |_| {
                                                    select_search_engine.run(select_id.clone());
                                                }
                                            >
                                                <span>{name.to_string()}</span>
                                                <span class="search-engine-check" aria-hidden="true"></span>
                                            </button>
                                        }
                                    }).collect::<Vec<_>>()}
                                </div>
                            })}
                            <input
                                type="search"
                                placeholder=move || {
                                    if is_internal_search.get() {
                                        "搜索标题、网址或描述".to_string()
                                    } else {
                                        "输入关键词后回车，在新标签页搜索互联网".to_string()
                                    }
                                }
                                prop:value=move || query.get()
                                on:input=move |ev| query.set(event_target_value(&ev))
                                on:keydown=move |ev| {
                                    if ev.key() == "Enter" {
                                        execute_search.run(());
                                    }
                                }
                            />
                        </div>
                        <div class="toolbar-actions">
                            <div
                                class=move || {
                                    if card_view.get() == "compact" {
                                        "view-toggle is-card"
                                    } else {
                                        "view-toggle is-list"
                                    }
                                }
                                role="group"
                                aria-label="书签布局样式"
                            >
                                <span class="view-toggle-indicator" aria-hidden="true"></span>
                                <button
                                    type="button"
                                    title="List view：长方形列表卡片"
                                    aria-label="List view，长方形列表卡片"
                                    aria-pressed=move || card_view.get() == "detailed"
                                    class=move || if card_view.get() == "detailed" { "active" } else { "" }
                                    on:click=move |_| card_view.set("detailed".to_string())
                                >
                                    "列表"
                                </button>
                                <button
                                    type="button"
                                    title="Card view：正方形图标卡片"
                                    aria-label="Card view，正方形图标卡片"
                                    aria-pressed=move || card_view.get() == "compact"
                                    class=move || if card_view.get() == "compact" { "active" } else { "" }
                                    on:click=move |_| card_view.set("compact".to_string())
                                >
                                    "卡片"
                                </button>
                            </div>
                            {move || token.get().is_some().then(|| view! {
                                <div class=move || {
                                    if toolbar_tools_open.get() {
                                        "tool-rail is-open"
                                    } else {
                                        "tool-rail"
                                    }
                                }>
                                    <div class="tool-rail-items" id="toolbar-tools-items">
                                        <div class="tool-rail-inner">
                                            <button
                                                type="button"
                                                class=move || if batch_mode.get() {
                                                    "batch-mode-toggle is-active"
                                                } else {
                                                    "batch-mode-toggle"
                                                }
                                                title=move || if batch_mode.get() {
                                                    "退出多选"
                                                } else {
                                                    "多选书签"
                                                }
                                                aria-label=move || if batch_mode.get() {
                                                    "退出多选"
                                                } else {
                                                    "多选书签"
                                                }
                                                aria-pressed=move || batch_mode.get().to_string()
                                                on:click=move |_| toggle_batch_mode.run(())
                                            >
                                                <span class="batch-mode-icon" aria-hidden="true"></span>
                                            </button>
                                        </div>
                                    </div>
                                    <span class="tool-rail-divider" aria-hidden="true"></span>
                                    <button
                                        type="button"
                                        class=move || {
                                            let mut class_name = "tool-rail-trigger".to_string();
                                            if toolbar_tools_open.get() {
                                                class_name.push_str(" is-open");
                                            }
                                            if batch_mode.get() {
                                                class_name.push_str(" has-active-tool");
                                            }
                                            class_name
                                        }
                                        title=move || if toolbar_tools_open.get() {
                                            "收起管理工具"
                                        } else {
                                            "展开管理工具"
                                        }
                                        aria-label=move || if toolbar_tools_open.get() {
                                            "收起管理工具"
                                        } else {
                                            "展开管理工具"
                                        }
                                        aria-expanded=move || toolbar_tools_open.get().to_string()
                                        aria-controls="toolbar-tools-items"
                                        on:click=move |_| {
                                            toolbar_tools_open.update(|open| *open = !*open);
                                        }
                                    >
                                        <span class="tool-rail-chevron" aria-hidden="true"></span>
                                    </button>
                                </div>
                            })}
                        </div>
                    </div>

                    <div class="section-head">
                        <h1>{move || if is_searching.get() { "搜索结果" } else { "全部网站" }}</h1>
                        <span>{move || {
                            let count = if is_searching.get() {
                                search_links.get().len()
                            } else {
                                display_links.get().len()
                            };
                            format!("{count} 条结果")
                        }}</span>
                    </div>

                    {move || save_error.get().map(|message| view! {
                        <div class="banner error-banner">
                            <span>{message}</span>
                            {move || pending_snapshot.get().is_some().then(|| view! {
                                <button type="button" on:click=retry_sync>"重试同步"</button>
                            })}
                        </div>
                    })}

                    {move || {
                        if loading.get() && links.get().is_empty() {
                            let skeleton_count = if card_view.get() == "compact" { 18 } else { 10 };
                            view! {
                                <div
                                    class=if card_view.get() == "compact" {
                                        "grid compact-grid skeleton-grid"
                                    } else {
                                        "grid detailed-grid skeleton-grid"
                                    }
                                    aria-label="正在加载书签"
                                >
                                    {(0..skeleton_count).map(|index| {
                                        view! {
                                            <div class="skeleton-card" style=format!("--delay:{}ms", index * 28)>
                                                <div class="skeleton-icon"></div>
                                                <div class="skeleton-lines">
                                                    <div class="skeleton-line title"></div>
                                                    <div class="skeleton-line desc"></div>
                                                    <div class="skeleton-line url"></div>
                                                </div>
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            }
                            .into_any()
                        } else if let Some(message) = error.get() {
                            view! {
                                <div class="state">
                                    <div>{message}</div>
                                    <button class="retry" on:click=move |_| {
                                        reload.update(|value| *value += 1);
                                    }>"重新加载"</button>
                                </div>
                            }
                            .into_any()
                        } else if is_searching.get() {
                            if search_links.get().is_empty() {
                                view! { <div class="state">"没有找到匹配的书签"</div> }.into_any()
                            } else {
                                view! {
                                    <BookmarkGrid
                                        links=search_links
                                        view_mode=card_view
                                        auth_token=token
                                        on_manage=start_edit
                                        batch=batch_selection
                                    />
                                }
                                .into_any()
                            }
                        } else {
                            let pinned = pinned_links.get();
                            let sections = category_sections.get();
                            if pinned.is_empty() && sections.is_empty() {
                                view! { <div class="state">"当前还没有可显示的书签"</div> }.into_any()
                            } else {
                                view! {
                                    <div class="category-page">
                                        {(!pinned.is_empty()).then(|| {
                                            view! {
                                                <section class="category-section pinned-section">
                                                    <div class="category-section-head">
                                                        <span class="section-pin-icon" aria-hidden="true"></span>
                                                        <h2>"置顶 / 常用"</h2>
                                                        <span class="category-section-count">{pinned.len()}</span>
                                                    </div>
                                                    <BookmarkGrid
                                                        links=pinned_links
                                                        view_mode=card_view
                                                        auth_token=token
                                                        on_manage=start_edit
                                                        batch=batch_selection
                                                    />
                                                </section>
                                            }
                                        })}

                                        <For
                                            each=move || category_sections.get()
                                            key=|(category, _, _)| category.id.clone()
                                            children=move |(category, _, _)| {
                                                view! {
                                                    <CategorySection
                                                        category=category
                                                        all_links=display_links
                                                        categories=categories
                                                        active_parent=active
                                                        active_child=active_child_tab
                                                        view_mode=card_view
                                                        subcategory_layout=subcategory_layout
                                                        auth_token=token
                                                        unlock_tokens=category_tokens
                                                        on_manage=start_edit
                                                        on_select_category=select_category
                                                        batch=batch_selection
                                                    />
                                                }
                                            }
                                        />
                                    </div>
                                }
                                .into_any()
                            }
                        }
                    }}
                </main>
            </div>

            {move || {
                (token.get().is_some() && batch_mode.get()).then(|| {
                    let has_selection = batch_has_selection.get();
                    view! {
                        <div class="batch-dock" role="toolbar" aria-label="批量书签操作">
                            <div class="batch-dock-grid">
                                <span class=move || {
                                    if batch_has_selection.get() {
                                        "batch-count is-active"
                                    } else {
                                        "batch-count"
                                    }
                                }>
                                    {move || {
                                        let count = selected_batch_links.get().len();
                                        view! {
                                            <span class="batch-label-long">
                                                {if count > 0 { format!("{count} 项已选") } else { "批量选择".to_string() }}
                                            </span>
                                            <span class="batch-label-short" aria-hidden="true">
                                                {if count > 0 { format!("已选 {count}") } else { "多选".to_string() }}
                                            </span>
                                        }
                                    }}
                                </span>
                                <button
                                    type="button"
                                    class="batch-btn batch-btn-select batch-select"
                                    on:click=move |_| toggle_select_all.run(())
                                >
                                    {move || {
                                        if batch_all_selected.get() {
                                            view! {
                                                <span class="batch-label-long">"取消全选"</span>
                                                <span class="batch-label-short" aria-hidden="true">"取消"</span>
                                            }
                                        } else {
                                            view! {
                                                <span class="batch-label-long">"全选"</span>
                                                <span class="batch-label-short" aria-hidden="true">"全选"</span>
                                            }
                                        }
                                    }}
                                </button>
                                {move || batch_has_selection.get().then(|| view! {
                                    <button
                                        type="button"
                                        class="batch-btn batch-btn-pin batch-pin"
                                        on:click=move |_| pin_selected_links.run(())
                                    >
                                        <span class="batch-label-long">
                                            {move || if batch_all_pinned.get() { "取消置顶" } else { "置顶" }}
                                        </span>
                                        <span class="batch-label-short" aria-hidden="true">"置顶"</span>
                                    </button>
                                    <button
                                        type="button"
                                        class=move || if batch_all_private.get() {
                                            "batch-btn batch-btn-private batch-private is-active"
                                        } else {
                                            "batch-btn batch-btn-private batch-private"
                                        }
                                        aria-pressed=move || batch_all_private.get().to_string()
                                        on:click=move |_| private_selected_links.run(())
                                    >
                                        <span class="batch-label-long">
                                            {move || if batch_all_private.get() { "取消私人" } else { "设为私人" }}
                                        </span>
                                        <span class="batch-label-short" aria-hidden="true">"私人"</span>
                                    </button>
                                })}
                                {has_selection.then(|| view! {
                                    <div class="batch-move-field batch-move">
                                        <SelectMenu
                                            value=batch_move_target
                                            aria_label="移动选中书签到分类"
                                            placeholder="移动到分类"
                                            options=Signal::derive(move || batch_category_options.get())
                                            on_select=Callback::new(move |target: String| {
                                                move_selected_links.run(target);
                                            })
                                        />
                                    </div>
                                    <button
                                        type="button"
                                        class="batch-btn batch-btn-copy batch-copy"
                                        on:click=move |_| copy_selected_links.run(())
                                    >
                                        <span class="batch-label-long">"复制链接"</span>
                                        <span class="batch-label-short" aria-hidden="true">"复制"</span>
                                    </button>
                                    <button
                                        type="button"
                                        class="batch-btn batch-btn-delete batch-delete"
                                        on:click=move |_| delete_selected_links.run(())
                                    >
                                        "删除"
                                    </button>
                                })}
                                <button
                                    type="button"
                                    class="batch-btn batch-btn-cancel batch-exit"
                                    on:click=move |_| exit_batch_mode.run(())
                                >
                                    "完成"
                                </button>
                            </div>
                            {move || batch_notice.get().map(|message| view! {
                                <div class="batch-notice" role="status">{message}</div>
                            })}
                        </div>
                    }
                })
            }}

            <div class="fab-stack" role="group" aria-label="快捷操作">
                {move || {
                    token.get().is_some().then(|| {
                        view! {
                            <button
                                type="button"
                                class="fab fab-primary"
                                title="添加书签"
                                aria-label="添加书签"
                                on:click=move |_| open_add_form.run(())
                            ></button>
                        }
                    })
                }}
                {move || show_back_to_top.get().then(|| view! {
                    <button
                        type="button"
                        class="fab fab-secondary back-to-top-fab"
                        title="回到顶部"
                        aria-label="回到顶部"
                        on:click=move |_| {
                            if let Some(browser_window) = window() {
                                browser_window.scroll_to_with_x_and_y(0.0, 0.0);
                            }
                        }
                    ></button>
                })}
                <button
                    type="button"
                    class="fab fab-secondary mobile-drawer-fab"
                    title="打开分类目录"
                    aria-label="打开分类目录"
                    on:click=move |_| mobile_nav_open.set(true)
                ></button>
                <button
                    type="button"
                    class="fab fab-secondary theme-fab"
                    title=move || if theme.get() == "dark" { "切换浅色主题" } else { "切换深色主题" }
                    aria-label=move || if theme.get() == "dark" { "切换浅色主题" } else { "切换深色主题" }
                    on:click=move |_| {
                        theme.set(if theme.get() == "dark" {
                            "light".to_string()
                        } else {
                            "dark".to_string()
                        })
                    }
                ></button>
            </div>

            {move || {
                show_form.get().then(|| {
                    view! {
                        <div
                            class="modal-backdrop link-modal-backdrop"
                            on:click=move |_| request_cancel_form.run(())
                        >
                            <div
                                class="link-modal"
                                role="dialog"
                                aria-modal="true"
                                aria-label="书签编辑弹窗"
                                on:click=move |event| event.stop_propagation()
                            >
                                <LinkForm
                                    categories=categories.get()
                                    default_category=default_category.get()
                                    initial=editing_link.get()
                                    on_submit=submit_link
                                    on_cancel=request_cancel_form
                                    on_delete=Some(delete_and_close_link)
                                    dirty_state=form_dirty
                                />
                            </div>
                        </div>
                    }
                })
            }}

            {move || {
                show_settings.get().then(|| {
                    view! {
                        <div class="modal-backdrop" on:click=move |_| close_settings.run(())>
                            <div
                                class="settings-modal"
                                role="dialog"
                                aria-modal="true"
                                aria-label="设置"
                                on:click=move |event| event.stop_propagation()
                            >
                                <div class="modal-head">
                                    <h2>"设置"</h2>
                                    <button
                                        type="button"
                                        class="modal-close"
                                        aria-label="关闭设置"
                                        on:click=move |_| close_settings.run(())
                                    ></button>
                                </div>

                                <section class="settings-section">
                                    <h3>"外观"</h3>
                                    <label class="settings-field site-name-field">
                                        <span>"站点名称"</span>
                                        <input
                                            type="text"
                                            placeholder=DEFAULT_SITE_NAME
                                            aria-label="站点名称"
                                            maxlength="40"
                                            prop:value=move || site_name.get()
                                            on:input=move |ev| site_name.set(event_target_value(&ev))
                                        />
                                        <small>"用于侧边栏名称和浏览器标签标题；留空则显示默认名称。"</small>
                                    </label>
                                    <div class="settings-row settings-row-stack site-icon-setting">
                                        <div class="site-icon-head">
                                            <div class="site-icon-copy">
                                                <div class="settings-label">"站点图标"</div>
                                                <div class="settings-hint">
                                                    "用于侧边栏头像和浏览器标签图标，建议上传正方形图片。"
                                                </div>
                                            </div>
                                            <div class="site-icon-preview" aria-hidden="true">
                                                {move || {
                                                    let icon = site_icon.get();
                                                    if icon.trim().is_empty() {
                                                        display_site_name(&site_name.get()).chars().next().unwrap_or('F').to_string().into_any()
                                                    } else {
                                                        view! {
                                                            <img src=icon alt="" />
                                                        }
                                                        .into_any()
                                                    }
                                                }}
                                            </div>
                                        </div>
                                        <div class="site-icon-actions">
                                            <label class="ghost-btn file-button site-icon-upload">
                                                {move || if site_icon_busy.get() { "处理中…" } else { "上传图标" }}
                                                <input
                                                    type="file"
                                                    accept="image/png,image/jpeg,image/webp,image/svg+xml,image/*"
                                                    class="hidden-file"
                                                    disabled=move || site_icon_busy.get()
                                                    on:change=move |ev| {
                                                        let input = event_target::<web_sys::HtmlInputElement>(&ev);
                                                        if let Some(file) = input.files().and_then(|files| files.get(0)) {
                                                            select_site_icon.run(file);
                                                        }
                                                        input.set_value("");
                                                    }
                                                />
                                            </label>
                                            <button
                                                type="button"
                                                class="ghost-btn site-icon-reset"
                                                disabled=move || site_icon_busy.get() || site_icon.get().trim().is_empty()
                                                on:click=move |_| clear_site_icon.run(())
                                            >
                                                "恢复默认"
                                            </button>
                                        </div>
                                        <div class="site-icon-url-row">
                                            <input
                                                type="url"
                                                inputmode="url"
                                                placeholder="或输入图片 URL"
                                                aria-label="站点图标 URL"
                                                prop:value=move || site_icon_url.get()
                                                on:input=move |ev| {
                                                    site_icon_url.set(event_target_value(&ev));
                                                }
                                                on:keydown=move |ev| {
                                                    if ev.key() == "Enter" {
                                                        ev.prevent_default();
                                                        apply_site_icon_url.run(());
                                                    }
                                                }
                                            />
                                            <button
                                                type="button"
                                                class="ghost-btn site-icon-url-apply"
                                                disabled=move || site_icon_busy.get()
                                                on:click=move |_| apply_site_icon_url.run(())
                                            >
                                                "应用 URL"
                                            </button>
                                        </div>
                                        {move || site_icon_message.get().map(|(message, is_error)| {
                                            view! {
                                                <div class=if is_error { "site-icon-message is-error" } else { "site-icon-message is-success" }>
                                                    {message}
                                                </div>
                                            }
                                        })}
                                    </div>
                                    <div class="settings-row">
                                        <div>
                                            <div class="settings-label">"主题"</div>
                                            <div class="settings-hint">"选择浅色或深色界面"</div>
                                        </div>
                                        <div class="segmented-control">
                                            <button
                                                type="button"
                                                class=move || if theme.get() == "light" { "active" } else { "" }
                                                on:click=move |_| theme.set("light".to_string())
                                            >
                                                "浅色"
                                            </button>
                                            <button
                                                type="button"
                                                class=move || if theme.get() == "dark" { "active" } else { "" }
                                                on:click=move |_| theme.set("dark".to_string())
                                            >
                                                "深色"
                                            </button>
                                        </div>
                                    </div>
                                    <div class="settings-row">
                                        <div>
                                            <div class="settings-label">"书签布局"</div>
                                            <div class="settings-hint">"List 列表卡片或 Card 图标卡片"</div>
                                        </div>
                                        <div class="segmented-control">
                                            <button
                                                type="button"
                                                class=move || if card_view.get() == "detailed" { "active" } else { "" }
                                                on:click=move |_| card_view.set("detailed".to_string())
                                            >
                                                "List 列表"
                                            </button>
                                            <button
                                                type="button"
                                                class=move || if card_view.get() == "compact" { "active" } else { "" }
                                                on:click=move |_| card_view.set("compact".to_string())
                                            >
                                                "Card 卡片"
                                            </button>
                                        </div>
                                    </div>
                                </section>

                                <section class="settings-section">
                                    <h3>"分类与搜索"</h3>
                                    <div class="settings-row settings-row-stack">
                                        <div>
                                            <div class="settings-label">"子分类排布"</div>
                                            <div class="settings-hint">"垂直依次排列，或使用横向标签切换"</div>
                                        </div>
                                        <div class="segmented-control">
                                            <button
                                                type="button"
                                                class=move || if subcategory_layout.get() == "vertical" { "active" } else { "" }
                                                on:click=move |_| subcategory_layout.set("vertical".to_string())
                                            >
                                                "垂直排列"
                                            </button>
                                            <button
                                                type="button"
                                                class=move || if subcategory_layout.get() == "tab" { "active" } else { "" }
                                                on:click=move |_| subcategory_layout.set("tab".to_string())
                                            >
                                                "横向标签"
                                            </button>
                                        </div>
                                    </div>
                                    <div class="settings-row settings-row-stack">
                                        <div>
                                            <div class="settings-label">"默认搜索方式"</div>
                                            <div class="settings-hint">"站内搜索会实时筛选书签；外部引擎在回车后打开新标签页"</div>
                                        </div>
                                        <SelectMenu
                                            class="settings-select"
                                            value=search_engine
                                            aria_label="默认搜索方式"
                                            options=Signal::stored(
                                                SEARCH_ENGINES
                                                    .iter()
                                                    .map(|(id, name, _)| SelectOption::new(*id, *name))
                                                    .collect::<Vec<_>>()
                                            )
                                        />
                                    </div>
                                    {move || {
                                        (search_engine.get() == "custom").then(|| view! {
                                            <label class="settings-field">
                                                <span>"自定义搜索 URL"</span>
                                                <input
                                                    type="url"
                                                    placeholder="https://example.com/search?q="
                                                    prop:value=move || custom_search_url.get()
                                                    on:input=move |ev| custom_search_url.set(event_target_value(&ev))
                                                />
                                                <small>"关键词会直接拼接在 URL 末尾。"</small>
                                            </label>
                                        })
                                    }}
                                </section>

                                <section class="settings-section">
                                    <h3>"登录安全"</h3>
                                    <div class="settings-row settings-row-stack">
                                        <div>
                                            <div class="settings-label">"登录过期时间"</div>
                                            <div class="settings-hint">"新登录会话在指定时间后失效；永久有效仅建议私人设备使用"</div>
                                        </div>
                                        <div class="expiry-controls">
                                            <input
                                                type="number"
                                                min="1"
                                                aria-label="登录过期数值"
                                                prop:value=move || expiry_value.get()
                                                on:input=move |ev| expiry_value.set(event_target_value(&ev))
                                            />
                                            <SelectMenu
                                                value=expiry_unit
                                                aria_label="登录过期单位"
                                                options=Signal::stored(vec![
                                                    SelectOption::new("day", "天"),
                                                    SelectOption::new("week", "周"),
                                                    SelectOption::new("month", "月"),
                                                    SelectOption::new("year", "年"),
                                                ])
                                            />
                                        </div>
                                    </div>
                                    <label class="settings-check-row">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || single_device.get()
                                            on:change=move |ev| {
                                                single_device.set(event_target_checked(&ev));
                                            }
                                        />
                                        <span>
                                            <strong>"单设备登录"</strong>
                                            <small>"开启后，同类型的新登录会使旧会话立即失效；关闭则允许多设备同时在线。"</small>
                                        </span>
                                    </label>
                                </section>

                                <SecuritySection token=token />

                                <section class="settings-section">
                                    <h3>"管理员与同步"</h3>
                                    <div class="settings-row">
                                        <div>
                                            <div class="settings-label">
                                                {move || if token.get().is_some() { "已登录" } else { "未登录" }}
                                            </div>
                                            <div class="settings-hint">
                                                {move || if token.get().is_some() {
                                                    "书签、分类和私人内容可写入云端 KV"
                                                } else {
                                                    "仅可浏览公开书签，修改会暂存本机"
                                                }}
                                            </div>
                                        </div>
                                        {move || if token.get().is_some() {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="ghost-btn"
                                                    on:click=move |_| {
                                                        close_settings.run(());
                                                        logout.run(());
                                                    }
                                                >
                                                    "退出登录"
                                                </button>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="primary-btn"
                                                    on:click=move |_| {
                                                        close_settings.run(());
                                                        open_login.run(());
                                                    }
                                                >
                                                    "登录"
                                                </button>
                                            }.into_any()
                                        }}
                                    </div>
                                    <div class="settings-row">
                                        <div>
                                            <div class="settings-label">"云端数据"</div>
                                            <div class="settings-hint">
                                                {move || format!(
                                                    "{} 个书签 · {} 个分类",
                                                    links.get().len(),
                                                    categories.get().len()
                                                )}
                                            </div>
                                        </div>
                                        <button
                                            type="button"
                                            class="ghost-btn"
                                            on:click=move |_| {
                                                close_settings.run(());
                                                reload.update(|value| *value += 1);
                                            }
                                        >
                                            "重新加载"
                                        </button>
                                    </div>
                                </section>

                                <div class="settings-save-bar">
                                    <span class="settings-save-message">
                                        {move || settings_message.get().unwrap_or_default()}
                                    </span>
                                    <button
                                        type="button"
                                        class="primary-btn"
                                        prop:disabled=move || settings_busy.get()
                                        on:click=move |_| save_preferences.run(())
                                    >
                                        {move || if settings_busy.get() { "保存中…" } else { "保存偏好设置" }}
                                    </button>
                                </div>

                                <ExtensionSection />
                                <BackupSection
                                    links=links
                                    categories=categories
                                    token=token
                                    on_restore=restore_backup
                                />
                            </div>
                        </div>
                    }
                })
            }}

            {move || {
                show_login.get().then(|| {
                    view! {
                        <div class="modal-backdrop" role="presentation">
                            <LoginPanel
                                token=token
                                needs_login=needs_login
                                on_cancel=cancel_login
                            />
                        </div>
                    }
                })
            }}

            {move || {
                show_categories.get().then(|| {
                    view! {
                        <CategoryManagerModal
                            initial_categories=categories.get_untracked()
                            on_save=save_categories
                            on_cancel=close_category_manager
                        />
                    }
                })
            }}

            {move || {
                unlock_target.get().map(|category| {
                    view! {
                        <CategoryUnlockModal
                            category=category
                            on_unlock=unlock_category
                            on_cancel=close_unlock
                        />
                    }
                })
            }}
        </div>
    }
}
