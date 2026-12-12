use core_foundation::{
    array::CFArray,
    base::{CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
    url::CFURL,
};
use mac_deck_shared::{InstalledApp, Meeting, Status};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSBitmapImageFileType, NSBitmapImageRep, NSRunningApplication,
    NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::{
    collections::BTreeMap,
    ffi::c_void,
    path::{Path, PathBuf},
    process::Command,
    ptr,
    sync::atomic::{AtomicI32, Ordering},
    thread,
    time::{Duration, Instant},
};
use url::Url;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementGetPid(element: CFTypeRef, pid: *mut i32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        name: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementSetAttributeValue(element: CFTypeRef, name: CFStringRef, value: CFTypeRef)
    -> i32;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGEventCreateKeyboardEvent(source: CFTypeRef, key: u16, key_down: bool) -> CFTypeRef;
    fn CGEventSetFlags(event: CFTypeRef, flags: u64);
    fn CGEventPostToPid(pid: i32, event: CFTypeRef);
}

impl Element {
    fn attr(&self, name: &str) -> Option<CFType> {
        let mut value = ptr::null();
        let name = CFString::new(name);
        // A successful Copy call returns an owned Core Foundation reference.
        let error = unsafe {
            AXUIElementCopyAttributeValue(
                self.0.as_CFTypeRef(),
                name.as_concrete_TypeRef(),
                &mut value,
            )
        };
        (error == 0 && !value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
    }

    fn from_value(value: CFType) -> Option<Self> {
        (value.type_of() == unsafe { AXUIElementGetTypeID() }).then_some(Self(value))
    }

    fn text(&self, name: &str) -> Option<String> {
        self.attr(name)?
            .downcast_into::<CFString>()
            .map(|text| text.to_string())
    }

    fn elements(&self, name: &str) -> Vec<Self> {
        let Some(values) = self
            .attr(name)
            .and_then(|value| value.downcast_into::<CFArray<*const c_void>>())
        else {
            return vec![];
        };
        values
            .iter()
            .take(500)
            .filter_map(|value| Self::from_value(unsafe { CFType::wrap_under_get_rule(*value) }))
            .collect()
    }

    fn children(&self) -> Vec<Self> {
        self.elements("AXChildren")
    }

    fn perform(&self, action: &str) -> bool {
        let action = CFString::new(action);
        unsafe {
            AXUIElementPerformAction(self.0.as_CFTypeRef(), action.as_concrete_TypeRef()) == 0
        }
    }

    fn is_meet_document(&self) -> bool {
        let Some(url) = self.attr("AXURL").and_then(|value| {
            if let Some(url) = value.downcast::<CFURL>() {
                return Some(url.get_string().to_string());
            }
            value.downcast_into::<CFString>().map(|url| url.to_string())
        }) else {
            return false;
        };
        is_meet_url(&url)
    }
}

struct Element(CFType);

fn is_meet_url(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    let slug = url.path().trim_matches('/');
    url.scheme() == "https"
        && url.host_str() == Some("meet.google.com")
        && slug.len() == 12
        && slug.bytes().enumerate().all(|(index, byte)| match index {
            3 | 8 => byte == b'-',
            _ => byte.is_ascii_lowercase(),
        })
}

fn request_chrome_accessibility(application: &Element, pid: i32) {
    static REQUESTED_PID: AtomicI32 = AtomicI32::new(0);
    // Chromium counts requests and may take a couple of seconds to publish the tree.
    if REQUESTED_PID.swap(pid, Ordering::Relaxed) != pid {
        let name = CFString::new("AXEnhancedUserInterface");
        unsafe {
            AXUIElementSetAttributeValue(
                application.0.as_CFTypeRef(),
                name.as_concrete_TypeRef(),
                CFBoolean::true_value().as_CFTypeRef(),
            )
        };
    }
}

fn meeting_bundle(meeting: Meeting) -> &'static str {
    match meeting {
        Meeting::Zoom => "us.zoom.xos",
        Meeting::Teams => "com.microsoft.teams2",
        Meeting::GoogleMeet => "com.google.Chrome",
    }
}

pub fn launch(bundle: &str) -> Result<(), String> {
    let result = Command::new("/usr/bin/open").args(["-b", bundle]).output();
    match result {
        Ok(output) if output.status.success() => Ok(()),
        Ok(_) => Err(format!("アプリを開けませんでした（{bundle}）")),
        Err(_) => Err("Macでアプリ起動を実行できませんでした".into()),
    }
}

pub(crate) fn installed_apps() -> BTreeMap<String, (InstalledApp, PathBuf)> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.insert(0, PathBuf::from(home).join("Applications"));
    }
    let mut apps = BTreeMap::new();
    for root in roots {
        scan_apps(&root, 2, &mut apps);
    }
    apps
}

