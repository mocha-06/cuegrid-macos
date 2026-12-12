use crate::{
    macos,
    sessions::{SESSION_LIFETIME, SessionStore},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use mac_deck_shared::{Action, Button, ConfiguredButton, Pairing, Report, Status};
use rand::{Rng, distr::Alphanumeric};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    error::Error,
    io::{self, BufRead},
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tower_http::services::ServeDir;
use url::Url;

const CODE_LIFETIME: Duration = Duration::from_secs(300);
const COOKIE: &str = "mac_deck_session";

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Config {
    listen: SocketAddr,
    origin: String,
    tls: Option<Tls>,
    buttons: Vec<ConfiguredButton>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tls {
    cert: PathBuf,
    key: PathBuf,
}

struct PairingCode {
    value: String,
    expires: Instant,
    attempts: u8,
}

pub(crate) struct Host {
    config: Config,
    buttons: RwLock<Vec<ConfiguredButton>>,
    pairing: Mutex<Option<PairingCode>>,
    sessions: SessionStore,
    app_icons: Mutex<HashMap<String, String>>,
    operations: tokio::sync::Mutex<()>,
}

#[derive(Deserialize)]
struct Run {
    expected_muted: Option<bool>,
}

pub(crate) type AppState = Arc<Host>;
type Failure = (StatusCode, Json<Report>);

fn fail(status: StatusCode, message: impl Into<String>) -> Failure {
    (
        status,
        Json(Report {
            message: message.into(),
        }),
    )
}

fn validate(config: &Config) -> Result<(), Box<dyn Error>> {
    let origin = Url::parse(&config.origin)?;
    if origin.origin().ascii_serialization() != config.origin {
        return Err("origin に末尾の / やパスを含めないでください".into());
    }
    match (&config.tls, origin.scheme()) {
        (Some(_), "https") => {}
        (None, "http")
            if config.listen.ip().is_loopback()
                && matches!(origin.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) => {}
        _ => return Err("LAN接続にはHTTPSのoriginとTLS証明書が必要です".into()),
    }
    validate_buttons(&config.buttons).map_err(Into::into)
}

fn validate_buttons(buttons: &[ConfiguredButton]) -> Result<(), String> {
    let mut ids = HashSet::new();
    for button in buttons {
        if button.id.is_empty()
            || !button
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !ids.insert(&button.id)
            || button.label.trim().is_empty()
        {
            return Err(format!("ボタンIDまたはラベルが無効です（{}）", button.id));
        }
        if let Action::Launch { bundle_id } = &button.action
            && (!bundle_id.contains('.')
                || !bundle_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
                || !bundle_id.starts_with(|ch: char| ch.is_ascii_alphanumeric()))
        {
            return Err(format!("バンドルIDが無効です（{}）", button.id));
        }
    }
    Ok(())
}

impl Host {
    pub(crate) fn new_pairing_code(&self) -> String {
        let value = format!("{:010}", rand::rng().random_range(0..10_000_000_000u64));
        let code = PairingCode {
            value: value.clone(),
            expires: Instant::now() + CODE_LIFETIME,
            attempts: 0,
        };
        *self.pairing.lock().unwrap() = Some(code);
        value
    }

    pub(crate) fn revoke(&self) -> Result<(), String> {
        let mut pairing = self.pairing.lock().unwrap();
        self.sessions
            .revoke(&self.config.origin)
            .map_err(|error| format!("端末の登録を解除できませんでした（{error}）"))?;
        *pairing = None;
        Ok(())
    }

    fn claim_pairing_code(&self, code: &str) -> Result<String, Failure> {
        let mut pending = self.pairing.lock().unwrap();
        let pairing = pending
            .as_mut()
            .filter(|pair| pair.expires > Instant::now() && pair.attempts < 5)
            .ok_or_else(|| fail(StatusCode::FORBIDDEN, "Macで新しいコードを発行してください"))?;
        pairing.attempts += 1;
        if !bool::from(pairing.value.as_bytes().ct_eq(code.trim().as_bytes())) {
            return Err(fail(
                StatusCode::FORBIDDEN,
                "ペアリングコードが一致しません",
            ));
        }
        let token: String = rand::rng()
            .sample_iter(Alphanumeric)
            .take(48)
            .map(char::from)
            .collect();
        self.sessions
            .insert(&self.config.origin, &token)
            .map_err(|error| {
                eprintln!("ペアリング情報を保存できませんでした（{error}）");
                fail(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Macにペアリング情報を保存できませんでした",
                )
            })?;
        *pending = None;
        Ok(token)
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn settings(&self) -> (Vec<ConfiguredButton>, String, bool) {
        (
            self.buttons.read().unwrap().clone(),
            self.config.origin.clone(),
            !self.config.listen.ip().is_loopback(),
        )
    }

    #[cfg(feature = "desktop")]
    pub(crate) fn save_buttons(
        &self,
        path: &std::path::Path,
        buttons: Vec<ConfiguredButton>,
    ) -> Result<(), String> {
        validate_buttons(&buttons)?;
        let mut current = self.buttons.write().unwrap();
        let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
        let mut config = toml::from_str::<Config>(&text).map_err(|error| error.to_string())?;
        config.buttons = buttons.clone();
        let config = toml::to_string_pretty(&config).map_err(|error| error.to_string())?;
        crate::sessions::replace_file(path, config.as_bytes())
            .map_err(|error| error.to_string())?;
        *current = buttons;
        Ok(())
    }

    fn check_origin(&self, headers: &HeaderMap) -> Result<(), Failure> {
        if headers
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
            == Some(self.config.origin.as_str())
        {
            Ok(())
        } else {
            Err(fail(
                StatusCode::FORBIDDEN,
                "Macに表示されたURLから接続してください",
            ))
        }
    }

    fn authorize(&self, headers: &HeaderMap) -> Result<(), Failure> {
        let cookie = headers
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok())
            .and_then(|cookies| {
                cookies.split(';').find_map(|cookie| {
                    let (name, value) = cookie.trim().split_once('=')?;
                    (name == COOKIE).then_some(value)
                })
            });
        let authorized = if let Some(token) = cookie {
            self.sessions
                .contains(&self.config.origin, token)
                .map_err(|error| {
                    eprintln!("ペアリング情報を読み込めませんでした（{error}）");
                    fail(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Macのペアリング情報を読み込めませんでした",
                    )
                })?
        } else {
            false
        };
        if authorized {
            Ok(())
        } else {
            Err(fail(
                StatusCode::UNAUTHORIZED,
                "Macで発行したコードでペアリングしてください",
            ))
        }
    }
}

async fn pair(
    State(host): State<AppState>,
    headers: HeaderMap,
    Json(Pairing { code }): Json<Pairing>,
) -> Result<Response, Failure> {
    host.check_origin(&headers)?;
    let pairing_host = host.clone();
    let token = tokio::task::spawn_blocking(move || pairing_host.claim_pairing_code(&code))
        .await
        .map_err(|_| {
            fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "ペアリングできませんでした",
            )
        })??;
    let secure = if host.config.tls.is_some() {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        SESSION_LIFETIME.as_secs(),
        secure,
    );
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap());
    Ok(response)
}

