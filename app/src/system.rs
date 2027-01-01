//! Native Windows desktop and performance helpers: taskbar progress, power/battery status,
//! gaming-mode detection, working-set trim, and Core Audio disconnect/reconnect notifications.
use super::{Command, Proxy, UserEvent};
use std::sync::OnceLock;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Media::Audio::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, STGM_READ},
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            ProcessStatus::K32EmptyWorkingSet,
            Threading::GetCurrentProcess,
        },
        UI::{
            Shell::*,
            WindowsAndMessaging::{
                CreateIcon, GetSystemMetrics, HICON, RegisterWindowMessageW, SM_CXSMICON,
                WM_COMMAND, WM_NCDESTROY, WM_POWERBROADCAST,
            },
        },
    },
    core::{PCWSTR, Result as WinResult, implement, w},
};

const SUBCLASS: usize = 0x2404;
/// Command IDs of the buttons in the taskbar preview, in order.
const FIRST_BUTTON: usize = 0x2410;
const BUTTONS: [&str; 4] = ["previous", "toggle", "next", "like"];
/// Sent by Windows when the taskbar button exists, and again after Explorer restarts.
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioChange {
    Removed(String),
    Added(String),
    DefaultChanged(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskbarMode {
    None,
    Normal,
    Paused,
}

pub struct Taskbar {
    list: Option<ITaskbarList3>,
    mode: TaskbarMode,
    last_val: u64,
    last_total: u64,
    /// Previous, play, pause, next, like and unlike.
    icons: Option<[HICON; 6]>,
    /// Playing and liked, as the buttons show them now.
    shown: Option<(bool, bool)>,
}

impl Default for Taskbar {
    fn default() -> Self {
        Self {
            list: None,
            mode: TaskbarMode::None,
            last_val: 0,
            last_total: 0,
            icons: None,
            shown: None,
        }
    }
}

/// Whether a point of the 24 x 24 drawing belongs to the icon.
fn covers(icon: usize, x: f64, y: f64) -> bool {
    let bar = |left: f64, right: f64| (left..right).contains(&x) && (4.0..20.0).contains(&y);
    // A triangle from a flat side at `side` to a tip at `tip`.
    let arrow = |side: f64, tip: f64| {
        let along = (x - side) / (tip - side);
        (0.0..=1.0).contains(&along) && (y - 12.0).abs() <= 8.0 * (1.0 - along)
    };
    let heart = |size: f64| {
        let (u, v) = ((x - 12.0) / size, (11.0 - y) / size);
        (u * u + v * v - 1.0).powi(3) <= u * u * v * v * v
    };
    match icon {
        0 => bar(4.0, 7.0) || arrow(20.0, 8.0),
        1 => arrow(6.0, 21.0),
        2 => bar(5.0, 10.0) || bar(14.0, 19.0),
        3 => bar(17.0, 20.0) || arrow(4.0, 16.0),
        4 => heart(8.5) && !heart(6.0),
        _ => heart(8.5),
    }
}

/// Draws an icon in the app's red, which is visible on light and dark taskbars.
fn draw_icon(icon: usize, size: i32) -> WinResult<HICON> {
    const STEPS: i32 = 4;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let at = |pixel: i32, step: i32| {
                (f64::from(pixel) + (f64::from(step) + 0.5) / f64::from(STEPS)) * 24.0
                    / f64::from(size)
            };
            let hits = (0..STEPS * STEPS)
                .filter(|step| covers(icon, at(x, step % STEPS), at(y, step / STEPS)))
                .count() as i32;
            pixels.extend([0x45, 0x45, 0xff, (hits * 255 / (STEPS * STEPS)) as u8]);
        }
    }
    // Windows uses the alpha above. The mask is still required, with rows of whole words.
    let mask = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
    unsafe { CreateIcon(None, size, size, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
}

impl Taskbar {
    fn ensure(&mut self) -> Option<&ITaskbarList3> {
        if self.list.is_none() {
            let created: WinResult<ITaskbarList3> = (|| unsafe {
                let list: ITaskbarList3 =
                    CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
                list.HrInit()?;
                Ok(list)
            })();
            self.list = created.ok();
        }
        self.list.as_ref()
    }

    /// Shows playback buttons in the taskbar preview. `created` means the taskbar button is new.
    pub fn show_buttons(&mut self, hwnd: HWND, playing: bool, liked: bool, created: bool) {
        if !created && self.shown.is_none_or(|shown| shown == (playing, liked)) {
            return;
        }
        if self.icons.is_none() {
            let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
            let drawn: WinResult<Vec<_>> = (0..6).map(|icon| draw_icon(icon, size)).collect();
            self.icons = drawn.ok().and_then(|icons| icons.try_into().ok());
        }
        let Some(icons) = self.icons else { return };
        let looks = [
            (icons[0], "Previous"),
            if playing { (icons[2], "Pause") } else { (icons[1], "Play") },
            (icons[3], "Next"),
            if liked { (icons[5], "Unlike") } else { (icons[4], "Like") },
        ];
        let mut buttons = [THUMBBUTTON::default(); BUTTONS.len()];
        for (index, (button, (icon, tip))) in buttons.iter_mut().zip(looks).enumerate() {
            button.dwMask = THB_ICON | THB_TOOLTIP | THB_FLAGS;
            button.iId = (FIRST_BUTTON + index) as u32;
            button.hIcon = icon;
            button.dwFlags = THBF_ENABLED;
            for (out, unit) in button.szTip.iter_mut().zip(tip.encode_utf16()) {
                *out = unit;
            }
        }
        let Some(list) = self.ensure() else { return };
        let done = unsafe {
            if created {
                list.ThumbBarAddButtons(hwnd, &buttons)
            } else {
                list.ThumbBarUpdateButtons(hwnd, &buttons)
            }
        };
        if done.is_ok() {
            self.shown = Some((playing, liked));
        }
    }

    pub fn update(&mut self, hwnd: HWND, enabled: bool, playing: bool, pos_ms: u64, dur_ms: u64) {
        if !enabled || dur_ms == 0 {
            if self.mode != TaskbarMode::None {
                if let Some(list) = self.list.as_ref() {
                    unsafe {
                        let _ = list.SetProgressState(hwnd, TBPF_NOPROGRESS);
                    }
                }
                self.mode = TaskbarMode::None;
                self.last_val = 0;
                self.last_total = 0;
            }
            return;
        }
        let target_mode = if playing { TaskbarMode::Normal } else { TaskbarMode::Paused };
        let clamped = pos_ms.min(dur_ms);
        if self.mode == target_mode && self.last_val == clamped && self.last_total == dur_ms {
            return;
        }
        let mode_changed = self.mode != target_mode;
        let Some(list) = self.ensure() else { return };
        unsafe {
            if mode_changed {
                let flag = if playing { TBPF_NORMAL } else { TBPF_PAUSED };
                let _ = list.SetProgressState(hwnd, flag);
            }
            let _ = list.SetProgressValue(hwnd, clamped, dur_ms);
        }
        self.mode = target_mode;
        self.last_val = clamped;
        self.last_total = dur_ms;
    }
}

pub fn on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return false;
    }
    status.ACLineStatus == 0 || status.SystemStatusFlag == 1
}