fn scan_apps(directory: &Path, depth: u8, apps: &mut BTreeMap<String, (InstalledApp, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "app") {
            let Ok(info) = plist::Value::from_file(path.join("Contents/Info.plist")) else {
                continue;
            };
            let Some(info) = info.as_dictionary() else {
                continue;
            };
            let Some(bundle_id) = info
                .get("CFBundleIdentifier")
                .and_then(plist::Value::as_string)
            else {
                continue;
            };
            let name = ["CFBundleDisplayName", "CFBundleName"]
                .iter()
                .find_map(|key| info.get(key).and_then(plist::Value::as_string))
                .or_else(|| path.file_stem().and_then(|name| name.to_str()))
                .unwrap_or(bundle_id)
                .to_owned();
            apps.entry(bundle_id.to_owned()).or_insert_with(|| {
                (
                    InstalledApp {
                        bundle_id: bundle_id.to_owned(),
                        name,
                    },
                    path,
                )
            });
        } else if depth > 0 && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            scan_apps(&path, depth - 1, apps);
        }
    }
}

pub(crate) fn app_icon(bundle_id: &str) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let path = workspace
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))
            .and_then(|url| url.path())
            .or_else(|| {
                let (_, path) = installed_apps().remove(bundle_id)?;
                Some(NSString::from_str(path.to_str()?))
            })?;
        let icon = workspace.iconForFile(&path);
        let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(128.0, 128.0));
        // AppKit selects a representation appropriate for the requested bounds.
        let image = unsafe { icon.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
        // PNG needs no format-specific properties.
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        (png.length() <= 256 * 1024).then(|| png.to_vec())
    })
}

fn mute_state(label: &str) -> Option<bool> {
    let label = label
        .split(['(', '（', ',', '⌘'])
        .next()?
        .trim()
        .to_lowercase();
    match label.as_str() {
        "unmute"
        | "unmute my audio"
        | "unmute mic"
        | "unmute microphone"
        | "turn on microphone"
        | "turn on mic"
        | "ミュート解除"
        | "ミュートを解除"
        | "ミュート解除する"
        | "自分のオーディオをミュート解除"
        | "自分のオーディオをミュート解除する"
        | "自分のオーディオのミュートを解除"
        | "自分のオーディオのミュートを解除する"
        | "オーディオのミュート解除"
        | "オーディオのミュートを解除"
        | "マイクをオン"
        | "マイクをオンにする"
        | "マイクのミュート解除"
        | "マイクのミュートを解除" => Some(true),
        "mute"
        | "mute my audio"
        | "mute mic"
        | "mute microphone"
        | "turn off microphone"
        | "turn off mic"
        | "ミュート"
        | "自分のオーディオをミュート"
        | "自分のオーディオをミュートする"
        | "オーディオのミュート"
        | "マイクをオフ"
        | "マイクをオフにする"
        | "マイクのミュート"
        | "マイクをミュート" => Some(false),
        _ => None,
    }
}

const ZOOM_MEETING_WINDOW: &str = "zm.meeting.window.main";

