use super::{
    listens::{Listen, Song},
    scrobble::Job,
    *,
};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, process::Command as Process};
use webview2_com::{
    ClearBrowsingDataCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    TrySuspendCompletedHandler,
};
use windows::Win32::{
    Foundation::{FILETIME, HWND},
    Graphics::Dwm::*,
    System::{ProcessStatus::*, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use windows::core::BOOL;

/// The public ID of this project's Discord application. It names the activity and is not a secret.
const DISCORD_APP: &str = "1586846267663843400";

pub const KEYS: [Command; 11] = [
    Command::Page("toggle"),
    Command::Page("previous"),
    Command::Page("next"),
    Command::Page("up"),
    Command::Page("down"),
    Command::Mini,
    Command::Show,
    Command::Widget,
    Command::Page("like"),
    Command::Page("shuffle"),
    Command::Page("repeat"),
];

const DEFAULT_KEYS: [u64; 11] = [80, 74, 75, 85, 68, 77, 83, 0, 0, 0, 0];

#[derive(Default)]
pub struct Desktop {
    pub config: Value,
    pub private: bool,
    pub playing: bool,
    pub suspend_at: Option<Instant>,
    pub sleeping: bool,
    pub updating: bool,
    pub status: String,
    pub output: Value,
    pub sample: Option<(Instant, u64)>,
    pub rpc: Option<std::sync::mpsc::Sender<Value>>,
    pub track: Value,
    last_notification: Value,
    pub generation: u64,
    pub connection: String,
    pub discord_clear_at: Option<Instant>,
    pub discord_paused: bool,
    pub alarm: Option<Instant>,
    pub scanning: bool,
    pub lyrics_gen: u64,
    pub lyrics_key: String,
    pub lyrics_status: String,
    pub lyrics_cache: HashMap<String, lyrics::LyricsResult>,
    pub taskbar: system::Taskbar,
    pub widget: Option<widget::DesktopWidget>,
    pub audio_watcher: Option<system::AudioWatcher>,
    pub paused_by_disconnect: Option<(String, Instant)>,
    pub resume_after_sleep: bool,
    pub resume_at: Option<Instant>,
    pub gaming_check_at: Option<Instant>,
    pub gaming_active: bool,
    pub battery_active: bool,
    pub eco_reason: &'static str,
    pub memory_check_at: Option<Instant>,
    pub last_reclaim: Option<Instant>,
    pub reclaim_status: String,
    pub progress_pos: f64,
    pub progress_dur: f64,
    pub accent_hex: String,
    pub liked: bool,
    /// Link to the current song and position, for recovery after a crash.
    pub spot: String,
    pub crashes: Vec<Instant>,
    /// Set while the sleep timer is fading the music out.
    pub fading_until: Option<Instant>,
    pub updated: bool,
    pub listen: Option<Listen>,
    pub scrobbler: Option<std::sync::mpsc::Sender<Job>>,
    pub scrobble_status: String,
    pub linking: bool,
    pub skips_video: String,
    pub output_device: Option<(String, String)>,
}

impl Desktop {
    pub fn load(data: &Path, private: bool) -> Self {
        let (config, damage) = store::read_settings(&data.join("desktop.json"));
        Self { config, private, status: damage.unwrap_or_default(), ..Self::default() }
    }
    fn on(&self, k: &str) -> bool {
        self.config[k] == true
    }
    fn number(&self, k: &str, d: u64) -> u64 {
        self.config[k].as_u64().unwrap_or(d)
    }
    fn widget_config(&self) -> widget::WidgetConfig {
        widget::WidgetConfig {
            opacity: self.number("widgetOpacity", 85).clamp(25, 100) as u8,
            click_through: self.on("widgetClickThrough"),
            pin: self.config["widgetPin"] != false,
            x: self.config["widgetX"].as_i64().and_then(|v| i32::try_from(v).ok()),
            y: self.config["widgetY"].as_i64().and_then(|v| i32::try_from(v).ok()),
        }
    }
}

pub fn resume_url(data: &Path) -> Option<String> {
    let url = fs::read_to_string(data.join("resume.txt")).ok()?;
    (url.starts_with("https://music.youtube.com/watch?v=")
        && url.len() < 512
        && host(&url).as_deref() == Some("music.youtube.com"))
    .then_some(url)
}

fn size(p: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(p) else { return 0 };
    use std::os::windows::fs::MetadataExt;
    if meta.file_attributes() & 0x400 != 0 {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    fs::read_dir(p).into_iter().flatten().flatten().map(|e| size(&e.path())).sum()
}

fn tool(name: &str) -> Process {
    let mut p = Process::new(
        PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join(name),
    );
    p.creation_flags(0x08000000);
    p
}

fn startup(enable: bool) -> Result<(), Error> {
    let mut reg = tool("reg.exe");
    reg.args([
        if enable { "add" } else { "delete" },
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "/v",
        "YTMusicSystem24",
        "/f",
    ]);
    if enable {
        reg.args([
            "/t",
            "REG_SZ",
            "/d",
            &format!("\"{}\" --tray", std::env::current_exe()?.display()),
        ]);
    }
    if !reg.output()?.status.success() {
        return Err("Could not change startup registration".into());
    }
    Ok(())
}

fn unix_time() -> u64 {
    std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
}

/// The keys that settings.js offers for global shortcuts.
fn key_name(code: u64) -> Option<String> {
    Some(match code {
        48..=57 | 65..=90 => (code as u8 as char).to_string(),
        112..=123 => format!("F{}", code - 111),
        32 => "Space".into(),
        33 => "Page Up".into(),
        34 => "Page Down".into(),
        35 => "End".into(),
        36 => "Home".into(),
        37 => "Left".into(),
        38 => "Up".into(),
        39 => "Right".into(),
        40 => "Down".into(),
        _ => return None,
    })
}

fn hotkeys(v: &Value) -> String {
    let mut failed = Vec::new();
    for i in 0..KEYS.len() {
        let id = 1700 + i as i32;
        unsafe {
            let _ = UnregisterHotKey(None, id);
        }
        if v["hotkeys"] != true {
            continue;
        }
        let code = v["keys"][i].as_u64().unwrap_or(DEFAULT_KEYS[i]);
        if code == 0 {
            continue;
        }
        let mods = match v["mods"].as_str() {
            Some("Ctrl+Shift") => MOD_CONTROL | MOD_SHIFT,
            Some("Alt+Shift") => MOD_ALT | MOD_SHIFT,
            _ => MOD_CONTROL | MOD_ALT,
        };
        let Some(name) = key_name(code) else { continue };
        if unsafe { RegisterHotKey(None, id, mods | MOD_NOREPEAT, code as u32) }.is_err() {
            failed.push(name);
        }
    }
    if failed.is_empty() {
        String::new()
    } else {
        format!("Unavailable hotkeys: {}", failed.join(", "))
    }
}

/// The user's own Discord application, or the built-in one when the field is empty.
fn discord_client(config: &Value) -> Option<&str> {
    match config["client"].as_str().map(str::trim) {
        None | Some("") => Some(DISCORD_APP),
        Some(id) => {
            ((16..=21).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
        }
    }
}

fn notification_icon(window: &Window) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: HWND(window.hwnd() as _),
        uID: 151,
        uFlags: NIF_STATE,
        dwState: NIS_HIDDEN,
        dwStateMask: NIS_HIDDEN,
        ..Default::default()
    }
}

fn balloon(window: &Window, item: &Value) {
    let mut data = notification_icon(window);
    let artist =
        item["artist"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or("YouTube Music");
    for (dest, text) in [
        (&mut data.szInfoTitle[..], item["title"].as_str().unwrap_or_default()),
        (&mut data.szInfo[..], artist),
    ] {
        let len = dest.len() - 1;
        for (out, ch) in dest.iter_mut().take(len).zip(text.encode_utf16()) {
            *out = ch
        }
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

impl App {
    pub fn remove_notification_icon(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &notification_icon(&self.window));
        }
    }
    pub fn read_startup(&mut self) {
        if self.desktop.private {
            return;
        }
        let enabled = tool("reg.exe")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "YTMusicSystem24",
            ])
            .output()
            .is_ok_and(|o| o.status.success());
        self.desktop.config["startup"] = json!(enabled);
    }
    pub fn init_desktop(&mut self, hidden: bool) {
        let keys = hotkeys(&self.desktop.config);
        if !keys.is_empty() {
            self.desktop.status = keys;
        }
        self.show_taskbar_buttons(true);
        self.window_style();
        self.sync_watchers();
        if hidden && self.tray.is_some() {
            self.in_tray = true;
            self.window.set_visible(false);
            self.update_away();
        } else if hidden {
            self.window.set_visible(true)
        }
        if self.desktop.on("autoClean") {
            self.clear_data("cache")
        }
        if self.desktop.on("updates") && !self.desktop.private {
            self.update_app()
        }
    }

    pub fn sync_watchers(&mut self) {
        // Core Audio disconnect/reconnect notifications: active only when enabled.
        let need_audio = ["pauseOnDisconnect", "smartResume", "eqSwitch"]
            .iter()
            .any(|option| self.desktop.on(option));
        if need_audio && self.desktop.audio_watcher.is_none() {
            self.desktop.audio_watcher = system::AudioWatcher::start(self.proxy.clone());
        } else if !need_audio {
            self.desktop.audio_watcher = None;
            self.desktop.paused_by_disconnect = None;
        }
        if self.desktop.on("eqSwitch") {
            self.apply_output_sound();
        }
        if !self.desktop.on("smartResume") {
            self.desktop.resume_after_sleep = false;
            self.desktop.resume_at = None;
        }

        // Gaming mode: check every 5s only when enabled.
        if self.desktop.on("gamingMode") {
            self.desktop.gaming_active = system::is_gaming();
            if self.desktop.gaming_check_at.is_none() {
                self.desktop.gaming_check_at = Some(Instant::now() + Duration::from_secs(5));
            }
        } else {
            self.desktop.gaming_active = false;
            self.desktop.gaming_check_at = None;
        }

        // Battery saver: checked immediately + on WM_POWERBROADCAST (no polling).
        self.desktop.battery_active = self.desktop.on("batterySaver") && system::on_battery();

        // Memory budget: checked every 60s only when threshold >= 150 MiB.
        if self.desktop.number("memoryBudget", 0) >= 150 {
            if self.desktop.memory_check_at.is_none() {
                self.desktop.memory_check_at = Some(Instant::now() + Duration::from_secs(60));
            }
        } else {
            self.desktop.memory_check_at = None;
        }

        // Native desktop widget: zero WebView overhead.
        if self.desktop.on("widget") {
            let cfg = self.desktop.widget_config();
            if let Some(w) = &self.desktop.widget {
                w.apply_config(&cfg);
            } else if let Some(w) = widget::DesktopWidget::create(self.proxy.clone(), &cfg) {
                if !self.desktop.accent_hex.is_empty() {
                    w.set_accent(&self.desktop.accent_hex);
                }
                w.update_track(
                    self.desktop.track["title"].as_str().unwrap_or_default(),
                    self.desktop.track["artist"].as_str().unwrap_or_default(),
                    self.desktop.playing,
                    self.desktop.progress_pos,
                    self.desktop.progress_dur,
                );
                w.set_liked(self.desktop.liked);
                self.desktop.widget = Some(w);
            }
        } else {
            self.desktop.widget = None;
        }

        // Taskbar progress.
        self.update_taskbar();
        self.update_eco();
    }

    fn update_taskbar(&mut self) {
        let hwnd = HWND(self.window.hwnd() as _);
        let enabled = self.desktop.on("taskbarProgress");
        let pos_ms = (self.desktop.progress_pos.max(0.0) * 1000.0) as u64;
        let dur_ms = (self.desktop.progress_dur.max(0.0) * 1000.0) as u64;
        self.desktop.taskbar.update(hwnd, enabled, self.desktop.playing, pos_ms, dur_ms);
        self.show_taskbar_buttons(false);
    }

    pub fn show_taskbar_buttons(&mut self, created: bool) {
        let hwnd = HWND(self.window.hwnd() as _);
        let (playing, liked) = (self.desktop.playing, self.desktop.liked);
        self.desktop.taskbar.show_buttons(hwnd, playing, liked, created);
    }

    fn store_config(&self) {
        let _ = store::write(
            &self.data.join("desktop.json"),
            self.desktop.config.to_string().as_bytes(),
        );
    }

    fn update_eco(&mut self) {
        let next = if self.desktop.gaming_active {
            "gaming"
        } else if self.desktop.battery_active {
            "battery"
        } else {
            ""
        };
        if next != self.desktop.eco_reason {
            self.desktop.eco_reason = next;
            self.push_eco();
            self.eco_status();
        }
    }

    pub fn push_eco(&self) {
        let reason = self.desktop.eco_reason;
        self.player_event("eco", json!({"active": !reason.is_empty(), "reason": reason}));
    }

    fn eco_status(&self) {
        let label = match self.desktop.eco_reason {
            "gaming" => "Gaming mode active — visual effects paused.",
            "battery" => "Battery saver active — visual effects paused.",
            _ => "Normal — all enabled effects active.",
        };
        self.settings_event("eco", json!(label));
    }

    pub fn toggle_widget(&mut self) {
        let next = !self.desktop.on("widget");
        self.desktop.config["widget"] = json!(next);
        self.store_config();
        self.sync_watchers();
        self.push_audio();
        self.desktop_settings();
    }

    pub fn widget_moved(&mut self, x: i32, y: i32) {
        self.desktop.config["widgetX"] = json!(x);
        self.desktop.config["widgetY"] = json!(y);
        self.store_config();
    }

    pub fn power_changed(&mut self, kind: u32) {
        match kind {
            // PBT_APMSUSPEND
            4 => {
                if self.desktop.playing && self.desktop.on("smartResume") {
                    self.desktop.resume_after_sleep = true;
                }
            }
            // PBT_APMRESUMESUSPENDED | PBT_APMRESUMEAUTOMATIC
            7 | 18 => {
                if self.desktop.resume_after_sleep && self.desktop.on("smartResume") {
                    self.desktop.resume_after_sleep = false;
                    self.desktop.resume_at = Some(Instant::now() + Duration::from_secs(3));
                }
            }
            // PBT_APMPOWERSTATUSCHANGE
            10 if self.desktop.on("batterySaver") => {
                self.desktop.battery_active = system::on_battery();
                self.update_eco();
            }
            _ => {}
        }
    }

    pub fn audio_changed(&mut self, change: system::AudioChange) {
        match change {
            system::AudioChange::Removed(id) => {
                if self.desktop.playing && self.desktop.on("pauseOnDisconnect") {
                    self.desktop.paused_by_disconnect = Some((id, Instant::now()));
                    self.tell_page("pause");
                }
            }
            system::AudioChange::DefaultChanged(id) => {
                if self.desktop.on("eqSwitch") {
                    self.apply_output_sound();
                    self.desktop_settings();
                }
                if self.desktop.playing && self.desktop.on("pauseOnDisconnect") {
                    if self
                        .desktop
                        .paused_by_disconnect
                        .as_ref()
                        .is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(2))
                    {
                        self.desktop.paused_by_disconnect = Some((id, Instant::now()));
                        self.tell_page("pause");
                    }
                } else if !self.desktop.playing
                    && self.desktop.on("smartResume")
                    && let Some((prev_id, at)) = &self.desktop.paused_by_disconnect
                    && at.elapsed() > Duration::from_secs(2)
                    && (prev_id.is_empty() || *prev_id == id)
                {
                    self.desktop.paused_by_disconnect = None;
                    self.desktop.resume_at = Some(Instant::now() + Duration::from_millis(1500));
                }
            }
            system::AudioChange::Added(id) => {
                if !self.desktop.playing
                    && self.desktop.on("smartResume")
                    && let Some((prev_id, at)) = &self.desktop.paused_by_disconnect
                    && at.elapsed() > Duration::from_secs(1)
                    && (prev_id.is_empty() || *prev_id == id || !id.is_empty())
                {
                    self.desktop.paused_by_disconnect = None;
                    self.desktop.resume_at = Some(Instant::now() + Duration::from_millis(1500));
                }
            }
        }
    }

    pub fn window_style(&self) {
        if let Ok(url) = self.webview.url()
            && url.starts_with("https://music.youtube.com/")
        {
            let _ = self.webview.evaluate_script(
                "window.ipc.postMessage(JSON.stringify({event:'caption',value:document.title}))",
            );
        }
        let h = HWND(self.window.hwnd() as _);
        unsafe {
            let custom = self.desktop.on("titlebar");
            for (attr, value) in [
                (DWMWA_CAPTION_COLOR, 0x141414u32),
                (DWMWA_TEXT_COLOR, 0xd6c779),
                (DWMWA_BORDER_COLOR, 0x584333),
            ] {
                let color = if custom { value } else { 0xffffffff };
                let _ = DwmSetWindowAttribute(h, attr, (&color as *const u32).cast(), 4);
            }
            let mini = self.full.is_some();
            let opacity =
                if mini { self.desktop.number("opacity", 100).clamp(35, 100) } else { 100 };
            let old = GetWindowLongW(h, GWL_EXSTYLE);
            let layer = WS_EX_LAYERED.0 as i32;
            if opacity < 100 {
                SetWindowLongW(h, GWL_EXSTYLE, old | layer);
                let _ = SetLayeredWindowAttributes(
                    h,
                    Default::default(),
                    (opacity * 255 / 100) as u8,
                    LWA_ALPHA,
                );
            } else if old & layer != 0 {
                SetWindowLongW(h, GWL_EXSTYLE, old & !layer);
            }
            if mini {
                self.window.set_resizable(self.desktop.on("resize"));
                self.window.set_always_on_top(self.desktop.config["pin"] != false);
            }
        }
    }

    pub fn desktop_settings(&self) {
        if self.settings.is_none() {
            return;
        }
        self.social_status();
        self.eco_status();
        if !self.desktop.lyrics_status.is_empty() {
            self.settings_event("lyrics", json!(self.desktop.lyrics_status));
        }
        if !self.desktop.scrobble_status.is_empty() {
            self.settings_event("scrobble", json!(self.desktop.scrobble_status));
        }
        let accounts =
            if self.desktop.private { Value::Null } else { scrobble::connected(&self.data) };
        if !self.desktop.reclaim_status.is_empty() {
            self.settings_event("reclaim", json!(self.desktop.reclaim_status));
        }
        self.settings_event(
            "desktop",
            json!({
                "config": self.desktop.config,
                "status": self.desktop.status,
                "version": env!("CARGO_PKG_VERSION"),
                "accounts": profile::names(&self.base),
                "private": self.desktop.private,
                "portable": profile::is_portable(),
                "devices": self.desktop.output,
                "timer": self.desktop.alarm.is_some() || self.desktop.fading_until.is_some(),
                "updated": self.desktop.updated,
                "scrobblers": accounts,
                "linking": self.desktop.linking,
                "output": self.desktop.output_device,
            }),
        );
    }

    pub fn settings_event(&self, name: &str, v: Value) {
        if let Some((view, _)) = &self.settings {
            let _ = view.evaluate_script(&format!(
                "dispatchEvent(new CustomEvent('m24-{name}',{{detail:{v}}}))"
            ));
        }
    }

    pub fn player_event(&self, name: &str, v: Value) {
        if self.webview.url().is_ok_and(|s| host(&s).as_deref() == Some("music.youtube.com")) {
            let _ = self.webview.evaluate_script(&format!(
                "dispatchEvent(new CustomEvent('m24-{name}',{{detail:{v}}}))"
            ));
        }
    }

    pub fn push_audio(&self) {
        let mut options = json!({});
        for k in [
            "equalizer",
            "bands",
            "normalize",
            "normalizeMode",
            "boost",
            "boostGain",
            "crossfade",
            "crossfadeSec",
            "visualizer",
            "visualizerStyle",
            "visualizerBars",
            "visualizerHeight",
            "sink",
            "compact",
            "dynamic",
            "lyrics",
            "autoLyrics",
            "lyricsPanel",
            "scrobble",
            "stats",
            "skips",
            "resume",
            "fade",
            "notify",
            "discord",
            "discordArtwork",
            "discordProgress",
            "discordButton",
            "titlebar",
            "showTitle",
            "lyricOffset",
            "taskbarProgress",
            "widget",
            "miniLayout",
            "miniArt",
            "miniShowControls",
            "miniShowTime",
            "miniShowSeek",
            "miniFontScale",
        ] {
            options[k] = self.desktop.config[k].clone();
        }
        self.player_event("options", options);
    }

    fn update_app(&mut self) {
        if self.desktop.updating || self.desktop.private {
            return;
        }
        self.desktop.updating = true;
        self.desktop.status = "Checking GitHub…".into();
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = tool(r"WindowsPowerShell\v1.0\powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", include_str!("update.ps1")])
                .env("YTM_VERSION", env!("CARGO_PKG_VERSION"))
                .env("YTM_EXE", std::env::current_exe().unwrap_or_default())
                .output();
            let status = match result {
                Ok(out) if out.status.success() => {
                    String::from_utf8_lossy(&out.stdout).trim().to_string()
                }
                _ => "Could not run updater.".into(),
            };
            let _ = proxy.send_event(UserEvent::Updated(status));
        });
    }

    fn clear_data(&self, key: &str) {
        let kind = match key {
            "cookies" => COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
            "history" => COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
            "cache" => COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            _ => return,
        };
        let proxy = self.proxy.clone();
        let cb = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
            let _ = proxy.send_event(UserEvent::Status(
                if result.is_ok() {
                    "Cleared selected browser data."
                } else {
                    "Could not clear data."
                }
                .into(),
            ));
            Ok(())
        }));
        let result = unsafe {
            self.webview.controller().CoreWebView2().and_then(|v| {
                v.cast::<ICoreWebView2_13>()?
                    .Profile()?
                    .cast::<ICoreWebView2Profile2>()?
                    .ClearBrowsingData(kind, &cb)
            })
        };
        if result.is_err() {
            self.settings_event("message", json!("WebView2 could not clear data."))
        }
    }

    pub fn sleep_deadline(&mut self) {
        let delay = self.desktop.number("sleep", 0);
        if self.in_tray && !self.desktop.playing && delay > 0 {
            if !self.desktop.sleeping && self.desktop.suspend_at.is_none() {
                self.desktop.suspend_at =
                    Some(Instant::now() + Duration::from_secs(delay.min(180) * 60));
            }
        } else {
            self.desktop.suspend_at = None;
            self.wake();
        }
    }

    pub fn wake(&mut self) {
        if self.desktop.sleeping {
            unsafe {
                let _ = self
                    .webview
                    .controller()
                    .CoreWebView2()
                    .and_then(|v| v.cast::<ICoreWebView2_3>()?.Resume());
            }
            self.desktop.sleeping = false;
            let _ = self.webview.set_visible(!self.away || !self.state.auto_performance);
        }
    }

    pub fn timers(&mut self) -> Option<Instant> {
        let now = Instant::now();
        if self.desktop.alarm.is_some_and(|t| t <= now) {
            self.desktop.alarm = None;
            let seconds = self.desktop.number("fade", 10).min(60);
            self.player_event("fade", json!(seconds));
            self.desktop.fading_until = Some(now + Duration::from_secs(seconds));
            self.desktop_settings();
        }
        if self.desktop.fading_until.is_some_and(|t| t <= now) {
            self.desktop.fading_until = None;
            self.desktop_settings();
        }
        if self.desktop.discord_clear_at.is_some_and(|t| t <= now) {
            self.desktop.discord_clear_at = None;
            self.desktop.discord_paused = false;
            self.desktop.rpc = None;
            self.social_status();
        }
        if self.desktop.resume_at.is_some_and(|t| t <= now) {
            self.desktop.resume_at = None;
            if !self.desktop.playing && self.desktop.on("smartResume") {
                self.wake();
                self.tell_page("play");
            }
        }
        if self.desktop.gaming_check_at.is_some_and(|t| t <= now) {
            if self.desktop.on("gamingMode") {
                self.desktop.gaming_active = system::is_gaming();
                self.update_eco();
                self.desktop.gaming_check_at = Some(now + Duration::from_secs(5));
            } else {
                self.desktop.gaming_check_at = None;
                self.desktop.gaming_active = false;
                self.update_eco();
            }
        }
        if self.desktop.memory_check_at.is_some_and(|t| t <= now) {
            let budget = self.desktop.number("memoryBudget", 0);
            if budget >= 150 {
                let (ram_bytes, _) = self.measure_process_usage();
                let ram_mib = ram_bytes / 1_048_576;
                let cooled = self
                    .desktop
                    .last_reclaim
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(90));
                if ram_mib > budget && cooled {
                    self.free_memory();
                    system::trim_host_memory();
                    self.desktop.last_reclaim = Some(now);
                    self.desktop.reclaim_status =
                        format!("Reclaimed memory at {ram_mib} MiB (budget {budget} MiB).");
                    self.settings_event("reclaim", json!(self.desktop.reclaim_status));
                }
                self.desktop.memory_check_at = Some(now + Duration::from_secs(60));
            } else {
                self.desktop.memory_check_at = None;
            }
        }
        if self.desktop.suspend_at.is_some_and(|t| t <= now) {
            self.desktop.suspend_at = None;
            if let Ok(core) = unsafe { self.webview.controller().CoreWebView2() } {
                let mut active = BOOL::default();
                let silent = unsafe {
                    core.cast::<ICoreWebView2_8>()
                        .and_then(|v| v.IsDocumentPlayingAudio(&mut active))
                        .is_ok()
                        && !active.as_bool()
                };
                if silent && !self.desktop.playing && self.in_tray {
                    let _ = self.webview.set_visible(false);
                    self.free_memory();
                    let proxy = self.proxy.clone();
                    let cb = TrySuspendCompletedHandler::create(Box::new(move |result, ok| {
                        let _ = proxy.send_event(UserEvent::Suspended(result.is_ok() && ok));
                        Ok(())
                    }));
                    self.desktop.sleeping = unsafe {
                        core.cast::<ICoreWebView2_3>().and_then(|v| v.TrySuspend(&cb)).is_ok()
                    };
                }
            }
            self.sleep_deadline();
        }
        [
            self.desktop.alarm,
            self.desktop.fading_until,
            self.desktop.suspend_at,
            self.desktop.discord_clear_at,
            self.desktop.resume_at,
            self.desktop.gaming_check_at,
            self.desktop.memory_check_at,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn measure_process_usage(&self) -> (u64, u64) {
        let mut ids = vec![std::process::id()];
        let mut time = 0u64;
        let mut ram = 0u64;
        unsafe {
            if let Ok(infos) = self
                .webview
                .environment()
                .cast::<ICoreWebView2Environment8>()
                .and_then(|v| v.GetProcessInfos())
            {
                let mut n = 0;
                let _ = infos.Count(&mut n);
                for i in 0..n {
                    let mut id = 0;
                    if infos.GetValueAtIndex(i).and_then(|v| v.ProcessId(&mut id)).is_ok() {
                        ids.push(id as u32)
                    }
                }
            }
            for id in ids {
                let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, id)
                else {
                    continue;
                };
                let mut counts = PROCESS_MEMORY_COUNTERS_EX::default();
                let _ = GetProcessMemoryInfo(
                    h,
                    (&mut counts as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                    size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                );
                ram += counts.PrivateUsage as u64;
                let mut kernel = FILETIME::default();
                let mut user = FILETIME::default();
                let _ = GetProcessTimes(
                    h,
                    &mut FILETIME::default(),
                    &mut FILETIME::default(),
                    &mut kernel,
                    &mut user,
                );
                for t in [kernel, user] {
                    time += ((t.dwHighDateTime as u64) << 32) + t.dwLowDateTime as u64
                }
                let _ = CloseHandle(h);
            }
        }
        (ram, time)
    }

    fn measure(&mut self) {
        let (ram, time) = self.measure_process_usage();
        let cpu = self
            .desktop
            .sample
            .replace((Instant::now(), time))
            .map(|(then, prev)| {
                format!(
                    "{:.1}%",
                    time.saturating_sub(prev) as f64
                        / 100000.
                        / then.elapsed().as_secs_f64().max(0.01)
                )
            })
            .unwrap_or_else(|| "…".into());
        self.settings_event(
            "metrics",
            json!(format!("{} MiB private · {} of one core", ram / 1048576, cpu)),
        );
    }

    fn scan(&mut self) {
        if self.desktop.scanning {
            return;
        }
        self.desktop.scanning = true;
        let proxy = self.proxy.clone();
        let root = self.data.join("browser");
        thread::spawn(move || {
            let dir = root.join("EBWebView/Default");
            let text = format!(
                "Profile {:.1} MiB · HTTP cache {:.1} MiB · cookies {:.1} KiB",
                size(&root) as f64 / 1048576.,
                size(&dir.join("Cache")) as f64 / 1048576.,
                size(&dir.join("Network/Cookies")) as f64 / 1024.
            );
            let _ = proxy.send_event(UserEvent::Scan(text));
        });
    }

    fn request_lyrics(&mut self, item: &Value) {
        if self.desktop.private
            || !self.desktop.on("lyrics")
            || self.desktop.config["autoLyrics"] != "lrclib"
        {
            return;
        }
        let title = item["title"].as_str().unwrap_or_default().trim().to_owned();
        let artist = item["artist"].as_str().unwrap_or_default().trim().to_owned();
        if title.is_empty() || artist.is_empty() {
            return;
        }
        let album = item["album"].as_str().unwrap_or_default().trim().to_owned();
        let duration = item["duration"]
            .as_f64()
            .filter(|d| d.is_finite() && *d > 0.0)
            .map(|d| d.round() as u64);
        let key = format!("{title}\n{artist}");
        if key == self.desktop.lyrics_key {
            return;
        }
        self.desktop.lyrics_key = key.clone();
        self.desktop.lyrics_gen += 1;
        let generation = self.desktop.lyrics_gen;

        if let Some(cached) = self.desktop.lyrics_cache.get(&key).cloned() {
            self.show_lyrics(&cached);
            return;
        }

        self.desktop.lyrics_status = "Looking up lyrics on LRCLIB…".into();
        self.settings_event("lyrics", json!(self.desktop.lyrics_status));
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = lyrics::lookup(&title, &artist, &album, duration);
            let _ = proxy.send_event(UserEvent::Lyrics(generation, key, result));
        });
    }

    fn show_lyrics(&mut self, found: &lyrics::LyricsResult) {
        let (status, text, plain) = match found {
            lyrics::LyricsResult::Synced(text) => {
                ("Synced lyrics loaded from LRCLIB.", text, false)
            }
            lyrics::LyricsResult::Plain(text) => (
                "LRCLIB has these lyrics without timing. Use the lyrics panel to read them.",
                text,
                true,
            ),
            lyrics::LyricsResult::NotFound => ("No lyrics found on LRCLIB.", &String::new(), false),
        };
        if !text.is_empty() {
            self.player_event("lrc", json!({"text": text, "auto": true, "plain": plain}));
        }
        self.desktop.lyrics_status = status.into();
        self.settings_event("lyrics", json!(status));
    }

    pub fn lyrics_loaded(
        &mut self,
        generation: u64,
        key: String,
        result: Result<lyrics::LyricsResult, String>,
    ) {
        let current = generation == self.desktop.lyrics_gen && self.desktop.on("lyrics");
        match result {
            Ok(found) => {
                if current {
                    self.show_lyrics(&found);
                }
                if self.desktop.lyrics_cache.len() >= 64 {
                    self.desktop.lyrics_cache.clear();
                }
                self.desktop.lyrics_cache.insert(key, found);
            }
            Err(error) if current => {
                self.desktop.lyrics_status = error;
                self.settings_event("lyrics", json!(self.desktop.lyrics_status));
            }
            Err(_) => {}
        }
    }

    // Listening history and scrobbling

    /// Follows the current song, so that history and scrobbling know when it counts as played.
    fn follow_listen(&mut self, item: &Value) {
        let wanted = self.desktop.on("stats") || self.desktop.on("scrobble");
        if self.desktop.private || !wanted {
            self.desktop.listen = None;
            return;
        }
        let text = |name: &str| item[name].as_str().unwrap_or_default().to_owned();
        let song = Song {
            title: text("title"),
            artist: text("artist"),
            album: text("album"),
            video: text("videoId"),
            seconds: item["duration"].as_f64().unwrap_or_default(),
        };
        if let Some(listen) = &mut self.desktop.listen
            && listen.song.title == song.title
            && listen.song.artist == song.artist
        {
            // The album often arrives a moment after the title.
            listen.song.album = song.album;
            listen.song.video = song.video;
            return;
        }
        self.end_listen();
        if song.artist.is_empty() {
            return;
        }
        self.scrobble(Job::Started(song.clone()));
        self.desktop.listen = Some(Listen::new(song, unix_time()));
    }

    fn advance_listen(&mut self, position: f64, duration: f64) {
        if self.desktop.listen.as_ref().is_some_and(|listen| listen.repeats_at(position)) {
            let song = self.desktop.listen.as_ref().map(|listen| listen.song.clone());
            self.end_listen();
            self.desktop.listen = song.map(|song| Listen::new(song, unix_time()));
        }
        if let Some(listen) = &mut self.desktop.listen
            && listen.advance(position, duration, Instant::now())
        {
            let job = Job::Played(listen.song.clone(), listen.started);
            self.scrobble(job);
        }
    }

    pub fn end_listen(&mut self) {
        if let Some(listen) = self.desktop.listen.take()
            && self.desktop.on("stats")
            && !self.desktop.private
        {
            let _ = listen.record(&self.data);
        }
    }

    fn scrobble(&mut self, job: Job) {
        if !self.desktop.on("scrobble") || self.desktop.private {
            self.desktop.scrobbler = None;
            return;
        }
        let (data, proxy) = (&self.data, &self.proxy);
        let sender = self.desktop.scrobbler.get_or_insert_with(|| {
            let (sender, jobs) = std::sync::mpsc::channel();
            let (data, proxy) = (data.clone(), proxy.clone());
            thread::spawn(move || scrobble::run(data, jobs, proxy));
            sender
        });
        let _ = sender.send(job);
    }

    /// Connecting waits for the network, and for Last.fm also for the user.
    fn connect_account(
        &mut self,
        connect: impl FnOnce(&Path) -> Result<String, String> + Send + 'static,
    ) {
        if self.desktop.linking || self.desktop.private {
            return;
        }
        self.desktop.linking = true;
        self.desktop.scrobble_status = "Connecting… Approve the request if a page opens.".into();
        let (data, proxy) = (self.data.clone(), self.proxy.clone());
        thread::spawn(move || {
            let (Ok(text) | Err(text)) = connect(&data);
            let _ = proxy.send_event(UserEvent::Linked(text));
        });
    }

    pub fn scrobble_status(&mut self, text: String) {
        self.desktop.scrobble_status = text;
        self.settings_event("scrobble", json!(self.desktop.scrobble_status));
    }

    // Parts that are not music

    fn request_skips(&mut self, item: &Value) {
        let Some(video) = item["videoId"].as_str() else { return };
        if self.desktop.private || !self.desktop.on("skips") || video == self.desktop.skips_video {
            return;
        }
        self.desktop.skips_video = video.to_owned();
        let (video, extras) = (video.to_owned(), self.desktop.on("skipExtras"));
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            if let Ok(found) = skips::lookup(&video, extras) {
                let _ = proxy.send_event(UserEvent::Skips(video, found));
            }
        });
    }

    pub fn skips_loaded(&self, video: &str, found: &[skips::Segment]) {
        if self.desktop.on("skips") && video == self.desktop.skips_video {
            self.player_event("skips", json!({"video": video, "segments": found}));
        }
    }

    // Equalizer per output

    fn apply_output_sound(&mut self) {
        self.desktop.output_device = system::default_output();
        let Some((id, _)) = &self.desktop.output_device else { return };
        let saved = &self.desktop.config["eqDevices"][id.as_str()]["bands"];
        if !self.desktop.on("eqSwitch")
            || !saved.is_array()
            || *saved == self.desktop.config["bands"]
        {
            return;
        }
        self.desktop.config["bands"] = saved.clone();
        self.store_config();
        self.push_audio();
    }

    // Recovery

    /// Brings the page back after its process ended. Returns true when the app should end.
    pub fn recover(&mut self, browser_lost: bool) -> bool {
        self.reported(json!({"event": "playing", "value": false}));
        let url = Some(self.desktop.spot.clone()).filter(|url| !url.is_empty());
        let url = url.unwrap_or_else(|| HOME.into());
        if browser_lost {
            // A browser that fails at once would otherwise restart forever.
            if self.launched_at.elapsed() < Duration::from_secs(60) {
                show_error("Microsoft Edge WebView2 stopped working. Start the app again.");
            } else if let Err(error) =
                restart(if self.desktop.private { "--private" } else { &url })
            {
                show_error(&format!("The app could not restart.\n\n{error}"));
            }
            return true;
        }
        let now = Instant::now();
        self.desktop.crashes.retain(|at| now - *at < Duration::from_secs(300));
        self.desktop.crashes.push(now);
        if self.desktop.crashes.len() > 3 {
            show_error(
                "YouTube Music keeps closing. Restart the app, or clear its cache in Settings.",
            );
            return false;
        }
        self.desktop.sleeping = false;
        let _ = self.webview.load_url(&url);
        self.desktop.status = "YouTube Music stopped working and was reloaded.".into();
        self.desktop_settings();
        false
    }

    pub fn social_status(&self) {
        if self.settings.is_none() {
            return;
        }
        let d = &self.desktop;
        let message = if d.private || !d.on("discord") {
            "Discord sharing is off."
        } else if discord_client(&d.config).is_none() {
            "Enter a valid Discord application ID, or leave the field empty."
        } else if !d.playing && !d.discord_paused {
            "Waiting for playback."
        } else if d.track.is_null() {
            "Playing. Waiting for the song title."
        } else if discord::is_filtered(&d.track, &d.config) {
            "Hidden by privacy filter."
        } else if d.discord_paused {
            "Paused · keeping Discord activity until delay expires."
        } else {
            &d.connection
        };
        self.settings_event("social", json!(message));
    }

    fn publish_track(&mut self) {
        self.publish_track_state(false);
    }

    fn publish_track_state(&mut self, paused: bool) {
        if !self.desktop.on("discord")
            || self.desktop.private
            || (!self.desktop.playing && !paused)
            || self.desktop.track.is_null()
            || discord::is_filtered(&self.desktop.track, &self.desktop.config)
        {
            self.desktop.rpc = None;
            self.desktop.discord_paused = false;
            self.desktop.discord_clear_at = None;
            self.social_status();
            return;
        }
        let Some(id) = discord_client(&self.desktop.config).map(str::to_owned) else { return };
        if self.desktop.rpc.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            self.desktop.rpc = Some(tx);
            let proxy = self.proxy.clone();
            self.desktop.generation += 1;
            let generation = self.desktop.generation;
            thread::spawn(move || discord::run(id, rx, proxy, generation));
        }
        if let Some(tx) = &self.desktop.rpc {
            self.desktop.connection = "Sending song to Discord…".into();
            let _ =
                tx.send(discord::presence_for(&self.desktop.track, &self.desktop.config, paused));
            self.social_status();
        }
    }

    pub fn reported(&mut self, v: Value) {
        match v["event"].as_str().unwrap_or("") {
            "caption" => {
                if let Some(title) = v["value"].as_str() {
                    let _ =
                        self.proxy.send_event(UserEvent::Title(title.chars().take(240).collect()));
                }
            }
            "accent" => {
                if let Some(hex) = v["value"].as_str()
                    && widget::parse_hex_bgr(hex).is_some()
                {
                    self.desktop.accent_hex = hex.to_owned();
                    if let Some(w) = &self.desktop.widget {
                        w.set_accent(hex);
                    }
                }
            }
            "progress" => {
                let item = &v["value"];
                let pos =
                    item["pos"].as_f64().filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0);
                let dur =
                    item["dur"].as_f64().filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0);
                self.desktop.progress_pos = pos;
                self.desktop.progress_dur = dur;
                self.update_taskbar();
                self.advance_listen(pos, dur);
                if let Some(w) = &self.desktop.widget {
                    w.update_track(
                        self.desktop.track["title"].as_str().unwrap_or_default(),
                        self.desktop.track["artist"].as_str().unwrap_or_default(),
                        self.desktop.playing,
                        pos,
                        dur,
                    );
                }
            }
            "liked" => {
                self.desktop.liked = v["value"] == true;
                self.show_taskbar_buttons(false);
                if let Some(w) = &self.desktop.widget {
                    w.set_liked(self.desktop.liked);
                }
            }
            "playing" => {
                let active = v["value"] == true;
                if active != self.desktop.playing {
                    self.desktop.playing = active;
                    if active {
                        self.desktop.discord_paused = false;
                        self.desktop.discord_clear_at = None;
                        self.desktop.paused_by_disconnect = None;
                        self.desktop.resume_after_sleep = false;
                        self.desktop.resume_at = None;
                        self.sleep_deadline();
                        self.publish_track();
                    } else {
                        self.sleep_deadline();
                        let delay = self.desktop.number("discordPauseDelay", 0).min(600);
                        if delay > 0
                            && self.desktop.on("discord")
                            && !self.desktop.private
                            && !self.desktop.track.is_null()
                            && !discord::is_filtered(&self.desktop.track, &self.desktop.config)
                        {
                            self.desktop.discord_paused = true;
                            self.desktop.discord_clear_at =
                                Some(Instant::now() + Duration::from_secs(delay));
                            self.publish_track_state(true);
                        } else {
                            self.desktop.discord_paused = false;
                            self.desktop.discord_clear_at = None;
                            self.desktop.rpc = None;
                            self.social_status();
                        }
                    }
                    self.update_taskbar();
                    if let Some(w) = &self.desktop.widget {
                        w.update_track(
                            self.desktop.track["title"].as_str().unwrap_or_default(),
                            self.desktop.track["artist"].as_str().unwrap_or_default(),
                            self.desktop.playing,
                            self.desktop.progress_pos,
                            self.desktop.progress_dur,
                        );
                    }
                }
            }
            "track" => {
                let item = &v["value"];
                if !item["title"].as_str().is_some_and(|s| !s.is_empty() && s.len() <= 512)
                    || !item["artist"].as_str().is_some_and(|s| s.len() <= 512)
                {
                    return;
                }
                self.follow_listen(item);
                self.request_skips(item);
                if self.desktop.track != *item {
                    self.desktop.track = item.clone();
                    if let Some(w) = &self.desktop.widget {
                        w.update_track(
                            item["title"].as_str().unwrap_or_default(),
                            item["artist"].as_str().unwrap_or_default(),
                            self.desktop.playing,
                            self.desktop.progress_pos,
                            self.desktop.progress_dur,
                        );
                    }
                    if self.desktop.playing && !self.desktop.private {
                        if self.desktop.on("notify") {
                            let text = json!({"title":item["title"],"artist":item["artist"]});
                            if self.desktop.last_notification != text {
                                balloon(&self.window, &text);
                                self.desktop.last_notification = text;
                            }
                        }
                        if self.desktop.on("discord") {
                            self.publish_track();
                        }
                        self.request_lyrics(item);
                    }
                }
            }
            "devices"
                if v["value"].as_array().is_some_and(|items| {
                    items.iter().all(|i| i[0].is_string() && i[1].is_string())
                }) =>
            {
                self.desktop.output = v["value"].clone();
                self.settings_event("devices", self.desktop.output.clone());
            }
            "info" => self.settings_event("message", v["value"].clone()),
            "resume" => {
                if let Some(url) = v["value"].as_str().filter(|u| {
                    u.starts_with("https://music.youtube.com/watch?v=") && u.len() < 512
                }) {
                    self.desktop.spot = url.to_owned();
                    if self.desktop.on("resume") && !self.desktop.private {
                        let _ = store::write(&self.data.join("resume.txt"), url.as_bytes());
                    }
                }
            }
            _ => {}
        }
    }

    pub fn manage(&mut self, v: Value) -> Result<bool, Error> {
        let action = v["action"].as_str().unwrap_or("");
        let value = &v["value"];
        match action {
            "save" if value.is_object() && value.to_string().len() < 48000 => {
                let prev = &self.desktop.config;
                if prev["startup"].as_bool().unwrap_or(false) != (value["startup"] == true)
                    && !self.desktop.private
                {
                    startup(value["startup"] == true)?
                }
                if prev["keys"] != value["keys"]
                    || prev["hotkeys"] != value["hotkeys"]
                    || prev["mods"] != value["mods"]
                {
                    self.desktop.status = hotkeys(value);
                }
                if prev["client"] != value["client"] {
                    self.desktop.rpc = None;
                }
                if value["discord"] == true && discord_client(value).is_none() {
                    self.desktop.status =
                        "A Discord application ID has 16–21 digits. Leave it empty to use the built-in one."
                            .into();
                } else if prev["discord"] == true && discord_client(prev).is_none() {
                    self.desktop.status.clear();
                }
                if prev["cache"] != value["cache"] {
                    self.desktop.status = "Restart to apply the cache limit.".into();
                }
                if prev["resume"] == true && value["resume"] == false {
                    let _ = fs::remove_file(self.data.join("resume.txt"));
                }
                let sleep_changed = prev["sleep"] != value["sleep"];
                let style_changed = ["opacity", "resize", "pin", "titlebar", "showTitle"]
                    .iter()
                    .any(|key| prev[*key] != value[*key]);
                let sharing_changed = [
                    "client",
                    "discord",
                    "discordMode",
                    "discordArtwork",
                    "discordProgress",
                    "discordButton",
                    "discordButtonLabel",
                    "discordDetails",
                    "discordState",
                    "discordLargeText",
                    "discordPauseDelay",
                    "discordFilterOn",
                    "discordFilter",
                ]
                .iter()
                .any(|key| prev[*key] != value[*key]);
                let lyrics_changed =
                    prev["lyrics"] != value["lyrics"] || prev["autoLyrics"] != value["autoLyrics"];
                let listening_changed = ["stats", "scrobble", "skips", "skipExtras"]
                    .iter()
                    .any(|key| prev[*key] != value[*key]);
                if prev["stats"] == true && value["stats"] != true {
                    self.end_listen();
                }
                store::write(&self.data.join("desktop.json"), value.to_string().as_bytes())?;
                self.desktop.config = value.clone();
                if listening_changed {
                    self.desktop.skips_video.clear();
                    if !self.desktop.on("scrobble") {
                        self.desktop.scrobbler = None;
                    }
                }
                if sleep_changed {
                    self.desktop.suspend_at = None;
                    self.sleep_deadline();
                }
                if !self.desktop.on("notify") {
                    self.desktop.last_notification = Value::Null;
                }
                if style_changed {
                    self.window_style();
                }
                self.sync_watchers();
                self.push_audio();
                if sharing_changed {
                    self.publish_track_state(self.desktop.discord_paused);
                }
                if lyrics_changed && self.desktop.playing && !self.desktop.track.is_null() {
                    self.desktop.lyrics_key.clear();
                    let track = self.desktop.track.clone();
                    self.request_lyrics(&track);
                }
            }
            "resetWidget" => {
                if let Some(obj) = self.desktop.config.as_object_mut() {
                    obj.remove("widgetX");
                    obj.remove("widgetY");
                }
                self.store_config();
                if let Some(w) = &self.desktop.widget {
                    w.reset_position();
                }
                self.desktop.status = "Widget position reset.".into();
            }
            "timer" => {
                if self.desktop.fading_until.take().is_some() {
                    self.player_event("fade", json!(-1));
                }
                self.desktop.alarm = value
                    .as_u64()
                    .filter(|&m| m > 0)
                    .map(|m| Instant::now() + Duration::from_secs(m.min(720) * 60));
                self.desktop.status = if self.desktop.alarm.is_some() {
                    "Sleep timer started."
                } else {
                    "Sleep timer cancelled."
                }
                .into();
            }
            "reconnect" if self.desktop.on("discord") && !self.desktop.private => {
                self.desktop.rpc = None;
                self.push_audio();
                self.publish_track_state(self.desktop.discord_paused);
            }
            "check" => self.update_app(),
            "lastfm" => {
                let text = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
                let (key, secret) = (text("key"), text("secret"));
                self.connect_account(move |data| {
                    scrobble::connect_lastfm(data, &key, &secret, open_in_browser)
                });
            }
            "listenbrainz" => {
                let token = value.as_str().unwrap_or_default().to_owned();
                self.connect_account(move |data| scrobble::connect_listenbrainz(data, &token));
            }
            "disconnect" if !self.desktop.private => {
                scrobble::disconnect(&self.data, value.as_str().unwrap_or_default())?;
                self.desktop.scrobble_status = "Disconnected.".into();
            }
            "stats" => {
                let days = value.as_u64().unwrap_or(30);
                let summary = listens::summary(&self.data, unix_time(), days);
                self.settings_event("stats", summary);
                return Ok(false);
            }
            "clearStats" => {
                listens::clear(&self.data)?;
                self.settings_event("stats", listens::summary(&self.data, 0, 0));
            }
            "scan" => self.scan(),
            "clear" => self.clear_data(value.as_str().unwrap_or("")),
            "metrics" => {
                self.measure();
                return Ok(false);
            }
            "lrc" if value.as_str().is_some_and(|s| s.len() <= 100000) => {
                self.player_event("lrc", json!({"text": value, "auto": false}))
            }
            "devices" => self.player_event("devices", json!(true)),
            "private" | "portable" | "profile" => {
                self.save()?;
                if !self.desktop.private {
                    if action == "profile" {
                        profile::named(&self.base, value.as_str().unwrap_or(""))?;
                    }
                    if action == "portable" {
                        profile::portable(!profile::is_portable())?;
                    }
                }
                if action == "private" && !self.desktop.private {
                    Process::new(std::env::current_exe()?)
                        .args([RESTARTED, "--private"])
                        .spawn()?;
                } else {
                    restart(HOME)?;
                }
                return Ok(true);
            }
            _ => {}
        }
        self.desktop_settings();
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_uses_the_built_in_application_unless_one_is_set() {
        assert_eq!(discord_client(&json!({})), Some(DISCORD_APP));
        assert_eq!(discord_client(&json!({"client": " "})), Some(DISCORD_APP));
        let own = json!({"client": "12345678901234567"});
        assert_eq!(discord_client(&own), Some("12345678901234567"));
        assert_eq!(discord_client(&json!({"client": "not a number"})), None);
    }

    #[test]
    fn shortcuts_accept_function_and_arrow_keys() {
        assert_eq!(key_name(80).as_deref(), Some("P"));
        assert_eq!(key_name(120).as_deref(), Some("F9"));
        assert_eq!(key_name(39).as_deref(), Some("Right"));
        // Escape, Windows and mouse buttons must stay with Windows.
        assert!([1, 27, 91, 124, 300].iter().all(|&code| key_name(code).is_none()));
    }
}
