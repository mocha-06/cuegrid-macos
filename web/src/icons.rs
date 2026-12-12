use crate::native;
use gloo_net::http::Request;
use leptos::{prelude::*, task::spawn_local};
use mac_deck_shared::ButtonIcon;
use serde::Serialize;

pub const CHOICES: [(ButtonIcon, &str); 7] = [
    (ButtonIcon::Auto, "自動"),
    (ButtonIcon::Microphone, "マイク"),
    (ButtonIcon::Camera, "カメラ"),
    (ButtonIcon::Display, "画面"),
    (ButtonIcon::Chat, "チャット"),
    (ButtonIcon::Star, "スター"),
    (ButtonIcon::Bolt, "稲妻"),
];

#[component]
pub fn IconMark(icon: ButtonIcon, #[prop(optional)] microphone: bool) -> impl IntoView {
    let (glyph, class) = match (icon, microphone) {
        (ButtonIcon::Auto, false) => ("▦", "app"),
        (ButtonIcon::Auto | ButtonIcon::Microphone, _) => ("", "microphone"),
        (ButtonIcon::Camera, _) => ("▰", "camera"),
        (ButtonIcon::Display, _) => ("", "display"),
        (ButtonIcon::Chat, _) => ("•••", "chat"),
        (ButtonIcon::Star, _) => ("★", "star"),
        (ButtonIcon::Bolt, _) => ("ϟ", "bolt"),
    };
    view! { <span aria-hidden="true" class=format!("icon-mark icon-{class}")>{glyph}</span> }
}

#[derive(Serialize)]
struct IconRequest {
    id: String,
}

async fn load_icon(id: String) -> Option<String> {
    let source = if native::available() {
        native::call("desktop_icon", IconRequest { id })
            .await
            .ok()
            .flatten()
    } else {
        let response = Request::get(&format!("/api/buttons/{id}/icon"))
            .send()
            .await
            .ok()?;
        response.json::<Option<String>>().await.ok().flatten()
    };
    source.filter(|url| url.starts_with("data:image/png;base64,"))
}

#[component]
pub fn DeckIcon(id: String, icon: ButtonIcon, microphone: bool, muted: bool) -> impl IntoView {
    let source = RwSignal::new(None::<String>);
    if icon.is_auto() && !microphone {
        spawn_local(async move {
            let _ = source.try_set(load_icon(id).await);
        });
    }
    view! {
        <span class="tile-icon" class:icon-muted=muted aria-hidden="true">
            {move || source.get().map(|image| view! { <img src=image alt="" /> })}
            <Show when=move || source.with(Option::is_none)>
                <IconMark icon=icon microphone=microphone />
            </Show>
        </span>
    }
}