async fn deck(
    State(host): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Button>>, Failure> {
    host.authorize(&headers)?;
    current_deck(&host).await.map(Json)
}

pub(crate) async fn current_deck(host: &Host) -> Result<Vec<Button>, Failure> {
    let _guard = host.operations.lock().await;
    let buttons = host.buttons.read().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        buttons
            .into_iter()
            .map(|button| {
                let (meeting, status) = match button.action {
                    Action::Launch { .. } => (None, Status::Ready),
                    Action::Meeting { app } => (Some(app), macos::status(app)),
                };
                Button {
                    id: button.id,
                    label: button.label,
                    meeting,
                    status,
                    icon: button.icon,
                }
            })
            .collect()
    })
    .await
    .map_err(|_| {
        fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "状態を取得できませんでした",
        )
    })
}

pub(crate) async fn button_icon(host: AppState, id: String) -> Option<String> {
    let bundle = {
        let buttons = host.buttons.read().unwrap();
        let button = buttons
            .iter()
            .find(|button| button.id == id && button.icon.is_auto())?;
        match &button.action {
            Action::Launch { bundle_id } => bundle_id.clone(),
            Action::Meeting { .. } => return None,
        }
    };
    tokio::task::spawn_blocking(move || {
        let mut icons = host.app_icons.lock().unwrap();
        if let Some(icon) = icons.get(&bundle) {
            return Some(icon.clone());
        }
        let icon = format!(
            "data:image/png;base64,{}",
            STANDARD.encode(macos::app_icon(&bundle)?)
        );
        if icons.len() >= 128 {
            icons.clear();
        }
        icons.insert(bundle, icon.clone());
        Some(icon)
    })
    .await
    .ok()
    .flatten()
}

