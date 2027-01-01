#![windows_subsystem = "windows"]

mod desktop;
mod discord;
mod http;
mod listens;
mod lyrics;
mod profile;
mod scrobble;
mod secure;
mod skips;
mod store;
mod system;
mod tray;
mod widget;

use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use store::State;
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::{
        EventLoopBuilderExtWindows, IconExtWindows, WindowBuilderExtWindows, WindowExtWindows,
    },
    window::{Icon, Theme, Window, WindowBuilder},
};
use webview2_com::{
    BrowserExtensionEnableCompletedHandler, CallDevToolsProtocolMethodCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, ICoreWebView2_13,
        ICoreWebView2Profile7,
    },
    ProcessFailedEventHandler, ProfileAddBrowserExtensionCompletedHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE},
        System::Threading::{
            CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
            WaitForSingleObject,
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL,
            },
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};
use wry::{
    MemoryUsageLevel, NewWindowResponse, ScrollBarStyle, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

type Error = Box<dyn std::error::Error>;
type Proxy = EventLoopProxy<UserEvent>;

const HOME: &str = "https://music.youtube.com/";
const TITLE: &str = "YT Music // system24";
// Debug builds use their own names, so they can run next to an installed copy.
const INSTANCE: PCWSTR = if cfg!(debug_assertions) {
    w!("Local\\YTMusicSystem24Debug")
} else {
    w!("Local\\YTMusicSystem24")
};
const SHOW_EVENT: PCWSTR = if cfg!(debug_assertions) {
    w!("Local\\YTMusicSystem24DebugShow")
} else {
    w!("Local\\YTMusicSystem24Show")
};
const RESTARTED: &str = "--restarted";
const BACKGROUND: (u8, u8, u8, u8) = (12, 12, 12, 255);
const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(480.0, 400.0);
const MINI_SIZE: LogicalSize<f64> = LogicalSize::new(400.0, 110.0);
/// Space between the mini player and the screen corner, above the taskbar.
const MINI_MARGIN: (f64, f64) = (16.0, 64.0);
const DISABLED_FEATURES: &str = "--disable-features=msWebOOUI,msPdfOOUI";
/// Makes the page's JavaScript engine favor memory over speed.
const PERFORMANCE_ARGS: &str = "--js-flags=--optimize-for-size";
/// Turning the GPU off saves about 100 MB, but moves drawing and video to the CPU. The
/// rest saves about 50 MB more: no separate processes for network and sound, and fewer
/// drawing threads.
const MAX_MEMORY_SAVING_ARGS: &str =
    "--disable-gpu --enable-features=NetworkServiceInProcess2 --num-raster-threads=1";
/// Joined to `DISABLED_FEATURES`, because the engine only reads one such list.
const MAX_MEMORY_SAVING_DISABLED: &str =
    "AudioServiceOutOfProcess,PartitionAllocLargeThreadCacheSize";
/// How often maximum memory saving makes the engine give unused memory back.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(120);

pub enum UserEvent {
    ThemeReady(Result<String, String>),
    AdBlockerReady(Result<String, String>),
    Command(Command),
    Navigate(String),
    Title(String),
    Report(serde_json::Value),
    Manage(serde_json::Value),
    Updated(String),
    Discord(u64, String),
    Lyrics(u64, String, Result<lyrics::LyricsResult, String>),
    Audio(system::AudioChange),
    Power(u32),
    /// Windows created the taskbar button.
    TaskbarButton,
    /// The page's process ended. True when the whole browser engine did.
    Crashed(bool),
    /// Progress of scrobbling, and the result of connecting an account.
    Scrobble(String),
    Linked(String),
    Skips(String, Vec<skips::Segment>),
    WidgetMoved(i32, i32),
    Status(String),
    Scan(String),
    Suspended(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    PageLoaded,
    SettingsLoaded,
    Show,
    Settings,
    Mini,
    Widget,
    Close,
    Quit,
    Restart,
    ChooseProfile,
    DefaultProfile,
    Performance(bool),
    AutoPerformance(bool),
    MaxMemorySaving(bool),
    AudioOnly(bool),
    CloseToTray(bool),
    AdBlocker(bool),
    /// Passed on to page.js.
    Page(&'static str),
}

impl Command {
    /// What YouTube Music's page may ask for.
    fn from_page(message: &str) -> Option<Self> {
        Some(match message {
            "hello" => Self::PageLoaded,
            "settings" => Self::Settings,
            "mini" => Self::Mini,
            "close" => Self::Close,
            "performance:on" => Self::Performance(true),
            "performance:off" => Self::Performance(false),
            _ => return None,
        })
    }

    fn from_settings(message: &str) -> Option<Self> {
        Some(match message {
            "hello" => Self::SettingsLoaded,
            "restart" => Self::Restart,
            "profile:choose" => Self::ChooseProfile,
            "profile:default" => Self::DefaultProfile,
            "mini" => Self::Mini,
            "media" => Self::Page("media"),
            "set:auto:on" => Self::AutoPerformance(true),
            "set:auto:off" => Self::AutoPerformance(false),
            "set:max:on" => Self::MaxMemorySaving(true),
            "set:max:off" => Self::MaxMemorySaving(false),
            "set:audio:on" => Self::AudioOnly(true),
            "set:audio:off" => Self::AudioOnly(false),
            "set:tray:on" => Self::CloseToTray(true),
            "set:tray:off" => Self::CloseToTray(false),
            "set:adblock:on" => Self::AdBlocker(true),
            "set:adblock:off" => Self::AdBlocker(false),
            _ => return None,
        })
    }
}

fn main() {
    if let Err(error) = run() {
        show_error(&format!(
            "The app could not start.\n\n{error}\n\nIt needs the Microsoft Edge WebView2 Runtime, which is normally part of Windows 11."
        ));
    }
}

fn run() -> Result<(), Error> {
    let mut args = std::env::args().skip(1);
    let flag = args.next();
    let open_settings = flag.as_deref() == Some("--settings");
    let hidden = flag.as_deref() == Some("--tray");
    let restarted = flag.as_deref() == Some(RESTARTED);
    let next = args.next();
    let private = flag.as_deref() == Some("--private") || next.as_deref() == Some("--private");
    // After a restart, go back to the same song.
    let start = next.filter(|url| restarted && host(url).as_deref() == Some("music.youtube.com"));
    let Some(_instance) = single_instance(restarted)? else {
        return Ok(());
    };

    let temp = private
        .then(|| tempfile::Builder::new().prefix("YTMusic-private-").tempdir())
        .transpose()?;
    let base = if let Some(dir) = &temp {
        dir.path().to_owned()
    } else if profile::is_portable() {
        profile::portable_dir()?
    } else {
        store::data_dir()?
    };
    let Some(data) = profile::active(&base)? else {
        return Ok(());
    };
    // Unpacked extension IDs depend on their paths. Keep these stable across profile copies.
    let theme = store::unpack_theme(&base)?;
    let ad_blocker = store::unpack_ad_blocker(&base)?;
    let state = State::load(&data);

    let desktop = desktop::Desktop::load(&data, private);
    let start = start.or_else(|| {
        if desktop.config["resume"] == true { desktop::resume_url(&data) } else { None }
    });
    let hot = std::rc::Rc::new(std::cell::RefCell::new(None::<Proxy>));
    let pending = hot.clone();
    let mut builder = EventLoopBuilder::<UserEvent>::with_user_event();
    builder.with_msg_hook(move |raw| {
        let msg = unsafe { &*raw.cast::<windows::Win32::UI::WindowsAndMessaging::MSG>() };
        if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY
            && let Some(cmd) = desktop::KEYS.get(msg.wParam.0.wrapping_sub(1700))
            && let Some(proxy) = pending.borrow().as_ref()
        {
            let _ = proxy.send_event(UserEvent::Command(*cmd));
            return true;
        }
        false
    });
    let mut event_loop = builder.build();
    let proxy = event_loop.create_proxy();
    *hot.borrow_mut() = Some(proxy.clone());
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_visible(!hidden)
        .with_theme(Some(Theme::Dark))
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_background_color(BACKGROUND)
        .with_inner_size(LogicalSize::new(state.width, state.height))
        .with_min_inner_size(MIN_SIZE)
        .with_maximized(state.maximized)
        .build(&event_loop)?;

    system::watch_window(windows::Win32::Foundation::HWND(window.hwnd() as _), proxy.clone());
    let mut state = state;
    state.cache = desktop.config["cache"].as_u64().unwrap_or_default().min(2048);
    let mut context = WebContext::new(Some(data.join("browser")));
    let webview = main_webview(&window, &mut context, &proxy, &state)?;
    watch_crashes(&webview, &proxy)?;
    let themed = proxy.clone();
    add_extension(&webview, &theme, true, move |id| {
        let _ = themed.send_event(UserEvent::ThemeReady(id));
    })?;
    let blocked = proxy.clone();
    add_extension(&webview, &ad_blocker, state.ad_blocker, move |id| {
        let _ = blocked.send_event(UserEvent::AdBlockerReady(id));
    })?;
    show_when_asked(&proxy);

    let mut app = App {
        desktop,
        launched_with: engine_options(&state),
        launched_at: Instant::now(),
        tray: tray::create(&proxy).ok(),
        window,
        webview,
        settings: None,
        theme_id: None,
        extensions_loading: 2,
        start: start.unwrap_or_else(|| HOME.into()),
        state,
        data,
        base,
        change: None,
        proxy,
        in_tray: false,
        away: false,
        full: None,
        mini_position: None,
        mini_size: MINI_SIZE,
    };

    app.init_desktop(hidden);
    let mut next_cleanup =
        app.launched_with.max_memory_saving.then(|| Instant::now() + CLEANUP_INTERVAL);

    event_loop.run_return(|event, target, control| {
        if next_cleanup.is_some_and(|time| Instant::now() >= time) {
            app.free_memory();
            next_cleanup = Some(Instant::now() + CLEANUP_INTERVAL);
        }
        *control = next_cleanup
            .into_iter()
            .chain(app.timers())
            .min()
            .map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
        match event {
            Event::UserEvent(UserEvent::ThemeReady(result)) => {
                match result {
                    Ok(id) => app.theme_id = Some(id),
                    Err(error) => show_error(&format!("The theme could not be loaded.\n\n{error}")),
                }
                app.extension_loaded();
                if open_settings {
                    app.open_settings(target);
                }
            }
            Event::UserEvent(UserEvent::AdBlockerReady(result)) => {
                if let Err(error) = result {
                    show_error(&format!("The ad blocker could not be loaded.\n\n{error}"));
                }
                app.extension_loaded();
            }
            Event::UserEvent(UserEvent::Command(command)) => {
                if app.run(command, target) {
                    *control = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::Manage(value)) => match app.manage(value) {
                Ok(true) => *control = ControlFlow::Exit,
                Err(e) => {
                    app.desktop.status = e.to_string();
                    app.desktop_settings();
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Report(v)) => app.reported(v),
            Event::UserEvent(UserEvent::Discord(generation, message)) => {
                if app.desktop.rpc.is_some() && app.desktop.generation == generation {
                    app.desktop.connection = message;
                    app.social_status();
                }
            }
            Event::UserEvent(UserEvent::Lyrics(generation, key, result)) => {
                app.lyrics_loaded(generation, key, result);
            }
            Event::UserEvent(UserEvent::Audio(change)) => {
                app.audio_changed(change);
            }
            Event::UserEvent(UserEvent::Power(kind)) => {
                app.power_changed(kind);
            }
            Event::UserEvent(UserEvent::TaskbarButton) => app.show_taskbar_buttons(true),
            Event::UserEvent(UserEvent::Crashed(browser_lost)) => {
                if app.recover(browser_lost) {
                    *control = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::Scrobble(text)) => app.scrobble_status(text),
            Event::UserEvent(UserEvent::Linked(text)) => {
                app.desktop.linking = false;
                app.scrobble_status(text);
                app.desktop_settings();
            }
            Event::UserEvent(UserEvent::Skips(video, found)) => app.skips_loaded(&video, &found),
            Event::UserEvent(UserEvent::WidgetMoved(x, y)) => {
                app.widget_moved(x, y);
            }
            Event::UserEvent(UserEvent::Updated(msg)) => {
                app.desktop.updating = false;
                app.desktop.updated |= msg.starts_with("Installed");
                app.desktop.status = msg;
                app.desktop_settings();
            }
            Event::UserEvent(UserEvent::Status(msg)) => {
                app.desktop.status = msg;
                app.desktop_settings();
            }
            Event::UserEvent(UserEvent::Suspended(ok)) => {
                if !ok {
                    app.desktop.sleeping = false;
                }
                if !app.in_tray || app.desktop.playing {
                    if ok {
                        app.desktop.sleeping = true;
                    }
                    app.wake();
                } else {
                    app.sleep_deadline();
                }
            }
            Event::UserEvent(UserEvent::Scan(msg)) => {
                app.desktop.scanning = false;
                app.settings_event("storage", serde_json::json!(msg));
            }
            Event::UserEvent(UserEvent::Navigate(url)) => {
                let _ = app.webview.load_url(&url);
                app.show();
            }
            Event::UserEvent(UserEvent::Title(title)) => {
                let title = if title.is_empty() { TITLE } else { &title };
                let caption = if app.desktop.config["showTitle"] == false {
                    TITLE.to_owned()
                } else if app.desktop.config["titlebar"] == true {
                    format!("[ system24 ]   //   {title}")
                } else {
                    title.to_owned()
                };
                app.window.set_title(&caption);
                if let Some(tray) = &app.tray {
                    // Windows cuts tooltips off at 127 characters.
                    let _ = tray.set_tooltip(Some(title.chars().take(120).collect::<String>()));
                }
            }
            Event::WindowEvent { window_id, event, .. } if window_id == app.window.id() => {
                match event {
                    WindowEvent::CloseRequested => {
                        if app.run(Command::Close, target) {
                            *control = ControlFlow::Exit;
                        }
                    }
                    WindowEvent::Resized(_) => app.update_away(),
                    _ => {}
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.settings = None,
            _ => {}
        }
    });
    app.end_listen();
    app.remove_notification_icon();
    if let Some(dir) = temp {
        drop(app.settings.take());
        drop(app);
        drop(context);
        let path = dir.keep();
        for _ in 0..50 {
            if std::fs::remove_dir_all(&path).is_ok() || !path.exists() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        return Err(format!("Temporary profile could not be removed: {}", path.display()).into());
    }
    if let Some(change) = app.change.take() {
        // A different profile may belong to another account. Do not carry its predecessor's URL over.
        let base = app.base.clone();
        let current = app.data.clone();
        drop(app.settings.take());
        drop(app);
        drop(context);
        if let Err(error) = change.apply(&base, &current) {
            show_error(&format!(
                "Could not change the profile folder. The original profile is still selected.\n\n{error}"
            ));
        }
        restart(HOME)?;
    }
    Ok(())
}

fn restart(url: &str) -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?)
        .args([RESTARTED, url])
        .creation_flags(0x8)
        .spawn()?;
    Ok(())
}

/// Where the full window was before the mini player.
struct Placement {
    size: PhysicalSize<u32>,
    position: Option<PhysicalPosition<i32>>,
    maximized: bool,
}

/// Performance mode, maximum memory saving and the ad blocker only change at launch.
#[derive(PartialEq)]
struct EngineOptions {
    performance: bool,
    max_memory_saving: bool,
    ad_blocker: bool,
}

fn engine_options(state: &State) -> EngineOptions {
    let State { performance, max_memory_saving, ad_blocker, .. } = *state;
    EngineOptions { performance, max_memory_saving, ad_blocker }
}

fn browser_args(state: &State) -> String {
    let mut args = DISABLED_FEATURES.to_owned();
    if state.max_memory_saving {
        args = format!("{args},{MAX_MEMORY_SAVING_DISABLED} {MAX_MEMORY_SAVING_ARGS}");
    }
    if state.performance {
        args = format!("{args} {PERFORMANCE_ARGS}");
    }
    if state.cache > 0 {
        args.push_str(&format!(" --disk-cache-size={}", state.cache * 1048576));
    }
    args
}

struct App {
    desktop: desktop::Desktop,
    window: Window,
    webview: WebView,
    settings: Option<(WebView, Window)>,
    tray: Option<tray_icon::TrayIcon>,
    theme_id: Option<String>,
    extensions_loading: u8,
    start: String,
    state: State,
    /// The options as they were when the browser engine started.
    launched_with: EngineOptions,
    launched_at: Instant,
    data: PathBuf,
    base: PathBuf,
    change: Option<profile::Change>,
    proxy: Proxy,
    in_tray: bool,
    /// Minimized or in the tray.
    away: bool,
    /// Set while the mini player is showing.
    full: Option<Placement>,
    mini_position: Option<PhysicalPosition<i32>>,
    mini_size: LogicalSize<f64>,
}

impl App {
    /// Returns true when the app should end.
    fn run(&mut self, command: Command, target: &EventLoopWindowTarget<UserEvent>) -> bool {
        match command {
            Command::PageLoaded => {
                // A page that loads again has lost its lyrics and song details.
                self.desktop.track = serde_json::Value::Null;
                self.desktop.lyrics_key.clear();
                self.desktop.skips_video.clear();
                self.push_audio();
                self.push_eco();
                self.tell_page(if self.full.is_some() { "mini:on" } else { "mini:off" });
                self.tell_audio_only();
            }
            Command::SettingsLoaded => {
                self.read_startup();
                self.desktop.output_device = system::default_output();
                self.update_settings();
                self.desktop_settings();
            }
            Command::Show => self.show(),
            Command::Settings => {
                self.show();
                self.open_settings(target);
            }
            Command::Mini => {
                self.show();
                if self.full.is_some() { self.leave_mini() } else { self.enter_mini() }
            }
            Command::Widget => {
                self.toggle_widget();
            }
            Command::Close => {
                // Without a tray icon there would be no way back.
                if !self.state.close_to_tray || self.tray.is_none() {
                    let _ = self.save();
                    return true;
                }
                self.settings = None;
                self.in_tray = true;
                self.sleep_deadline();
                self.window.set_visible(false);
                self.update_away();
                let _ = self.save();
            }
            Command::Quit => {
                let _ = self.save();
                return true;
            }
            Command::Restart => {
                let _ = self.save();
                let url = self.webview.url().unwrap_or_default();
                match restart(if self.desktop.private { "--private" } else { &url }) {
                    Ok(_) => return true,
                    Err(error) => show_error(&format!("The app could not restart.\n\n{error}")),
                }
            }
            Command::ChooseProfile | Command::DefaultProfile => {
                if self.desktop.private {
                    return false;
                }
                let Some((_, settings)) = &self.settings else {
                    return false;
                };
                let owner = windows::Win32::Foundation::HWND(settings.hwnd() as _);
                match profile::request(
                    owner,
                    &self.base,
                    &self.data,
                    command == Command::DefaultProfile,
                    &self.webview,
                ) {
                    Ok(Some(change)) => {
                        if let Err(e) = self.save() {
                            show_error(&format!("Could not save your settings.\n\n{e}"));
                            return false;
                        }
                        self.change = Some(change);
                        return true;
                    }
                    Ok(None) => {}
                    Err(error) => show_error(&error.to_string()),
                }
            }
            Command::Performance(on) => {
                self.state.performance = on;
                // The moving effects are too heavy to draw without the GPU.
                self.state.max_memory_saving &= on;
                self.options_changed();
            }
            Command::AutoPerformance(on) => {
                self.state.auto_performance = on;
                self.options_changed();
            }
            Command::MaxMemorySaving(on) => {
                self.state.max_memory_saving = on;
                self.options_changed();
            }
            Command::AudioOnly(on) => {
                self.state.audio_only = on;
                self.options_changed();
                self.tell_audio_only();
            }
            Command::CloseToTray(on) => {
                self.state.close_to_tray = on;
                self.options_changed();
            }
            Command::AdBlocker(on) => {
                self.state.ad_blocker = on;
                self.options_changed();
            }
            Command::Page(message) => {
                self.wake();
                self.sleep_deadline();
                self.tell_page(message);
            }
        }
        false
    }

    fn extension_loaded(&mut self) {
        self.extensions_loading -= 1;
        if self.extensions_loading == 0 {
            let _ = self.webview.load_url(&self.start);
        }
    }

    fn tell_page(&self, message: &'static str) {
        let _ = self.webview.evaluate_script(&format!(
            "dispatchEvent(new CustomEvent('m24-app',{{detail:'{message}'}}))"
        ));
    }

    /// Makes the engine drop caches it can fill again. Music keeps playing.
    fn free_memory(&self) {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        // A failure only means the memory is given back later.
        unsafe {
            let _ = self.webview.controller().CoreWebView2().and_then(|core| {
                core.CallDevToolsProtocolMethod(
                    w!("Memory.simulatePressureNotification"),
                    w!(r#"{"level":"critical"}"#),
                    &done,
                )
            });
        }
    }

    fn tell_audio_only(&self) {
        self.tell_page(if self.state.audio_only { "audio:on" } else { "audio:off" });
    }

    fn options_changed(&self) {
        let _ = self.state.save(&self.data);
        self.update_settings();
    }

    fn update_settings(&self) {
        let Some((webview, _)) = &self.settings else { return };
        let State {
            auto_performance,
            close_to_tray,
            ad_blocker,
            max_memory_saving,
            audio_only,
            ..
        } = self.state;
        let folder = self.data.display().to_string().escape_default().to_string();
        let custom = self.base != self.data;
        let restart = engine_options(&self.state) != self.launched_with;
        let _ = webview.evaluate_script(&format!(
            "dispatchEvent(new CustomEvent('m24-app',{{detail:{{folder:'{folder}',custom:{custom},auto:{auto_performance},max:{max_memory_saving},audio:{audio_only},tray:{close_to_tray},adblock:{ad_blocker},restart:{restart}}}}}))"
        ));
    }

    fn open_settings(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if let Some((_, window)) = &self.settings {
            window.set_focus();
        } else if let Some(id) = &self.theme_id {
            match settings_window(target, &self.window, &self.webview, &self.proxy, id) {
                Ok(settings) => self.settings = Some(settings),
                Err(error) => show_error(&format!("The settings could not be opened.\n\n{error}")),
            }
        }
    }

    fn show(&mut self) {
        self.in_tray = false;
        self.sleep_deadline();
        self.window.set_visible(true);
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
        self.window.set_focus();
        self.update_away();
    }

    /// Automatic performance mode: a hidden page stops drawing but keeps playing.
    fn update_away(&mut self) {
        let away = self.in_tray || self.window.is_minimized();
        if away == self.away {
            return;
        }
        self.away = away;
        self.sleep_deadline();
        let _ = self.webview.set_visible(!away || !self.state.auto_performance);
        let low = away && self.state.auto_performance;
        let _ = self.webview.set_memory_usage_level(if low {
            MemoryUsageLevel::Low
        } else {
            MemoryUsageLevel::Normal
        });
    }

    fn enter_mini(&mut self) {
        let window = &self.window;
        let maximized = window.is_maximized();
        if maximized {
            window.set_maximized(false);
        }
        self.full = Some(Placement {
            size: window.inner_size(),
            position: window.outer_position().ok(),
            maximized,
        });
        let position = self.mini_position.or_else(|| {
            let screen = window.current_monitor()?;
            let scale = screen.scale_factor();
            let from_edge =
                |length: f64, size: f64, margin: f64| (length - (size + margin) * scale) as i32;
            Some(PhysicalPosition::new(
                screen.position().x
                    + from_edge(screen.size().width as f64, MINI_SIZE.width, MINI_MARGIN.0),
                screen.position().y
                    + from_edge(screen.size().height as f64, MINI_SIZE.height, MINI_MARGIN.1),
            ))
        });
        window.set_min_inner_size(Some(LogicalSize::new(340., 110.)));
        window.set_decorations(false);
        window.set_resizable(false);
        window.set_always_on_top(true);
        window.set_inner_size(self.mini_size);
        if let Some(position) = position {
            window.set_outer_position(position);
        }
        self.window_style();
        self.tell_page("mini:on");
    }

    fn leave_mini(&mut self) {
        let Some(full) = self.full.take() else { return };
        let window = &self.window;
        self.mini_position = window.outer_position().ok();
        if !window.is_maximized() && !window.is_minimized() {
            self.mini_size = window.inner_size().to_logical(window.scale_factor());
        }
        window.set_always_on_top(false);
        window.set_resizable(true);
        window.set_decorations(true);
        window.set_inner_size(full.size);
        window.set_min_inner_size(Some(MIN_SIZE));
        if let Some(position) = full.position {
            window.set_outer_position(position);
        }
        if full.maximized {
            window.set_maximized(true);
        }
        self.window_style();
        self.tell_page("mini:off");
    }

    fn save(&mut self) -> std::io::Result<()> {
        let (size, maximized) = match &self.full {
            Some(full) => (full.size, full.maximized),
            None => (self.window.inner_size(), self.window.is_maximized()),
        };
        self.state.maximized = maximized;
        if !maximized && !self.window.is_minimized() {
            let size: LogicalSize<f64> = size.to_logical(self.window.scale_factor());
            (self.state.width, self.state.height) = (size.width, size.height);
        }
        self.state.save(&self.data)
    }
}

/// The browser engine of a copy that just closed can take a moment to end, and it
/// refuses a new start with different options until then.
fn main_webview(
    window: &Window,
    context: &mut WebContext,
    proxy: &Proxy,
    state: &State,
) -> Result<WebView, Error> {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        match build_main_webview(window, context, proxy, state) {
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(250)),
            result => return Ok(result?),
        }
    }
}

fn build_main_webview(
    window: &Window,
    context: &mut WebContext,
    proxy: &Proxy,
    state: &State,
) -> wry::Result<WebView> {
    let (messages, titles, windows) = (proxy.clone(), proxy.clone(), proxy.clone());
    // The first song can load before the page has asked for the current options.
    let page_script = include_str!("page.js")
        .replace("AUDIO_ONLY_AT_LAUNCH", &state.audio_only.to_string())
        .replace("MAX_MEMORY_SAVING_AT_LAUNCH", &state.max_memory_saving.to_string());
    WebViewBuilder::new_with_web_context(context)
        .with_initialization_script(include_str!("playback.js"))
        .with_background_color(BACKGROUND)
        .with_browser_extensions_enabled(true)
        .with_additional_browser_args(browser_args(state))
        .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
        .with_devtools(cfg!(debug_assertions))
        .with_hotkeys_zoom(true)
        .with_initialization_script(page_script)
        .with_ipc_handler(move |request| {
            if request.uri().host() == Some("music.youtube.com") && request.body().len() < 16384 {
                if let Some(command) = Command::from_page(request.body()) {
                    let _ = messages.send_event(UserEvent::Command(command));
                } else if let Ok(v) = serde_json::from_str(request.body()) {
                    let _ = messages.send_event(UserEvent::Report(v));
                }
            }
        })
        .with_document_title_changed_handler(move |title| {
            let _ = titles.send_event(UserEvent::Title(title));
        })
        .with_navigation_handler(|url| {
            let allowed = url == "about:blank" || is_google(&url);
            if !allowed {
                open_in_browser(&url);
            }
            allowed
        })
        .with_new_window_req_handler(move |url, _| {
            open_link(&url, &windows);
            NewWindowResponse::Deny
        })
        .build(window)
}

/// Without this, the window stays blank when the page's process ends.
fn watch_crashes(webview: &WebView, proxy: &Proxy) -> Result<(), Error> {
    let proxy = proxy.clone();
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, details| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(details) = details {
            unsafe { details.ProcessFailedKind(&mut kind)? };
        }
        // WebView2 replaces the other processes, such as the GPU one, by itself.
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
        {
            let browser_lost = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
            let _ = proxy.send_event(UserEvent::Crashed(browser_lost));
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe { webview.controller().CoreWebView2()?.add_ProcessFailed(&handler, &mut token)? };
    Ok(())
}

/// Adds a bundled extension, then reports its id. The first page waits for this, so it
/// is themed and free of ads from the start.
fn add_extension(
    webview: &WebView,
    folder: &Path,
    enabled: bool,
    done: impl FnOnce(Result<String, String>) + 'static,
) -> Result<(), Error> {
    let added =
        ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, extension| {
            let extension =
                match result.and_then(|()| extension.ok_or_else(windows::core::Error::empty)) {
                    Ok(extension) => extension,
                    Err(error) => {
                        done(Err(error.to_string()));
                        return Ok(());
                    }
                };
            let mut id = PWSTR::null();
            unsafe { extension.Id(&mut id)? };
            let id = take_pwstr(id);
            let set = BrowserExtensionEnableCompletedHandler::create(Box::new(move |result| {
                done(result.map(|()| id).map_err(|error| error.to_string()));
                Ok(())
            }));
            unsafe { extension.Enable(enabled, &set) }
        }));
    unsafe {
        webview
            .controller()
            .CoreWebView2()?
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile7>()?
            .AddBrowserExtension(&HSTRING::from(folder), &added)?;
    }
    Ok(())
}

fn settings_window(
    target: &EventLoopWindowTarget<UserEvent>,
    parent: &Window,
    main: &WebView,
    proxy: &Proxy,
    theme_id: &str,
) -> Result<(WebView, Window), Error> {
    let position = parent.outer_position().unwrap_or_default();
    let window = WindowBuilder::new()
        .with_title("Settings")
        .with_position(PhysicalPosition::new(position.x.max(0) + 40, position.y.max(0) + 40))
        .with_theme(Some(Theme::Dark))
        .with_background_color(BACKGROUND)
        .with_inner_size(LogicalSize::new(600.0, 760.0))
        .with_min_inner_size(LogicalSize::new(340.0, 300.0))
        .with_owner_window(parent.hwnd() as _)
        .build(target)?;
    let origin = format!("chrome-extension://{theme_id}/");
    let page = format!("{origin}popup.html");
    let settings_host = theme_id.to_owned();
    let (messages, links) = (proxy.clone(), proxy.clone());
    let webview = WebViewBuilder::new()
        .with_environment(main.environment())
        .with_browser_extensions_enabled(true)
        .with_background_color(BACKGROUND)
        .with_devtools(cfg!(debug_assertions))
        .with_initialization_script(include_str!("settings.js"))
        // This view can only show the bundled page, so its messages can be trusted.
        .with_navigation_handler(move |url| url.starts_with(&origin))
        .with_ipc_handler(move |request| {
            if request.uri().host() != Some(settings_host.as_str()) || request.body().len() > 220000
            {
                return;
            }
            if let Ok(v) = serde_json::from_str(request.body()) {
                let _ = messages.send_event(UserEvent::Manage(v));
            } else if let Some(command) = Command::from_settings(request.body()) {
                let _ = messages.send_event(UserEvent::Command(command));
            }
        })
        .with_new_window_req_handler(move |url, _| {
            open_link(&url, &links);
            NewWindowResponse::Deny
        })
        .with_url(page)
        .build(&window)?;
    Ok((webview, window))
}

/// YouTube Music and Google's sign-in stay in the app. Everything else goes to the browser.
fn open_link(url: &str, proxy: &EventLoopProxy<UserEvent>) {
    if matches!(host(url).as_deref(), Some("music.youtube.com" | "accounts.google.com")) {
        let _ = proxy.send_event(UserEvent::Navigate(url.to_owned()));
    } else {
        open_in_browser(url);
    }
}

fn open_in_browser(url: &str) {
    // Only web links: anything else could start a program.
    if host(url).is_some() {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    }
}

fn host(url: &str) -> Option<String> {
    let uri: wry::http::Uri = url.split('#').next()?.parse().ok()?;
    (uri.scheme_str() == Some("https")).then(|| uri.host().map(str::to_ascii_lowercase))?
}

/// Signing in passes through youtube.com, google.com and a country domain such as google.co.uk.
fn is_google(url: &str) -> bool {
    let Some(host) = host(url) else { return false };
    if ["youtube.com", "google.com"].iter().any(|domain| {
        host.strip_suffix(domain).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    }) {
        return true;
    }
    let Some(suffix) = host.strip_prefix("accounts.google.") else {
        return false;
    };
    match suffix.split('.').collect::<Vec<_>>()[..] {
        [country] => country.len() == 2,
        ["co" | "com", country] => country.len() == 2,
        _ => false,
    }
}

/// Returns nothing when another copy is running, after asking that copy to show itself.
/// The handle is held until the process ends.
fn single_instance(restarted: bool) -> Result<Option<HANDLE>, Error> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let handle = unsafe { CreateMutexW(None, false, INSTANCE)? };
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return Ok(Some(handle));
        }
        unsafe { CloseHandle(handle)? };
        // The copy that started this one is still closing.
        if restarted && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        unsafe {
            if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, SHOW_EVENT) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(event);
            }
        }
        return Ok(None);
    }
}