pub fn is_gaming() -> bool {
    matches!(
        unsafe { SHQueryUserNotificationState() },
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_BUSY)
    )
}

/// The ID and name of the output that Windows plays through now.
pub fn default_output() -> Option<(String, String)> {
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        let name = device
            .OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|value| value.to_string())
            .ok()
            .filter(|name| !name.is_empty());
        Some((id?, name.unwrap_or_else(|| "Default output".into())))
    }
}

/// Windows sends power broadcasts and taskbar clicks straight to the window procedure, so the
/// message loop never sees them.
pub fn watch_window(hwnd: HWND, proxy: Proxy) {
    TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) });
    let proxy = Box::into_raw(Box::new(proxy));
    unsafe {
        if !SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS, proxy as usize).as_bool() {
            drop(Box::from_raw(proxy));
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        let proxy = data as *mut Proxy;
        if msg == WM_POWERBROADCAST && matches!(wparam.0, 4 | 7 | 10 | 18) {
            let _ = (*proxy).send_event(UserEvent::Power(wparam.0 as u32));
        } else if TASKBAR_CREATED.get() == Some(&msg) {
            let _ = (*proxy).send_event(UserEvent::TaskbarButton);
        } else if msg == WM_COMMAND
            && (wparam.0 >> 16) as u32 & 0xffff == THBN_CLICKED
            && let Some(name) =
                (wparam.0 & 0xffff).checked_sub(FIRST_BUTTON).and_then(|i| BUTTONS.get(i))
        {
            let _ = (*proxy).send_event(UserEvent::Command(Command::Page(name)));
            return LRESULT(0);
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(window_proc), id);
            drop(Box::from_raw(proxy));
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

pub fn trim_host_memory() {
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[implement(IMMNotificationClient)]
struct AudioClient {
    proxy: Proxy,
}

impl AudioClient {
    fn id(pwstr: PCWSTR) -> String {
        if pwstr.is_null() {
            String::new()
        } else {
            unsafe { pwstr.to_string().unwrap_or_default() }
        }
    }
}

#[allow(non_snake_case)]
impl IMMNotificationClient_Impl for AudioClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        pwstrdeviceid: &PCWSTR,
        dwnewstate: DEVICE_STATE,
    ) -> WinResult<()> {
        let id = AudioClient::id(*pwstrdeviceid);
        // Endpoint IDs for microphones start with {0.0.1. and must not pause the music.
        if id.starts_with("{0.0.1.") {
            return Ok(());
        }
        let event = if dwnewstate == DEVICE_STATE_ACTIVE {
            AudioChange::Added(id)
        } else {
            AudioChange::Removed(id)
        };
        let _ = self.proxy.send_event(UserEvent::Audio(event));
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> WinResult<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, pwstrdeviceid: &PCWSTR) -> WinResult<()> {
        let id = AudioClient::id(*pwstrdeviceid);
        if !id.starts_with("{0.0.1.") {
            let _ = self.proxy.send_event(UserEvent::Audio(AudioChange::Removed(id)));
        }
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        pwstrdefaultdeviceid: &PCWSTR,
    ) -> WinResult<()> {
        if flow == eRender && role == eMultimedia {
            let _ = self.proxy.send_event(UserEvent::Audio(AudioChange::DefaultChanged(
                AudioClient::id(*pwstrdefaultdeviceid),
            )));
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &windows::Win32::Foundation::PROPERTYKEY,
    ) -> WinResult<()> {
        Ok(())
    }
}

pub struct AudioWatcher {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl AudioWatcher {
    pub fn start(proxy: Proxy) -> Option<Self> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
            let client: IMMNotificationClient = AudioClient { proxy }.into();
            enumerator.RegisterEndpointNotificationCallback(&client).ok()?;
            Some(Self { enumerator, client })
        }
    }
}

impl Drop for AudioWatcher {
    fn drop(&mut self) {
        unsafe {
            let _ = self.enumerator.UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_icons_have_the_right_shape() {
        // Play points right, next points at its bar, and a liked heart is filled.
        assert!(covers(1, 8.0, 6.0) && !covers(1, 19.0, 6.0) && covers(1, 19.0, 12.0));
        assert!(covers(3, 18.0, 5.0) && !covers(3, 14.0, 5.0));
        assert!(covers(5, 12.0, 12.0) && !covers(4, 12.0, 12.0) && !covers(5, 2.0, 21.0));
        for icon in 0..6 {
            assert!(draw_icon(icon, 16).is_ok());
        }
    }
}