async fn icon(
    State(host): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Option<String>>, Failure> {
    host.authorize(&headers)?;
    Ok(Json(button_icon(host, id).await))
}

async fn run(
    State(host): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<Run>,
) -> Result<Json<Report>, Failure> {
    host.check_origin(&headers)?;
    host.authorize(&headers)?;
    execute_button(&host, id, input.expected_muted, || host.authorize(&headers))
        .await
        .map(Json)
}

pub(crate) async fn execute_button(
    host: &Host,
    id: String,
    expected_muted: Option<bool>,
    authorize: impl FnOnce() -> Result<(), Failure>,
) -> Result<Report, Failure> {
    let _guard = host.operations.lock().await;
    authorize()?;
    let button = host
        .buttons
        .read()
        .unwrap()
        .iter()
        .find(|button| button.id == id)
        .cloned()
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "ボタンが見つかりません"))?;

    tokio::task::spawn_blocking(move || match button.action {
        Action::Launch { bundle_id } => macos::launch(&bundle_id).map(|()| "アプリを開きました"),
        Action::Meeting { app } => match expected_muted {
            Some(muted) => macos::toggle(app, muted).map(|now_muted| {
                if now_muted {
                    "ミュートしました"
                } else {
                    "ミュートを解除しました"
                }
            }),
            None => Err("操作する前にマイクの状態を確認してください".into()),
        },
    })
    .await
    .map_err(|_| {
        fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Macで操作を実行できませんでした",
        )
    })?
    .map(|message| Report {
        message: message.into(),
    })
    .map_err(|message| fail(StatusCode::CONFLICT, message))
}

fn parse_config(path: &std::path::Path) -> Result<Config, Box<dyn Error>> {
    let mut config = toml::from_str::<Config>(&std::fs::read_to_string(path)?)?;
    validate(&config)?;
    if let Some(tls) = &mut config.tls {
        // Certificate paths are relative to the settings file, including when opened from Finder.
        let dir = path.parent().unwrap_or_else(|| std::path::Path::new(""));
        tls.cert = dir.join(&tls.cert);
        tls.key = dir.join(&tls.key);
    }
    Ok(config)
}

pub(crate) fn load(path: &std::path::Path) -> Result<AppState, Box<dyn Error>> {
    let config = parse_config(path)?;
    Ok(Arc::new(Host {
        buttons: RwLock::new(config.buttons.clone()),
        config,
        pairing: Mutex::new(None),
        sessions: SessionStore::new(path),
        app_icons: Mutex::new(HashMap::new()),
        operations: tokio::sync::Mutex::new(()),
    }))
}

#[cfg(feature = "desktop")]
pub(crate) fn import_config(path: &std::path::Path) -> Result<String, Box<dyn Error>> {
    let config = parse_config(&path.canonicalize()?)?;
    Ok(toml::to_string_pretty(&config)?)
}

