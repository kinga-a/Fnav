mod api;
mod app;
mod features;
mod select_menu;
mod types;

use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(|| view! { <app::App /> });
}
