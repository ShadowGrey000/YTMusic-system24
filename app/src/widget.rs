//! Ultra-lightweight native Win32 GDI desktop widget.
//! Zero extra WebView2 surface or background threads; repaints only when track state changes.
use super::{Command, Proxy, UserEvent};
use std::sync::Once;
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{PCWSTR, w},
};

const CLASS_NAME: PCWSTR = w!("YTMusicSystem24Widget");
const BASE_W: i32 = 340;
const BASE_H: i32 = 84;
static REGISTER: Once = Once::new();

pub struct WidgetConfig {
    pub opacity: u8,
    pub click_through: bool,
    pub pin: bool,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

struct WidgetState {
    proxy: Proxy,
    title: String,
    artist: String,
    time_text: String,
    playing: bool,
    liked: bool,
    progress: f32,
    accent: u32,
    click_through: bool,
    hover: i32,
    scale: f32,
}

impl WidgetState {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    fn button_rects(&self, w: i32, h: i32) -> [RECT; 5] {
        let bw = self.px(28);
        let bh = self.px(22);
        let pad = self.px(8);
        let top_y = self.px(6);
        let bot_y = h - bh - self.px(10);
        // [prev, play/pause, next, close, like]
        let next_x = w - pad - bw;
        let play_x = next_x - bw - self.px(3);
        let prev_x = play_x - bw - self.px(3);
        let like_x = prev_x - bw - self.px(3);
        let close_w = self.px(24);
        let close_h = self.px(20);
        [
            RECT { left: prev_x, top: bot_y, right: prev_x + bw, bottom: bot_y + bh },
            RECT { left: play_x, top: bot_y, right: play_x + bw, bottom: bot_y + bh },
            RECT { left: next_x, top: bot_y, right: next_x + bw, bottom: bot_y + bh },
            RECT { left: w - pad - close_w, top: top_y, right: w - pad, bottom: top_y + close_h },
            RECT { left: like_x, top: bot_y, right: like_x + bw, bottom: bot_y + bh },
        ]
    }

    fn hit_button(&self, x: i32, y: i32, w: i32, h: i32) -> i32 {
        if self.click_through {
            return -1;
        }
        for (idx, r) in self.button_rects(w, h).iter().enumerate() {
            if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
                return idx as i32;
            }
        }
        -1
    }
}

pub struct DesktopWidget {
    hwnd: HWND,
    state: *mut WidgetState,
}

