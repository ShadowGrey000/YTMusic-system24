//! Native Windows desktop and performance helpers: taskbar progress, power/battery status,
//! gaming-mode detection, working-set trim, and Core Audio disconnect/reconnect notifications.
use super::{Proxy, UserEvent};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Media::Audio::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            ProcessStatus::K32EmptyWorkingSet,
            Threading::GetCurrentProcess,
        },
        UI::{
            Shell::*,
            WindowsAndMessaging::{WM_NCDESTROY, WM_POWERBROADCAST},
        },
    },
    core::{PCWSTR, Result as WinResult, implement},
};

const POWER_SUBCLASS: usize = 0x2404;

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
}

impl Default for Taskbar {
    fn default() -> Self {
        Self { list: None, mode: TaskbarMode::None, last_val: 0, last_total: 0 }
    }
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

/// Windows sends power broadcasts straight to the window procedure, so the message loop never
/// sees them.
pub fn watch_power(hwnd: HWND, proxy: Proxy) {
    let proxy = Box::into_raw(Box::new(proxy));
    unsafe {
        if !SetWindowSubclass(hwnd, Some(power_proc), POWER_SUBCLASS, proxy as usize).as_bool() {
            drop(Box::from_raw(proxy));
        }
    }
}

unsafe extern "system" fn power_proc(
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
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(power_proc), id);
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
