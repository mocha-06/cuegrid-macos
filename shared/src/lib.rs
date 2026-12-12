use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Meeting {
    Zoom,
    Teams,
    GoogleMeet,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "reason", rename_all = "snake_case")]
pub enum Status {
    Ready,
    Muted,
    Live,
    Unavailable(String),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonIcon {
    #[default]
    Auto,
    Microphone,
    Camera,
    Display,
    Chat,
    Star,
    Bolt,
}

impl ButtonIcon {
    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Button {
    pub id: String,
    pub label: String,
    pub meeting: Option<Meeting>,
    pub status: Status,
    pub icon: ButtonIcon,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Report {
    pub message: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Pairing {
    pub code: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConfiguredButton {
    pub id: String,
    pub label: String,
    pub action: Action,
    #[serde(default, skip_serializing_if = "ButtonIcon::is_auto")]
    pub icon: ButtonIcon,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Launch { bundle_id: String },
    Meeting { app: Meeting },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct InstalledApp {
    pub bundle_id: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DesktopSettings {
    pub buttons: Vec<ConfiguredButton>,
    pub origin: String,
    pub config_path: String,
    pub lan_enabled: bool,
    pub server_error: Option<String>,
}