impl DesktopWidget {
    pub fn create(proxy: Proxy, cfg: &WidgetConfig) -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            REGISTER.call_once(|| {
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: instance.into(),
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: CLASS_NAME,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);
            });

            let state = Box::into_raw(Box::new(WidgetState {
                proxy,
                title: "Nothing playing".into(),
                artist: "YT Music // system24".into(),
                time_text: String::new(),
                playing: false,
                liked: false,
                progress: 0.0,
                accent: 0x0045_45ff, // #ff4545 in BGR COLORREF
                click_through: cfg.click_through,
                hover: -1,
                scale: 1.0,
            }));

            let mut ex = WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE;
            if cfg.pin {
                ex |= WS_EX_TOPMOST;
            }
            if cfg.click_through {
                ex |= WS_EX_TRANSPARENT;
            }

            let mut work = RECT::default();
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            let x = cfg.x.unwrap_or(work.right - BASE_W - 20).max(work.left);
            let y = cfg.y.unwrap_or(work.bottom - BASE_H - 20).max(work.top);

            let Ok(hwnd) = CreateWindowExW(
                ex,
                CLASS_NAME,
                w!("YT Music Widget"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                BASE_W,
                BASE_H,
                None,
                None,
                Some(instance.into()),
                Some(state.cast()),
            ) else {
                drop(Box::from_raw(state));
                return None;
            };

            let alpha = (u32::from(cfg.opacity.clamp(25, 100)) * 255 / 100) as u8;
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(hwnd), None, false);
            Some(Self { hwnd, state })
        }
    }

    pub fn apply_config(&self, cfg: &WidgetConfig) {
        unsafe {
            let st = &mut *self.state;
            st.click_through = cfg.click_through;
            if cfg.click_through {
                st.hover = -1;
            }
            let mut ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            if cfg.click_through {
                ex |= WS_EX_TRANSPARENT.0;
            } else {
                ex &= !WS_EX_TRANSPARENT.0;
            }
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, ex as i32);
            let alpha = (u32::from(cfg.opacity.clamp(25, 100)) * 255 / 100) as u8;
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
            let insert_after = if cfg.pin { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(
                self.hwnd,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn reset_position(&self) {
        unsafe {
            let mut work = RECT::default();
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            let x = (work.right - BASE_W - 20).max(work.left);
            let y = (work.bottom - BASE_H - 20).max(work.top);
            let _ = SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    pub fn update_track(&self, title: &str, artist: &str, playing: bool, pos_s: f64, dur_s: f64) {
        unsafe {
            let st = &mut *self.state;
            let next_title = if title.is_empty() { "Nothing playing" } else { title };
            let next_artist = if artist.is_empty() { "YT Music // system24" } else { artist };
            let (next_prog, next_time) = if dur_s > 0.0 && pos_s >= 0.0 {
                let p = (pos_s / dur_s).clamp(0.0, 1.0) as f32;
                let t = format!("{} / {}", fmt_clock(pos_s), fmt_clock(dur_s));
                (p, t)
            } else {
                (0.0, String::new())
            };
            let changed = st.title != next_title
                || st.artist != next_artist
                || st.playing != playing
                || st.time_text != next_time
                || (st.progress - next_prog).abs() > 0.004;
            if !changed {
                return;
            }
            st.title.clear();
            st.title.push_str(next_title);
            st.artist.clear();
            st.artist.push_str(next_artist);
            st.time_text = next_time;
            st.playing = playing;
            st.progress = next_prog;
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_liked(&self, liked: bool) {
        unsafe {
            let st = &mut *self.state;
            if st.liked != liked {
                st.liked = liked;
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    pub fn set_accent(&self, hex: &str) {
        let Some(bgr) = parse_hex_bgr(hex) else { return };
        unsafe {
            let st = &mut *self.state;
            if st.accent != bgr {
                st.accent = bgr;
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }
}

impl Drop for DesktopWidget {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn fmt_clock(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn parse_hex_bgr(hex: &str) -> Option<u32> {
    let clean = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if clean.len() != 6 || !clean.is_ascii() {
        return None;
    }
    let r = u32::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u32::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u32::from_str_radix(&clean[4..6], 16).ok()?;
    Some((b << 16) | (g << 8) | r)
}

unsafe fn paint(hwnd: HWND, st: &WidgetState) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w <= 0 || h <= 0 {
            let _ = EndPaint(hwnd, &ps);
            return;
        }

        let mem = CreateCompatibleDC(Some(hdc));
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem, bmp.into());

        // Background + 1px border + 3px accent left edge.
        let bg = CreateSolidBrush(COLORREF(0x0010_1010));
        let border = CreateSolidBrush(COLORREF(0x0034_3434));
        let accent = CreateSolidBrush(COLORREF(st.accent));
        let track_bg = CreateSolidBrush(COLORREF(0x0026_2626));
        let _ = FillRect(mem, &rc, bg);
        let _ = FrameRect(mem, &rc, border);
        let stripe = RECT { left: 1, top: 1, right: 4, bottom: h - 4 };
        let _ = FillRect(mem, &stripe, accent);

        // Progress bar along bottom edge.
        let prog_track = RECT { left: 1, top: h - 4, right: w - 1, bottom: h - 1 };
        let _ = FillRect(mem, &prog_track, track_bg);
        let fill_w = ((w - 2) as f32 * st.progress.clamp(0.0, 1.0)).round() as i32;
        if fill_w > 0 {
            let prog_fill = RECT { left: 1, top: h - 4, right: 1 + fill_w, bottom: h - 1 };
            let _ = FillRect(mem, &prog_fill, accent);
        }

        let _ = SetBkMode(mem, TRANSPARENT);
        let font_title = CreateFontW(
            -st.px(15),
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (FIXED_PITCH.0 | FF_MODERN.0) as u32,
            w!("Consolas"),
        );
        let font_sub = CreateFontW(
            -st.px(12),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (FIXED_PITCH.0 | FF_MODERN.0) as u32,
            w!("Consolas"),
        );

        let left_x = st.px(12);
        let right_pad = if st.click_through { st.px(12) } else { st.px(38) };

        // Title
        let old_font = SelectObject(mem, font_title.into());
        let _ = SetTextColor(mem, COLORREF(0x00e8_e8e8));
        let mut title_rc =
            RECT { left: left_x, top: st.px(9), right: w - right_pad, bottom: st.px(29) };
        let mut title_u16: Vec<u16> = st.title.encode_utf16().collect();
        DrawTextW(
            mem,
            &mut title_u16,
            &mut title_rc,
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // Artist
        SelectObject(mem, font_sub.into());
        let _ = SetTextColor(mem, COLORREF(0x00a2_a2a2));
        let mut artist_rc =
            RECT { left: left_x, top: st.px(30), right: w - st.px(12), bottom: st.px(48) };
        let mut artist_u16: Vec<u16> = st.artist.encode_utf16().collect();
        DrawTextW(
            mem,
            &mut artist_u16,
            &mut artist_rc,
            DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // Time / status on bottom-left
        let _ = SetTextColor(mem, COLORREF(0x0088_8888));
        let status_label = if !st.time_text.is_empty() {
            st.time_text.as_str()
        } else if st.click_through {
            "click-through"
        } else {
            ""
        };
        if !status_label.is_empty() {
            let mut time_rc = RECT {
                left: left_x,
                top: h - st.px(28),
                right: if st.click_through { w - st.px(12) } else { w - st.px(141) },
                bottom: h - st.px(9),
            };
            let mut time_u16: Vec<u16> = status_label.encode_utf16().collect();
            DrawTextW(
                mem,
                &mut time_u16,
                &mut time_rc,
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        // Interactive text buttons when not click-through
        if !st.click_through {
            let labels = ["|<", if st.playing { "||" } else { ">" }, ">|", "x", "\u{2665}"];
            let rects = st.button_rects(w, h);
            let hover_bg = CreateSolidBrush(COLORREF(0x001f_1f1f));
            for (idx, mut r) in rects.into_iter().enumerate() {
                let is_hover = st.hover == idx as i32;
                if is_hover {
                    let _ = FillRect(mem, &r, hover_bg);
                    let _ = FrameRect(mem, &r, accent);
                    let _ = SetTextColor(mem, COLORREF(st.accent));
                } else {
                    let _ = FrameRect(mem, &r, border);
                    let on = idx == 4 && st.liked;
                    let _ = SetTextColor(mem, COLORREF(if on { st.accent } else { 0x00cf_cfcf }));
                }
                let mut u16_label: Vec<u16> = labels[idx].encode_utf16().collect();
                DrawTextW(
                    mem,
                    &mut u16_label,
                    &mut r,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
            let _ = DeleteObject(hover_bg.into());
        }

        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);

        SelectObject(mem, old_font);
        SelectObject(mem, old_bmp);
        let _ = DeleteObject(font_title.into());
        let _ = DeleteObject(font_sub.into());
        let _ = DeleteObject(bg.into());
        let _ = DeleteObject(border.into());
        let _ = DeleteObject(accent.into());
        let _ = DeleteObject(track_bg.into());
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WidgetState;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let st = &mut *ptr;
        match msg {
            WM_PAINT => {
                paint(hwnd, st);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_NCHITTEST => {
                if st.click_through {
                    return LRESULT(HTTRANSPARENT as isize);
                }
                let mut pt = POINT {
                    x: (lparam.0 & 0xffff) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xffff) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut pt);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                if st.hit_button(pt.x, pt.y, rc.right, rc.bottom) >= 0 {
                    LRESULT(HTCLIENT as isize)
                } else {
                    LRESULT(HTCAPTION as isize)
                }
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let hit = st.hit_button(x, y, rc.right, rc.bottom);
                if hit != st.hover {
                    st.hover = hit;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_NCMOUSEMOVE => {
                if st.hover != -1 {
                    st.hover = -1;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                match st.hit_button(x, y, rc.right, rc.bottom) {
                    0 => {
                        let _ = st.proxy.send_event(UserEvent::Command(Command::Page("previous")));
                    }
                    1 => {
                        let _ = st.proxy.send_event(UserEvent::Command(Command::Page("toggle")));
                    }
                    2 => {
                        let _ = st.proxy.send_event(UserEvent::Command(Command::Page("next")));
                    }
                    3 => {
                        let _ = st.proxy.send_event(UserEvent::Command(Command::Widget));
                    }
                    4 => {
                        let _ = st.proxy.send_event(UserEvent::Command(Command::Page("like")));
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_EXITSIZEMOVE => {
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc).is_ok() {
                    let _ = st.proxy.send_event(UserEvent::WidgetMoved(rc.left, rc.top));
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_accent_into_win32_bgr() {
        assert_eq!(parse_hex_bgr("#ff4545"), Some(0x0045_45ff));
        assert_eq!(parse_hex_bgr("112233"), Some(0x0033_2211));
        assert_eq!(parse_hex_bgr("#fff"), None);
        assert_eq!(parse_hex_bgr("zzzzzz"), None);
        assert_eq!(parse_hex_bgr("aéaéé"), None);
        assert_eq!(parse_hex_bgr("ééé"), None);
    }
}
