use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::window;

use crate::api::{self, SaveError};
use crate::types::{CacheData, Category, LinkItem};

type LinkFormInput = (Option<String>, String, String, String, String);

#[component]
fn LinkCard(
    link: LinkItem,
    on_edit: Callback<String>,
    on_delete: Callback<String>,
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
    let delete_id = link.id.clone();
    let edit_id = link.id.clone();

    view! {
        <div class="link-card">
            <div class="card-actions">
                <button
                    type="button"
                    class="icon-btn edit-btn"
                    title="编辑书签"
                    aria-label="编辑书签"
                    on:click=move |_| on_edit.run(edit_id.clone())
                >
                    "✎"
                </button>
                <button
                    type="button"
                    class="icon-btn delete-btn"
                    title="删除书签"
                    aria-label="删除书签"
                    on:click=move |_| {
                        let confirmed = window()
                            .and_then(|w| {
                                w.confirm_with_message("确定删除这个书签吗？").ok()
                            })
                            .unwrap_or(false);
                        if confirmed {
                            on_delete.run(delete_id.clone());
                        }
                    }
                >
                    "×"
                </button>
            </div>
            <a class="link-main" href=link.url target="_blank" rel="noreferrer noopener">
                <div class="link-icon">
                    {match icon {
                        Some(src) => view! { <img src=src alt="" loading="lazy" /> }.into_any(),
                        None => view! { <span>{initial}</span> }.into_any(),
                    }}
                </div>
                <div class="link-text">
                    <div class="link-title">{link.title}</div>
                    {(!description.is_empty()).then(|| view! {
                        <div class="link-desc">{description.clone()}</div>
                    })}
                    <div class="link-url">{host}</div>
                </div>
            </a>
        </div>
    }
}

#[component]
fn LinkForm(
    categories: Vec<Category>,
    default_category: String,
    initial: Option<LinkItem>,
    on_submit: Callback<LinkFormInput>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let editing_id = initial.as_ref().map(|link| link.id.clone());
    let title = RwSignal::new(initial.as_ref().map(|link| link.title.clone()).unwrap_or_default());
    let url = RwSignal::new(initial.as_ref().map(|link| link.url.clone()).unwrap_or_default());
    let description = RwSignal::new(
        initial
            .as_ref()
            .and_then(|link| link.description.clone())
            .unwrap_or_default(),
    );
    let category_id = RwSignal::new(
        initial
            .as_ref()
            .map(|link| link.category_id.clone())
            .unwrap_or(default_category),
    );
    let is_editing = editing_id.is_some();

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let title_value = title.get().trim().to_string();
        let url_value = url.get().trim().to_string();
        if title_value.is_empty() || url_value.is_empty() {
            return;
        }
        on_submit.run((
            editing_id.clone(),
            title_value,
            url_value,
            description.get().trim().to_string(),
            category_id.get(),
        ));
    };

    view! {
        <form class="add-form" on:submit=submit>
            <div class="form-title">
                {if is_editing { "编辑书签" } else { "添加书签" }}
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
            <div class="form-row">
                <input
                    placeholder="描述（可选）"
                    prop:value=move || description.get()
                    on:input=move |ev| description.set(event_target_value(&ev))
                />
                <select
                    prop:value=move || category_id.get()
                    on:change=move |ev| category_id.set(event_target_value(&ev))
                >
                    {categories.into_iter().map(|category| {
                        view! {
                            <option value=category.id>{category.name}</option>
                        }
                    }).collect::<Vec<_>>()}
                </select>
            </div>
            <div class="form-actions">
                <button type="submit" class="primary-btn">
                    {if is_editing { "保存修改" } else { "添加书签" }}
                </button>
                <button type="button" class="ghost-btn" on:click=move |_| on_cancel.run(())>
                    "取消"
                </button>
            </div>
        </form>
    }
}

#[component]
fn LoginPanel(token: RwSignal<Option<String>>, needs_login: RwSignal<bool>) -> impl IntoView {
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
            <h3>管理员登录</h3>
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
                <button type="submit" disabled=move || loading.get()>
                    {move || if loading.get() { "登录中..." } else { "登录" }}
                </button>
                {move || error.get().map(|message| view! { <div class="error">{message}</div> })}
            </form>
        </div>
    }
}