fn zoom_meeting_window(application: &Element, focused: Option<Element>) -> Option<Element> {
    let is_meeting =
        |window: &Element| window.text("AXIdentifier").as_deref() == Some(ZOOM_MEETING_WINDOW);
    if let Some(window) = focused.filter(is_meeting) {
        return Some(window);
    }
    let mut windows = application
        .elements("AXWindows")
        .into_iter()
        .filter(is_meeting);
    let window = windows.next()?;
    windows.next().is_none().then_some(window)
}

fn zoom_menu_microphone(application: &Element) -> Option<(Element, bool)> {
    let menu_bar = Element::from_value(application.attr("AXMenuBar")?)?;
    let mut pending = menu_bar.children();
    let deadline = Instant::now() + Duration::from_millis(300);
    for _ in 0..300 {
        let element = pending.pop().filter(|_| Instant::now() < deadline)?;
        if element.text("AXIdentifier").as_deref() == Some("onMuteAudio:")
            && element.text("AXRole").as_deref() == Some("AXMenuItem")
            && element
                .attr("AXEnabled")
                .and_then(|value| value.downcast_into::<CFBoolean>())
                == Some(CFBoolean::true_value())
        {
            let muted = mute_state(&element.text("AXTitle")?)?;
            return Some((element, muted));
        }
        pending.extend(element.children());
    }
    None
}

fn is_leave_control(label: &str) -> bool {
    let label = label
        .split(['(', '（', ','])
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    matches!(
        label.as_str(),
        "leave"
            | "leave call"
            | "leave meeting"
            | "end"
            | "end meeting"
            | "end call"
            | "退出"
            | "退出する"
            | "退出します"
            | "会議から退出"
            | "会議から退出する"
            | "通話から退出"
            | "通話から退出する"
            | "通話を終了"
            | "終了"
            | "会議を終了"
    )
}

fn meet_document(root: Element) -> Result<Element, &'static str> {
    let mut pending = vec![root];
    let mut selected = None;
    let mut has_web_area = false;
    let deadline = Instant::now() + Duration::from_millis(750);
    for _ in 0..500 {
        let Some(element) = pending.pop().filter(|_| Instant::now() < deadline) else {
            break;
        };
        if element.text("AXRole").as_deref() == Some("AXWebArea") {
            has_web_area = true;
            if element.is_meet_document() {
                if selected.is_some() {
                    return Err("Chromeで操作する会議タブを一つ選択してください");
                }
                selected = Some(element);
            }
            // Only the browser's top-level page can establish the meeting origin.
            continue;
        }
        pending.extend(element.children().into_iter().rev());
    }
    selected.ok_or(if has_web_area {
        "ChromeでGoogle Meetの会議タブを選択してください"
    } else {
        "Chromeからタブ情報を取得できません。会議タブを選択してください"
    })
}

fn locate(meeting: Meeting) -> Result<(Element, bool), String> {
    if !unsafe { AXIsProcessTrusted() } {
        return Err("Macでアクセシビリティの許可が必要です".into());
    }
    let bundle = NSString::from_str(meeting_bundle(meeting));
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&bundle);
    let [app] = apps.to_vec().try_into().map_err(|_: Vec<_>| {
        if meeting == Meeting::GoogleMeet {
            "Google ChromeでMeetの会議を開いてください"
        } else {
            "対象のアプリを開いてください"
        }
    })?;
    let pid = app.processIdentifier();
    let raw = unsafe { AXUIElementCreateApplication(pid) };
    if raw.is_null() {
        return Err("対象のアプリを取得できませんでした".into());
    }
    let application = Element(unsafe { CFType::wrap_under_create_rule(raw) });
    unsafe { AXUIElementSetMessagingTimeout(application.0.as_CFTypeRef(), 0.2) };
    if meeting == Meeting::GoogleMeet {
        request_chrome_accessibility(&application, pid);
    }
    let root = application
        .attr("AXFocusedWindow")
        .or_else(|| application.attr("AXMainWindow"))
        .and_then(Element::from_value);
    if meeting == Meeting::Zoom {
        let window = zoom_meeting_window(&application, root)
            .ok_or("Zoomの会議ウインドウが見つかりません")?;
        return locate_controls(window, meeting)
            .or_else(|error| zoom_menu_microphone(&application).ok_or(error));
    }
    let root = root.ok_or("会議ウインドウを選択してください")?;
    if meeting == Meeting::GoogleMeet {
        return locate_controls(meet_document(root)?, meeting);
    }
    locate_controls(root, meeting)
}

