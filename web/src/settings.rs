use crate::{
    icons::{CHOICES, IconMark},
    native,
};
use leptos::{prelude::*, task::spawn_local};
use mac_deck_shared::{
    Action, ButtonIcon, ConfiguredButton, DesktopSettings, InstalledApp, Meeting,
};
use serde::Serialize;

#[derive(Serialize)]
struct Save {
    buttons: Vec<ConfiguredButton>,
}

fn meeting_label(app: Meeting) -> &'static str {
    match app {
        Meeting::Zoom => "Zoom",
        Meeting::Teams => "Microsoft Teams",
        Meeting::GoogleMeet => "Google Meet",
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    let settings = RwSignal::new(None::<DesktopSettings>);
    let draft = RwSignal::new(Vec::<ConfiguredButton>::new());
    let apps = RwSignal::new(Vec::<InstalledApp>::new());
    let choice = RwSignal::new(String::new());
    let feedback = RwSignal::new(String::new());
    let pairing_code = RwSignal::new(String::new());
    let saving = RwSignal::new(false);

    spawn_local(async move {
        match native::call::<DesktopSettings>("desktop_settings", ()).await {
            Ok(loaded) => {
                draft.set(loaded.buttons.clone());
                settings.set(Some(loaded));
            }
            Err(error) => feedback.set(error),
        }
        match native::call("desktop_apps", ()).await {
            Ok(installed) => apps.set(installed),
            Err(error) => feedback.set(error),
        }
    });

    let add = move |_| {
        let selected = choice.get_untracked();
        let item = match selected.as_str() {
            "meeting:zoom" => Some(Meeting::Zoom),
            "meeting:teams" => Some(Meeting::Teams),
            "meeting:meet" => Some(Meeting::GoogleMeet),
            _ => None,
        };
        let (label, action) = if let Some(app) = item {
            (meeting_label(app).to_owned(), Action::Meeting { app })
        } else {
            let Some(app) = apps
                .with_untracked(|apps| apps.iter().find(|app| app.bundle_id == selected).cloned())
            else {
                return;
            };
            (
                app.name,
                Action::Launch {
                    bundle_id: app.bundle_id,
                },
            )
        };
        draft.update(|buttons| {
            let id = format!(
                "button-{}-{:x}",
                js_sys::Date::now() as u64,
                (js_sys::Math::random() * f64::from(u32::MAX)) as u32
            );
            buttons.push(ConfiguredButton {
                id,
                label,
                action,
                icon: ButtonIcon::Auto,
            });
        });
        choice.set(String::new());
    };

    let save = move |_| {
        if saving.get_untracked() {
            return;
        }
        saving.set(true);
        spawn_local(async move {
            let buttons = draft.get_untracked();
            let message = match native::call::<()>(
                "desktop_save",
                Save {
                    buttons: buttons.clone(),
                },
            )
            .await
            {
                Ok(()) => {
                    settings.update(|settings| {
                        if let Some(settings) = settings {
                            settings.buttons = buttons;
                        }
                    });
                    "保存しました".into()
                }
                Err(error) => error,
            };
            feedback.set(message);
            saving.set(false);
        });
    };

    let issue = move |_| {
        spawn_local(async move {
            match native::call::<String>("desktop_pair", ()).await {
                Ok(code) => {
                    pairing_code.set(code);
                    feedback.set(String::new());
                }
                Err(error) => feedback.set(error),
            }
        });
    };
    let revoke_pending = RwSignal::new(false);
    let revoke = move |_| {
        if !revoke_pending.get_untracked() {
            revoke_pending.set(true);
            return;
        }
        spawn_local(async move {
            match native::call::<()>("desktop_revoke", ()).await {
                Ok(()) => {
                    pairing_code.set(String::new());
                    feedback.set("全端末の登録を解除しました".into());
                }
                Err(error) => feedback.set(error),
            }
            revoke_pending.set(false);
        });
    };

    view! {
        <section class="settings">
            <div class="section-head">
                <h2>"ボタン設定"</h2>
                <button class="primary" on:click=save
                    disabled=move || saving.get() || settings.with(|settings| {
                        settings.as_ref().is_none_or(|settings| draft.with(|draft| &settings.buttons == draft))
                    })>"保存"</button>
            </div>
            <div class="button-list">
                <For each=move || draft.get() key=|button| button.id.clone()
                    children=move |button| view! { <ButtonRow button=button draft=draft /> } />
            </div>
            <div class="add-row">
                <select aria-label="追加する操作" prop:value=move || choice.get()
                    on:change=move |event| choice.set(event_target_value(&event))>
                    <option value="">"追加する操作を選択"</option>
                    <optgroup label="会議のマイク">
                        <option value="meeting:zoom">"Zoom"</option>
                        <option value="meeting:teams">"Microsoft Teams"</option>
                        <option value="meeting:meet">"Google Meet"</option>
                    </optgroup>
                    <optgroup label="インストール済みアプリ">
                        {move || apps.get().into_iter().map(|app| view! {
                            <option value=app.bundle_id>{app.name}</option>
                        }).collect_view()}
                    </optgroup>
                </select>
                <button class="secondary" disabled=move || choice.get().is_empty() || settings.get().is_none()
                    on:click=add>"追加"</button>
            </div>
            {move || settings.get().map(|settings| view! {
                <section class="pairing-settings">
                    <h2>"端末のペアリング"</h2>
                    <p class="address">{settings.origin}</p>
                    {settings.server_error.map(|error| view! { <p>{error}</p> })}
                    {(!settings.lan_enabled).then(|| view! {
                        <p>"現在はMac内から接続できます。Wi-Fi接続には設定ファイルでHTTPSを有効にしてください。"</p>
                    })}
                    <div class="add-row">
                        <button class="secondary" on:click=issue>"コードを発行"</button>
                        <button class="secondary" on:click=revoke>
                            {move || if revoke_pending.get() { "全端末の登録解除を確定" } else { "全端末の登録を解除" }}
                        </button>
                        <Show when=move || revoke_pending.get()>
                            <button class="secondary" on:click=move |_| revoke_pending.set(false)>"取り消す"</button>
                        </Show>
                    </div>
                    <Show when=move || !pairing_code.get().is_empty()>
                        <p class="pair-code"><strong>{move || pairing_code.get()}</strong>"（5分・1回限り）"</p>
                    </Show>
                    <p class="config-path">{settings.config_path}</p>
                </section>
            })}
            <p class="feedback" role="status">{move || feedback.get()}</p>
        </section>
    }
}