/// Shows the window when the app is started a second time.
fn show_when_asked(proxy: &Proxy) {
    let proxy = proxy.clone();
    thread::spawn(move || unsafe {
        let Ok(event) = CreateEventW(None, false, false, SHOW_EVENT) else { return };
        while WaitForSingleObject(event, INFINITE).0 == 0 {
            if proxy.send_event(UserEvent::Command(Command::Show)).is_err() {
                return;
            }
        }
    });
}

fn show_error(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(TITLE), MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_google_pages_in_the_app() {
        for url in [
            "https://music.youtube.com/watch?v=a",
            "https://accounts.google.com/signin",
            "https://accounts.google.co.uk/accounts/SetSID",
            "https://accounts.google.de/accounts/SetSID",
            "https://consent.youtube.com/m",
        ] {
            assert!(is_google(url), "{url}");
        }
        for url in [
            "http://music.youtube.com/",
            "https://evilyoutube.com/",
            "https://youtube.com.evil.example/",
            "https://accounts.google.evil.example/",
            "https://user@evil.example/youtube.com",
            "file:///C:/Windows/notepad.exe",
            "javascript:alert(1)",
        ] {
            assert!(!is_google(url), "{url}");
        }
    }

    #[test]
    fn the_engine_gets_one_list_of_disabled_features() {
        let data = std::env::temp_dir().join("ytmusic-system24-no-such-folder");
        let mut state = State::load(&data);
        assert_eq!(browser_args(&state), DISABLED_FEATURES);
        state.performance = true;
        state.max_memory_saving = true;
        let args = browser_args(&state);
        assert_eq!(args.matches("--disable-features=").count(), 1);
        assert!(args.contains("msPdfOOUI,AudioServiceOutOfProcess"));
        assert!(args.contains("--disable-gpu") && args.contains("--js-flags"));
    }

    #[test]
    fn the_page_cannot_use_the_settings_commands() {
        assert_eq!(Command::from_page("mini"), Some(Command::Mini));
        assert_eq!(Command::from_page("restart"), None);
        for action in ["profile:choose", "profile:default"] {
            assert_eq!(Command::from_page(action), None);
            assert!(Command::from_settings(action).is_some());
        }
        assert_eq!(Command::from_settings("profile:choose:C:/other"), None);
        assert_eq!(Command::from_page("set:adblock:off"), None);
        assert_eq!(Command::from_settings("set:adblock:off"), Some(Command::AdBlocker(false)));
    }
}