fn locate_controls(root: Element, meeting: Meeting) -> Result<(Element, bool), String> {
    let mut pending = vec![(root, true)];
    let mut microphone = None;
    let mut has_leave_control = false;
    let deadline = Instant::now() + Duration::from_millis(750);
    let mut visited = 0;
    while let Some((element, is_root)) = pending.pop() {
        visited += 1;
        if visited > 1000 || Instant::now() >= deadline {
            return Err("会議のマイクを確認できませんでした".into());
        }

        let role = element.text("AXRole");
        if meeting == Meeting::GoogleMeet && !is_root && role.as_deref() == Some("AXWebArea") {
            continue;
        }
        pending.extend(
            element
                .children()
                .into_iter()
                .rev()
                .map(|child| (child, false)),
        );
        if !matches!(
            role.as_deref(),
            Some("AXButton" | "AXMenuButton" | "AXCheckBox")
        ) {
            continue;
        }

        let labels = ["AXTitle", "AXDescription", "AXHelp"]
            .into_iter()
            .filter_map(|attribute| element.text(attribute))
            .collect::<Vec<_>>();
        has_leave_control |= labels.iter().any(|label| is_leave_control(label));
        let mut states = labels.iter().filter_map(|label| mute_state(label));
        if let Some(muted) = states.next() {
            if microphone.is_some() || states.any(|other| muted != other) {
                return Err("会議のマイクを一つに特定できませんでした".into());
            }
            microphone = Some((element, muted));
        }
    }
    if meeting == Meeting::GoogleMeet {
        if !has_leave_control {
            return Err("Google Meetで会議に参加してください。退出ボタンが見つかりません".into());
        }
        return microphone
            .ok_or_else(|| "Google Meetの会議内でマイクボタンを読み取れません".into());
    }
    microphone
        .filter(|_| has_leave_control)
        .ok_or_else(|| "会議中のマイクを確認できません。対象の会議画面を選択してください".into())
}

pub fn status(meeting: Meeting) -> Status {
    match locate(meeting) {
        Ok((_, true)) => Status::Muted,
        Ok((_, false)) => Status::Live,
        Err(reason) => Status::Unavailable(reason),
    }
}