async fn cache_policy(uri: Uri, mut response: Response) -> Response {
    let path = uri.path();
    let cache_control = if path.starts_with("/api/") {
        "no-store"
    } else {
        let hashed_asset = ["_bg.wasm", ".js", ".css"]
            .into_iter()
            .find_map(|suffix| path.strip_suffix(suffix))
            .and_then(|stem| stem.rsplit_once('-'))
            .is_some_and(|(_, hash)| {
                (8..=16).contains(&hash.len()) && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        if hashed_asset
            && (response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED)
        {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        }
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control),
    );
    response
}

fn browser_content_policy(index: &str) -> Result<HeaderValue, Box<dyn Error + Send + Sync>> {
    // Trunk emits an inline module to initialize WebAssembly. Allow the exact bundled script.
    let mut scripts = String::from("script-src 'self' 'wasm-unsafe-eval'");
    let mut html = index;
    while let Some((_, tag)) = html.split_once("<script ") {
        let (_, body) = tag.split_once('>').ok_or("Invalid bundled script tag")?;
        let (script, rest) = body
            .split_once("</script>")
            .ok_or("Unclosed bundled script")?;
        let hash = STANDARD.encode(Sha256::digest(script.as_bytes()));
        scripts.push_str(&format!(" 'sha256-{hash}'"));
        html = rest;
    }
    Ok(HeaderValue::from_str(&format!(
        "default-src 'self'; {scripts}; style-src 'self'; img-src 'self' data:; \
         connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"
    ))?)
}

pub(crate) async fn serve(
    host: AppState,
    assets: PathBuf,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let index = std::fs::read_to_string(assets.join("index.html")).map_err(|error| {
        format!(
            "配信用HTMLを読み込めません。webで trunk build --release を実行してください（{error}）"
        )
    })?;
    let content_policy = browser_content_policy(&index)?;
    let app = Router::new()
        .route("/api/pair", post(pair))
        .route("/api/deck", get(deck))
        .route("/api/buttons/{id}/icon", get(icon))
        .route("/api/buttons/{id}", post(run))
        .fallback_service(ServeDir::new(assets))
        .layer(axum::middleware::map_response(cache_policy))
        .layer(axum::middleware::map_response(
            move |mut response: Response| {
                let content_policy = content_policy.clone();
                async move {
                    let headers = response.headers_mut();
                    if headers
                        .get(header::CONTENT_TYPE)
                        .and_then(|value| value.to_str().ok())
                        .is_some_and(|value| value.starts_with("text/html"))
                    {
                        headers.insert(header::CONTENT_SECURITY_POLICY, content_policy);
                    }
                    headers.insert(
                        header::X_CONTENT_TYPE_OPTIONS,
                        HeaderValue::from_static("nosniff"),
                    );
                    headers.insert(
                        header::REFERRER_POLICY,
                        HeaderValue::from_static("no-referrer"),
                    );
                    response
                }
            },
        ))
        .with_state(host.clone());

    if let Some(tls) = &host.config.tls {
        let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(&tls.cert, &tls.key).await?;
        axum_server::bind_rustls(host.config.listen, tls)
            .serve(app.into_make_service())
            .await?;
    } else {
        let listener = tokio::net::TcpListener::bind(host.config.listen).await?;
        axum::serve(listener, app).await?;
    }
    Ok(())
}

fn print_pairing_code(host: &Host) {
    println!(
        "ペアリングコード（5分・1回限り） {}",
        host.new_pairing_code()
    );
}

pub async fn cli() -> Result<(), Box<dyn Error>> {
    let config_file = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "deck.toml".into());
    let host = load(std::path::Path::new(&config_file))?;
    println!("操作画面 {}", host.config.origin);
    println!("pair で新規コードを発行、revoke で全端末の登録を解除");
    print_pairing_code(&host);
    let terminal_host = host.clone();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            match line.trim() {
                "pair" => print_pairing_code(&terminal_host),
                "revoke" => match terminal_host.revoke() {
                    Ok(()) => println!("全端末の登録を解除しました"),
                    Err(error) => eprintln!("{error}"),
                },
                _ => {}
            }
        }
    });

    serve(host, PathBuf::from("web/dist"))
        .await
        .map_err(|error| -> Box<dyn Error> { error })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn paired_devices_survive_restart_and_revocation_stays_revoked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deck.toml");
        fs::write(&path, include_str!("../deck.example.toml")).unwrap();
        let first_host = load(&path).unwrap();
        let code = first_host.new_pairing_code();
        let mut pairing_headers = HeaderMap::new();
        pairing_headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:8443"),
        );
        let response = pair(State(first_host), pairing_headers, Json(Pairing { code }))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let mut device_headers = HeaderMap::new();
        device_headers.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());

        let restarted = load(&path).unwrap();
        assert!(restarted.authorize(&device_headers).is_ok());
        let stored = fs::read_to_string(path.with_extension("sessions.toml")).unwrap();
        assert!(!stored.contains(cookie.split_once('=').unwrap().1));
        restarted.revoke().unwrap();
        assert_eq!(
            load(&path)
                .unwrap()
                .authorize(&device_headers)
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[cfg(feature = "desktop")]
    #[tokio::test]
    async fn desktop_edits_update_the_shared_deck_and_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deck.toml");
        fs::write(&path, include_str!("../deck.example.toml")).unwrap();
        let host = load(&path).unwrap();
        let (mut buttons, _, _) = host.settings();
        buttons.retain(|button| matches!(button.action, Action::Launch { .. }));
        buttons.swap(0, 1);
        buttons[0].label = "テスト用".into();
        buttons[0].icon = mac_deck_shared::ButtonIcon::Star;
        host.save_buttons(&path, buttons.clone()).unwrap();

        let live = current_deck(&host).await.unwrap();
        assert_eq!(live[0].label, "テスト用");
        assert_eq!(live[0].id, "open-teams");
        assert_eq!(live[0].icon, mac_deck_shared::ButtonIcon::Star);
        assert_eq!(load(&path).unwrap().settings().0, buttons);

        let mut invalid = buttons.clone();
        invalid.push(buttons[0].clone());
        assert!(host.save_buttons(&path, invalid).is_err());
        assert_eq!(load(&path).unwrap().settings().0, buttons);
    }
}
