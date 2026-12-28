use leptos::html;
use leptos::portal::Portal;
use leptos::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub depth: usize,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            depth: 0,
        }
    }

    pub fn with_depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }
}

#[component]
pub fn SelectMenu(
    value: RwSignal<String>,
    options: Signal<Vec<SelectOption>>,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] aria_label: String,
    #[prop(optional, into)] placeholder: String,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] on_select: Option<Callback<String>>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let trigger_ref = NodeRef::<html::Button>::new();
    let menu_style = RwSignal::new(String::new());

    let selected_label = Memo::new(move |_| {
        let current = value.get();
        options
            .get()
            .into_iter()
            .find(|option| option.value == current)
            .map(|option| option.label)
            .unwrap_or_else(|| {
                if current.is_empty() {
                    if placeholder.is_empty() {
                        "请选择".to_string()
                    } else {
                        placeholder.clone()
                    }
                } else {
                    current
                }
            })
    });

    let update_position = move || {
        let Some(button) = trigger_ref.get() else {
            return;
        };
        let rect = button.get_bounding_client_rect();
        let viewport_width = web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|value| value.as_f64())
            .unwrap_or(1280.0);
        let viewport_height = web_sys::window()
            .and_then(|window| window.inner_height().ok())
            .and_then(|value| value.as_f64())
            .unwrap_or(800.0);

        let width = rect.width().max(120.0).min(viewport_width - 16.0);
        let left = rect.left().max(8.0).min(viewport_width - width - 8.0);
        let option_count = options.get_untracked().len().max(1) as f64;
        let estimated_height = (option_count * 38.0 + 12.0).min(264.0);
        let space_below = viewport_height - rect.bottom() - 8.0;
        let open_upward = space_below < estimated_height && rect.top() > space_below;

        let vertical_position = if open_upward {
            format!("bottom:{}px;", viewport_height - rect.top() + 8.0)
        } else {
            format!("top:{}px;", rect.bottom() + 8.0)
        };

        menu_style.set(format!(
            "{vertical_position}left:{left}px;width:{width}px;"
        ));
    };

    let toggle = move |_| {
        if disabled {
            return;
        }
        if !open.get_untracked() {
            update_position();
        }
        open.update(|value| *value = !*value);
    };

    view! {
        <div class=format!("select-menu {class}")>
            <button
                type="button"
                class="select-menu-trigger"
                class:is-open=move || open.get()
                disabled=disabled
                aria-haspopup="listbox"
                aria-expanded=move || open.get().to_string()
                aria-label=aria_label.clone()
                node_ref=trigger_ref
                on:click=toggle
                on:keydown=move |event| {
                    if event.key() == "Escape" {
                        open.set(false);
                    }
                }
            >
                <span class="select-menu-value">{move || selected_label.get()}</span>
                <span class="select-menu-caret" aria-hidden="true"></span>
            </button>

            <Portal>
                <div
                    class=move || if open.get() {
                        "select-menu-dismiss is-open"
                    } else {
                        "select-menu-dismiss"
                    }
                    aria-hidden="true"
                    on:click=move |_| open.set(false)
                ></div>
                <div
                    class=move || if open.get() {
                        "select-menu-options is-open"
                    } else {
                        "select-menu-options"
                    }
                    role="listbox"
                    style=move || menu_style.get()
                    aria-label=aria_label.clone()
                >
                    {move || options.get().into_iter().map(|option| {
                        let option_value = option.value.clone();
                        let active_value = option.value.clone();
                        let select_value = option.value.clone();
                        let depth = option.depth;
                        view! {
                            <button
                                type="button"
                                role="option"
                                class=move || {
                                    if value.get() == active_value {
                                        "select-menu-option is-active"
                                    } else {
                                        "select-menu-option"
                                    }
                                }
                                style=format!("--option-depth:{depth}")
                                aria-selected=move || (value.get() == option_value).to_string()
                                on:click=move |_| {
                                    value.set(select_value.clone());
                                    if let Some(on_select) = on_select {
                                        on_select.run(select_value.clone());
                                    }
                                    open.set(false);
                                }
                            >
                                <span class="select-menu-option-text">
                                    {(depth > 0).then(|| view! {
                                        <span class="select-menu-branch" aria-hidden="true">"└"</span>
                                    })}
                                    <span>{option.label.clone()}</span>
                                </span>
                                <span class="select-menu-check" aria-hidden="true"></span>
                            </button>
                        }
                    }).collect::<Vec<_>>()}
                </div>
            </Portal>
        </div>
    }
}