#[component]
fn ButtonRow(button: ConfiguredButton, draft: RwSignal<Vec<ConfiguredButton>>) -> impl IntoView {
    let microphone = matches!(button.action, Action::Meeting { .. });
    let picker_open = RwSignal::new(false);
    let id = StoredValue::new(button.id.clone());
    let selected_icon = Signal::derive(move || {
        draft.with(|buttons| {
            buttons
                .iter()
                .find(|item| id.with_value(|id| &item.id == id))
                .map_or(ButtonIcon::Auto, |button| button.icon)
        })
    });
    let target = match button.action {
        Action::Launch { bundle_id } => bundle_id,
        Action::Meeting { app } => format!("{}のマイク", meeting_label(app)),
    };
    let name_id = button.id.clone();
    let edit_id = button.id.clone();
    let up_id = button.id.clone();
    let down_id = button.id.clone();
    let remove_id = button.id;
    view! {
        <div class="editor-row">
            <div>
                <input type="text" aria-label="ボタン名"
                    prop:value=move || draft.with(|buttons| buttons.iter()
                        .find(|item| item.id == name_id).map(|item| item.label.clone()).unwrap_or_default())
                    on:input=move |event| draft.update(|buttons| {
                        if let Some(item) = buttons.iter_mut().find(|item| item.id == edit_id) {
                            item.label = event_target_value(&event);
                        }
                    }) />
                <small>{target}</small>
            </div>
            <div class="row-actions">
                <button class="secondary icon-picker-trigger" aria-label="アイコンを選ぶ"
                    aria-expanded=move || picker_open.get().to_string()
                    on:click=move |_| picker_open.update(|open| *open = !*open)>
                    {move || view! { <IconMark icon=selected_icon.get() microphone=microphone /> }}
                    "アイコン"
                </button>
                <button class="secondary" aria-label="上へ移動"
                    on:click=move |_| move_button(draft, &up_id, -1)>"↑"</button>
                <button class="secondary" aria-label="下へ移動"
                    on:click=move |_| move_button(draft, &down_id, 1)>"↓"</button>
                <button class="secondary" on:click=move |_| draft.update(|buttons| {
                    buttons.retain(|item| item.id != remove_id);
                })>"削除"</button>
            </div>
            <Show when=move || picker_open.get()>
                <div class="icon-picker" role="group" aria-label="ボタンのアイコン">
                    {CHOICES.into_iter().map(|(icon, label)| view! {
                        <button class="secondary icon-choice"
                            aria-pressed=move || (selected_icon.get() == icon).to_string()
                            on:click=move |_| draft.update(|buttons| {
                                if let Some(button) = buttons.iter_mut()
                                    .find(|item| id.with_value(|id| &item.id == id)) {
                                    button.icon = icon;
                                }
                            })>
                            <IconMark icon=icon microphone=microphone />
                            <span>{label}</span>
                        </button>
                    }).collect_view()}
                </div>
            </Show>
        </div>
    }
}

fn move_button(draft: RwSignal<Vec<ConfiguredButton>>, id: &str, offset: isize) {
    draft.update(|buttons| {
        let Some(from) = buttons.iter().position(|button| button.id == id) else {
            return;
        };
        if let Some(to) = from
            .checked_add_signed(offset)
            .filter(|to| *to < buttons.len())
        {
            buttons.swap(from, to);
        }
    });
}
