mod icons;
mod native;
mod settings;

use gloo_net::http::{Request, Response};
use leptos::{mount::mount_to_body, prelude::*, task::spawn_local};
use mac_deck_shared::{Button, Pairing, Report, Status};
use serde::Serialize;
use std::time::Duration;

#[derive(Clone)]
enum Screen {
    Connecting,
    Pair,
    Deck(Vec<Button>),
    Offline,
}

#[derive(Serialize)]
struct ActionInput {
    expected_muted: Option<bool>,
}

async fn refresh(screen: RwSignal<Screen>) {
    if native::available() {
        match native::call("desktop_deck", ()).await {
            Ok(buttons) => show_deck(screen, buttons),
            Err(_) => screen.set(Screen::Offline),
        }
        return;
    }
    let Ok(response) = Request::get("/api/deck").send().await else {
        screen.set(Screen::Offline);
        return;
    };
    match response.status() {
        200 => match response.json::<Vec<Button>>().await {
            Ok(buttons) => show_deck(screen, buttons),
            Err(_) => screen.set(Screen::Offline),
        },
        401 => screen.set(Screen::Pair),
        _ => screen.set(Screen::Offline),
    }
}

fn show_deck(screen: RwSignal<Screen>, buttons: Vec<Button>) {
    if !screen.with_untracked(|current| matches!(current, Screen::Deck(old) if old == &buttons)) {
        screen.set(Screen::Deck(buttons));
    }
}

async fn response_message(response: Response, fallback: &str) -> String {
    response
        .json::<Report>()
        .await
        .map(|report| report.message)
        .unwrap_or_else(|_| fallback.to_owned())
}

#[component]
fn Deck() -> impl IntoView {
    let screen = RwSignal::new(Screen::Connecting);
    let busy = RwSignal::new(false);
    let pairing_code = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let show_settings = RwSignal::new(false);
    let is_native = native::available();

    let poll = move || {
        if !busy.get_untracked() {
            busy.set(true);
            spawn_local(async move {
                refresh(screen).await;
                busy.set(false);
            });
        }
    };
    poll();
    set_interval(poll, Duration::from_secs(4));

    let pair = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        message.set(String::new());
        let code = pairing_code.get_untracked();
        spawn_local(async move {
            let request = Request::post("/api/pair")
                .json(&Pairing { code })
                .expect("the pairing code serializes");
            match request.send().await {
                Ok(response) if response.ok() => {
                    pairing_code.set(String::new());
                    refresh(screen).await;
                }
                Ok(response) => {
                    message.set(response_message(response, "ペアリングできませんでした").await)
                }
                Err(_) => screen.set(Screen::Offline),
            }
            busy.set(false);
        });
    };

    view! {
        <main>
            <header class="masthead">
                <h1>"CueGrid"</h1>
                <div class="masthead-actions">
                    <span class="connection" class:connected=move || matches!(screen.get(), Screen::Deck(_))>
                        {move || match screen.get() {
                            Screen::Connecting => "接続を確認中",
                            Screen::Pair => "未登録",
                            Screen::Deck(_) if is_native => "Mac上で動作中",
                            Screen::Deck(_) => "Macに接続中",
                            Screen::Offline => "切断",
                        }}
                    </span>
                    <Show when=move || is_native>
                        <button type="button" class="settings-toggle"
                            aria-label=move || if show_settings.get() { "デッキへ戻る" } else { "設定" }
                            title=move || if show_settings.get() { "デッキへ戻る" } else { "設定" }
                            aria-controls="deck-settings"
                            aria-expanded=move || show_settings.get().to_string()
                            on:click=move |_| {
                                show_settings.update(|open| *open = !*open);
                                if !show_settings.get_untracked() { poll(); }
                            }>
                            <span aria-hidden="true">{move || if show_settings.get() { "←" } else { "⚙︎" }}</span>
                        </button>
                    </Show>
                </div>
            </header>
            <Show when=move || is_native>
                <div id="deck-settings" hidden=move || !show_settings.get()>
                    <settings::Settings />
                </div>
            </Show>
            <Show when=move || !show_settings.get()>
            {move || match screen.get() {
                Screen::Connecting => view! { <p>"Macに接続しています…"</p> }.into_any(),
                Screen::Offline => view! {
                    <section class="panel">
                        <h2>"Macに接続できません"</h2>
                        <p>"Macのホストが起動し、同じネットワークに接続していることを確認してください。"</p>
                        <button class="primary" on:click=move |_| poll()>"再接続"</button>
                    </section>
                }.into_any(),
                Screen::Pair => view! {
                    <form class="panel" on:submit=pair>
                        <h2>"端末をペアリング"</h2>
                        <label for="code">"Macに表示された10桁のコード"</label>
                        <input id="code" type="text" inputmode="numeric" autocomplete="one-time-code"
                            required maxlength="10" pattern="[0-9]{10}" prop:value=move || pairing_code.get()
                            on:input=move |event| pairing_code.set(event_target_value(&event)) />
                        <button class="primary" disabled=move || busy.get()>"接続"</button>
                    </form>
                }.into_any(),
                Screen::Deck(buttons) => view! {
                    <section class="grid" aria-label="操作ボタン">
                        {buttons.into_iter().map(|button| view! {
                            <Tile button=button screen=screen busy=busy message=message />
                        }).collect_view()}
                    </section>
                }.into_any(),
            }}
            <p class="feedback" role="status">{move || message.get()}</p>
            </Show>
        </main>
    }
}

#[component]
fn Tile(
    button: Button,
    screen: RwSignal<Screen>,
    busy: RwSignal<bool>,
    message: RwSignal<String>,
) -> impl IntoView {
    let (tone, caption, expected_muted) = match button.status {
        Status::Ready => ("launch", String::from("アプリを開く"), None),
        Status::Muted => ("muted", String::from("ミュート中"), Some(true)),
        Status::Live => ("live", String::from("マイクオン"), Some(false)),
        Status::Unavailable(reason) => ("unavailable", reason, None),
    };
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct NativeAction {
        id: String,
        expected_muted: Option<bool>,
    }

    let microphone = button.meeting.is_some();
    let muted = matches!(expected_muted, Some(true));
    let icon_id = button.id.clone();
    let id = button.id;
    let disabled = tone == "unavailable";
    let run = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        message.set(String::new());
        let path = format!("/api/buttons/{id}");
        let id = id.clone();
        spawn_local(async move {
            if native::available() {
                let input = NativeAction { id, expected_muted };
                let result = native::call::<Report>("desktop_run", input).await;
                message.set(
                    result
                        .map(|report| report.message)
                        .unwrap_or_else(|error| error),
                );
                refresh(screen).await;
                busy.set(false);
                return;
            }
            let request = Request::post(&path)
                .json(&ActionInput { expected_muted })
                .expect("the button input serializes");
            match request.send().await {
                Ok(response) => {
                    message
                        .set(response_message(response, "Macで操作を完了できませんでした").await);
                    refresh(screen).await;
                }
                Err(_) => screen.set(Screen::Offline),
            }
            busy.set(false);
        });
    };

    view! {
        <button class=format!("tile {tone}") disabled=move || disabled || busy.get() on:click=run>
            <icons::DeckIcon id=icon_id icon=button.icon microphone=microphone muted=muted />
            <span class="title">{button.label}</span>
            <span class="caption">{caption}</span>
        </button>
    }
}

fn main() {
    mount_to_body(Deck);
}