#[component]
fn CategoryNav(
    category: Category,
    active: RwSignal<String>,
    links: Signal<Vec<LinkItem>>,
) -> impl IntoView {
    let id = category.id.clone();
    let label = category.name.clone();
    let button_id = id.clone();
    let count_id = id.clone();

    view! {
        <button
            type="button"
            class=move || if active.get() == id { "nav-item active" } else { "nav-item" }
            on:click=move |_| active.set(button_id.clone())
        >
            <span>{label}</span>
            <span class="nav-count">
                {move || links.get().iter().filter(|link| link.category_id == count_id).count()}
            </span>
        </button>
    }
}

#[component]
pub fn App() -> impl IntoView {
    let initial_cache = api::read_cache().unwrap_or_default();
    let token = RwSignal::new(api::get_token());
    let links = RwSignal::new(initial_cache.links);
    let categories = RwSignal::new(initial_cache.categories);
    let loading = RwSignal::new(links.get_untracked().is_empty());
    let error = RwSignal::new(None::<String>);
    let save_error = RwSignal::new(None::<String>);
    let pending_snapshot = RwSignal::new(None::<CacheData>);
    let needs_login = RwSignal::new(false);
    let active = RwSignal::new("all".to_string());
    let query = RwSignal::new(String::new());
    let show_form = RwSignal::new(false);
    let editing_id = RwSignal::new(None::<String>);
    let reload = RwSignal::new(0_u64);

    let sync_cloud = move |snapshot: CacheData| {
        let Some(auth_token) = token.get() else {
            return;
        };
        if auth_token.is_empty() {
            return;
        }

        pending_snapshot.set(Some(snapshot.clone()));
        save_error.set(None);
        spawn_local(async move {
            match api::save_snapshot(&auth_token, &snapshot).await {
                Ok(()) => pending_snapshot.set(None),
                Err(SaveError::Unauthorized) => {
                    api::clear_token();
                    token.set(None);
                    needs_login.set(true);
                    save_error.set(Some(SaveError::Unauthorized.to_string()));
                }
                Err(message) => save_error.set(Some(message.to_string())),
            }
        });
    };

    let persist = move |next_links: Vec<LinkItem>, next_categories: Vec<Category>| {
        links.set(next_links.clone());
        categories.set(next_categories.clone());
        let snapshot = CacheData {
            links: next_links,
            categories: next_categories,
        };
        api::write_cache(&snapshot);
        sync_cloud(snapshot);
    };

    Effect::new(move |_| {
        let current_token = token.get();
        let _ = reload.get();
        loading.set(links.get_untracked().is_empty());
        error.set(None);

        spawn_local(async move {
            match api::check_auth(&current_token).await {
                Ok(auth) => {
                    if auth.requires_auth == Some(true) && auth.token_valid == Some(false) {
                        if current_token.is_some() {
                            api::clear_token();
                            token.set(None);
                            return;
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
                    if data.requires_auth == Some(true) && data.token_valid == Some(false) {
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

    let visible_links = Memo::new(move |_| {
        let category_id = active.get();
        let keyword = query.get().trim().to_lowercase();

        links
            .get()
            .into_iter()
            .filter(|link| {
                let category_matches = category_id == "all" || link.category_id == category_id;
                let keyword_matches = keyword.is_empty()
                    || link.title.to_lowercase().contains(&keyword)
                    || link.url.to_lowercase().contains(&keyword)
                    || link
                        .description
                        .as_deref()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&keyword);
                category_matches && keyword_matches
            })
            .collect::<Vec<_>>()
    });

    let active_title = Memo::new(move |_| {
        let current = active.get();
        if current == "all" {
            "全部网站".to_string()
        } else {
            categories
                .get()
                .into_iter()
                .find(|category| category.id == current)
                .map(|category| category.name)
                .unwrap_or_else(|| "分类".to_string())
        }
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

    let submit_link = Callback::new(move |input: LinkFormInput| {
        let (edit_id, title, raw_url, description, category_id) = input;
        let url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url
        } else {
            format!("https://{raw_url}")
        };
        let description = if description.is_empty() {
            None
        } else {
            Some(description)
        };

        let mut next_links = links.get_untracked();
        if let Some(id) = edit_id {
            if let Some(existing) = next_links.iter_mut().find(|link| link.id == id) {
                existing.title = title;
                existing.url = url;
                existing.description = description;
                existing.category_id = category_id;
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
                    pinned: Some(false),
                    ..LinkItem::default()
                },
            );
        }

        persist(next_links, categories.get_untracked());
        show_form.set(false);
        editing_id.set(None);
    });

    let start_edit = Callback::new(move |id: String| {
        editing_id.set(Some(id));
        show_form.set(true);
    });

    let cancel_form = Callback::new(move |_| {
        show_form.set(false);
        editing_id.set(None);
    });

    let delete_link = Callback::new(move |id: String| {
        let next_links = links
            .get_untracked()
            .into_iter()
            .filter(|link| link.id != id)
            .collect::<Vec<_>>();
        persist(next_links, categories.get_untracked());
    });

    let retry_sync = move |_| {
        if let Some(snapshot) = pending_snapshot.get_untracked() {
            sync_cloud(snapshot);
        }
    };

    view! {
        <div class="app">
            <header class="topbar">
                <div class="brand">
                    <span class="brand-mark">"F"</span>
                    <span>"F-Nav Rust"</span>
                </div>
                <div class="search">
                    <span class="search-icon">"⌕"</span>
                    <input
                        type="search"
                        placeholder="搜索标题、网址或描述"
                        prop:value=move || query.get()
                        on:input=move |ev| query.set(event_target_value(&ev))
                    />
                </div>
                <button
                    class="top-add"
                    type="button"
                    on:click=move |_| {
                        if show_form.get() {
                            cancel_form.run(());
                        } else {
                            editing_id.set(None);
                            show_form.set(true);
                        }
                    }
                >
                    {move || if show_form.get() { "关闭" } else { "+ 添加" }}
                </button>
            </header>

            <div class="shell">
                <aside class="sidebar">
                    <nav class="nav-list">
                        <button
                            type="button"
                            class=move || if active.get() == "all" {
                                "nav-item active"
                            } else {
                                "nav-item"
                            }
                            on:click=move |_| active.set("all".to_string())
                        >
                            <span>"全部"</span>
                            <span class="nav-count">{move || links.get().len()}</span>
                        </button>

                        <For
                            each=move || categories.get()
                            key=|category| category.id.clone()
                            children=move |category| {
                                view! {
                                    <CategoryNav category=category active=active links=links.into() />
                                }
                            }
                        />
                    </nav>

                    {move || {
                        if needs_login.get() {
                            view! { <LoginPanel token=token needs_login=needs_login /> }.into_any()
                        } else {
                            ().into_any()
                        }
                    }}
                </aside>

                <main class="content">
                    <div class="section-head">
                        <h1>{move || active_title.get()}</h1>
                        <span>{move || format!("{} 条结果", visible_links.get().len())}</span>
                    </div>

                    {move || save_error.get().map(|message| view! {
                        <div class="banner error-banner">
                            <span>{message}</span>
                            {move || pending_snapshot.get().is_some().then(|| view! {
                                <button type="button" on:click=retry_sync>"重试同步"</button>
                            })}
                        </div>
                    })}

                    {move || show_form.get().then(|| view! {
                        <LinkForm
                            categories=categories.get()
                            default_category=default_category.get()
                            initial=editing_link.get()
                            on_submit=submit_link
                            on_cancel=cancel_form
                        />
                    })}

                    {move || {
                        if loading.get() && links.get().is_empty() {
                            view! {
                                <div class="state">
                                    <div class="spinner"></div>
                                    <div>"正在加载导航数据..."</div>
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
                        } else if visible_links.get().is_empty() {
                            view! { <div class="state">"当前分类暂无匹配书签"</div> }.into_any()
                        } else {
                            view! {
                                <div class="grid">
                                    <For
                                        each=move || visible_links.get()
                                        key=|link| link.id.clone()
                                        children=move |link| {
                                            view! {
                                                <LinkCard
                                                    link=link
                                                    on_edit=start_edit
                                                    on_delete=delete_link
                                                />
                                            }
                                        }
                                    />
                                </div>
                            }
                            .into_any()
                        }
                    }}
                </main>
            </div>
        </div>
    }
}