fn send_teams_mute_shortcut(microphone: &Element, expected_muted: bool) -> Result<(), String> {
    if !unsafe { CGPreflightPostEventAccess() } {
        return Err("Teamsにショートカットを送るにはMacでCueGridの操作を許可してください".into());
    }
    let mut pid = 0;
    if unsafe { AXUIElementGetPid(microphone.0.as_CFTypeRef(), &mut pid) } != 0 || pid <= 0 {
        return Err("Teamsの会議プロセスを確認できませんでした".into());
    }
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .filter(|app| {
            app.bundleIdentifier()
                .is_some_and(|id| id.to_string() == meeting_bundle(Meeting::Teams))
        })
        .ok_or("Teamsの会議プロセスが切り替わりました")?;
    let raw = unsafe { AXUIElementCreateApplication(pid) };
    if raw.is_null() {
        return Err("Teamsの会議ウインドウを取得できませんでした".into());
    }
    let application = Element(unsafe { CFType::wrap_under_create_rule(raw) });
    unsafe { AXUIElementSetMessagingTimeout(application.0.as_CFTypeRef(), 0.2) };
    let window = microphone
        .attr("AXWindow")
        .or_else(|| application.attr("AXFocusedWindow"))
        .and_then(Element::from_value)
        .ok_or("Teamsの会議ウインドウが見つかりません")?;
    let in_front =
        || app.isActive() && application.attr("AXFocusedWindow").as_ref() == Some(&window.0);
    if !in_front() {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
        window.perform("AXRaise");
        for _ in 0..10 {
            if in_front() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
    if !in_front() {
        return Err("Teamsの会議ウインドウを前面に出せませんでした".into());
    }

    let (_, muted) = locate_controls(Element(window.0.clone()), Meeting::Teams)?;
    if muted != expected_muted {
        return Err("マイクの状態が変わりました。表示を確認してください".into());
    }

    const KEY_M: u16 = 0x2e;
    const SHIFT_COMMAND: u64 = (1 << 17) | (1 << 20);
    let keyboard_event = |down| {
        let event = unsafe { CGEventCreateKeyboardEvent(ptr::null(), KEY_M, down) };
        if event.is_null() {
            return Err("Teamsのショートカットを作成できませんでした");
        }
        let event = unsafe { CFType::wrap_under_create_rule(event) };
        unsafe { CGEventSetFlags(event.as_CFTypeRef(), SHIFT_COMMAND) };
        Ok(event)
    };
    let down = keyboard_event(true)?;
    let up = keyboard_event(false)?;
    if !in_front() {
        return Err("Teamsの会議ウインドウが切り替わりました".into());
    }
    unsafe {
        CGEventPostToPid(pid, down.as_CFTypeRef());
        CGEventPostToPid(pid, up.as_CFTypeRef());
    }
    Ok(())
}

pub fn toggle(meeting: Meeting, expected_muted: bool) -> Result<bool, String> {
    let (element, muted) = locate(meeting)?;
    if muted != expected_muted {
        return Err("マイクの状態が変わりました。表示を確認してください".into());
    }

    if meeting == Meeting::Teams {
        send_teams_mute_shortcut(&element, muted)?;
    } else if !element.perform("AXPress") {
        return Err("会議アプリがマイク操作を受け付けませんでした".into());
    }
    for delay in [100, 200, 400, 800] {
        thread::sleep(Duration::from_millis(delay));
        if let Ok((_, now_muted)) = locate(meeting)
            && now_muted != muted
        {
            return Ok(now_muted);
        }
    }
    Err("操作後の状態を確認できませんでした。会議画面を確認してください".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_the_action_from_the_current_state() {
        assert_eq!(mute_state("Mute (⌘+Shift+M)"), Some(false));
        assert_eq!(mute_state("Unmute my audio"), Some(true));
        assert_eq!(mute_state("マイクをオンにする（⌘+D）"), Some(true));
        assert_eq!(mute_state("Mute all"), None);
        assert_eq!(mute_state("Microphone settings"), None);
    }

    #[test]
    fn recognizes_meet_controls_and_rejects_non_meeting_urls() {
        assert_eq!(mute_state("マイクをオン"), Some(true));
        assert_eq!(mute_state("マイクをオフ"), Some(false));
        assert_eq!(mute_state("マイクをオフにする ⌘ + D"), Some(false));
        assert!(is_leave_control("通話から退出する"));
        assert!(is_meet_url(
            "https://meet.google.com/abc-defg-hij?authuser=0"
        ));
        assert!(!is_meet_url("https://meet.google.com/"));
        assert!(!is_meet_url(
            "https://meet.google.com.example.net/abc-defg-hij"
        ));
    }

    #[test]
    fn recognizes_zoom_toolbar_and_menu_labels() {
        assert_eq!(mute_state("自分のオーディオをミュートする"), Some(false));
        assert_eq!(mute_state("自分のオーディオをミュート解除する"), Some(true));
        assert_eq!(mute_state("オーディオのミュート"), Some(false));
        assert_eq!(mute_state("オーディオのミュート解除"), Some(true));
        assert_eq!(mute_state("全員をミュート"), None);
    }

    #[test]
    fn recognizes_teams_toolbar_labels() {
        assert_eq!(mute_state("マイクのミュート"), Some(false));
        assert_eq!(mute_state("マイクのミュート解除"), Some(true));
        assert!(is_leave_control("退出します"));
        assert_eq!(mute_state("オーディオ オプションを開く"), None);
    }
}
