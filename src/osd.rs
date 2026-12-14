use crate::{
    config::{NotificationStyle, Profile},
    hid::os_error,
};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("SM809.ProfileNotification");
pub const PROFILE_ONE: u32 = WM_APP + 103;
pub const PROFILE_TWO: u32 = WM_APP + 104;
pub const DISMISS_TIMER: usize = 1;
const OFFSET: i32 = 16;
const TRANSPARENT_KEY: COLORREF = 0;
const MINIMAL_BACKGROUND: COLORREF = rgb(37, 37, 37);
const BACKGROUND: COLORREF = rgb(25, 30, 29);
const BORDER: COLORREF = rgb(65, 78, 72);
const ACCENT: COLORREF = rgb(127, 198, 159);
const TEXT: COLORREF = rgb(230, 237, 234);
const WHITE: COLORREF = rgb(255, 255, 255);
const TEXT_FLAGS: DRAW_TEXT_FORMAT = DT_LEFT | DT_SINGLELINE | DT_NOPREFIX;

const fn rgb(red: u32, green: u32, blue: u32) -> COLORREF {
    red | (green << 8) | (blue << 16)
}

pub fn cursor_position() -> Result<POINT, String> {
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) } == 0 {
        return Err(os_error("Read cursor position for profile notification"));
    }
    Ok(cursor)
}

pub fn post_verified_switch(control: HWND, profile: Profile) -> Result<(), String> {
    let cursor = cursor_position()?;
    let message = match profile {
        Profile::One => PROFILE_ONE,
        Profile::Two => PROFILE_TWO,
    };
    // Use one message parameter per coordinate to preserve signed desktop positions.
    if unsafe { PostMessageW(control, message, cursor.x as usize, cursor.y as isize) } == 0 {
        return Err(os_error("Queue profile notification"));
    }
    Ok(())
}

pub struct Overlay {
    window: HWND,
    control: HWND,
    deadline: Option<Instant>,
}

impl Overlay {
    pub fn new(control: HWND, cursor: POINT) -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err(os_error("Register the profile notification window"));
        }
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                CLASS,
                w!(""),
                WS_POPUP,
                cursor.x,
                cursor.y,
                1,
                1,
                control,
                null_mut(),
                instance,
                null(),
            )
        };
        if window.is_null() {
            let error = os_error("Create the profile notification window");
            unsafe { UnregisterClassW(CLASS, instance) };
            return Err(error);
        }
        let overlay = Self {
            window,
            control,
            deadline: None,
        };
        // Layering plus WS_EX_TRANSPARENT lets input through to other processes.
        if unsafe { SetLayeredWindowAttributes(window, TRANSPARENT_KEY, 255, LWA_COLORKEY) } == 0 {
            return Err(os_error("Configure the profile notification window"));
        }
        Ok(overlay)
    }

    pub fn show(
        &mut self,
        cursor: POINT,
        style: NotificationStyle,
        message: &str,
        duration_ms: u32,
    ) -> Result<(), String> {
        let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return Err(os_error("Locate the profile notification monitor"));
        }
        if unsafe { MonitorFromWindow(self.window, MONITOR_DEFAULTTONEAREST) } != monitor {
            // Stage the hidden window on the destination monitor before asking for its DPI.
            if unsafe {
                SetWindowPos(
                    self.window,
                    null_mut(),
                    cursor.x,
                    cursor.y,
                    1,
                    1,
                    SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
                )
            } == 0
            {
                return Err(os_error("Move the profile notification to its monitor"));
            }
        }
        let dpi = window_dpi(self.window);
        let title = notification_text(message);
        let dc = unsafe { GetDC(self.window) };
        if dc.is_null() {
            return Err(os_error("Get the profile notification drawing context"));
        }
        let metrics = text_metrics(dc, style, dpi, &title);
        unsafe { ReleaseDC(self.window, dc) };
        let metrics =
            metrics.ok_or_else(|| "Could not measure the profile notification text.".to_owned())?;
        let (left, right, vertical) = padding(style, dpi);
        let width =
            (metrics.right + left + right).min((info.rcWork.right - info.rcWork.left).max(1));
        let height =
            (metrics.bottom + 2 * vertical).min((info.rcWork.bottom - info.rcWork.top).max(1));
        let origin = position(cursor, info.rcWork, width, height, px(OFFSET, dpi));
        unsafe {
            SetWindowLongPtrW(
                self.window,
                GWLP_USERDATA,
                isize::from(style == NotificationStyle::Styled),
            );
            if SetWindowTextW(self.window, title.as_ptr()) == 0 {
                return Err(os_error("Set profile notification text"));
            }
            if SetWindowPos(
                self.window,
                HWND_TOPMOST,
                origin.x,
                origin.y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            ) == 0
            {
                return Err(os_error("Show the profile notification"));
            }
            InvalidateRect(self.window, null(), 0);
            UpdateWindow(self.window);
        }
        self.deadline = Some(Instant::now() + Duration::from_millis(u64::from(duration_ms)));
        if unsafe { SetTimer(self.control, DISMISS_TIMER, duration_ms, None) } == 0 {
            let error = os_error("Schedule profile notification dismissal");
            self.hide();
            return Err(error);
        }
        Ok(())
    }

    pub fn timer_elapsed(&mut self) -> Result<(), String> {
        let Some(deadline) = self.deadline else {
            return Ok(());
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.hide();
        } else {
            // A previous notification may already have queued a timer message.
            let ms = remaining.as_nanos().div_ceil(1_000_000) as u32;
            if unsafe { SetTimer(self.control, DISMISS_TIMER, ms, None) } == 0 {
                let error = os_error("Reschedule profile notification dismissal");
                self.hide();
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.deadline.take().is_some() {
            unsafe {
                KillTimer(self.control, DISMISS_TIMER);
                ShowWindow(self.window, SW_HIDE);
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.hide();
        unsafe {
            DestroyWindow(self.window);
            UnregisterClassW(CLASS, GetModuleHandleW(null()));
        }
    }
}

fn window_dpi(window: HWND) -> u32 {
    match unsafe { GetDpiForWindow(window) } {
        0 => 96,
        dpi => dpi,
    }
}

fn px(logical: i32, dpi: u32) -> i32 {
    (logical * dpi as i32 + 48) / 96
}

fn padding(style: NotificationStyle, dpi: u32) -> (i32, i32, i32) {
    match style {
        NotificationStyle::Minimal => (px(6, dpi), px(6, dpi), px(3, dpi)),
        NotificationStyle::Styled => (px(18, dpi), px(10, dpi), px(7, dpi)),
    }
}

fn notification_text(message: &str) -> Vec<u16> {
    message
        .encode_utf16()
        .map(|unit| match unit {
            0..=31 | 127..=159 => u16::from(b' '),
            _ => unit,
        })
        .chain([0])
        .collect()
}

fn with_font<T>(dc: HDC, style: NotificationStyle, dpi: u32, use_font: impl FnOnce() -> T) -> T {
    let weight = match style {
        NotificationStyle::Minimal => FW_NORMAL,
        NotificationStyle::Styled => FW_SEMIBOLD,
    };
    unsafe {
        let font = CreateFontW(
            -px(13, dpi),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            ANTIALIASED_QUALITY as u32,
            0,
            w!("Segoe UI"),
        );
        let previous = SelectObject(
            dc,
            if font.is_null() {
                GetStockObject(DEFAULT_GUI_FONT)
            } else {
                font
            },
        );
        let result = use_font();
        SelectObject(dc, previous);
        if !font.is_null() {
            DeleteObject(font);
        }
        result
    }
}

fn text_metrics(dc: HDC, style: NotificationStyle, dpi: u32, title: &[u16]) -> Option<RECT> {
    with_font(dc, style, dpi, || {
        let mut bounds = RECT::default();
        let height = unsafe {
            DrawTextW(
                dc,
                title.as_ptr(),
                -1,
                &mut bounds,
                TEXT_FLAGS | DT_CALCRECT,
            )
        };
        (height > 0).then_some(bounds)
    })
}

fn position(cursor: POINT, work: RECT, width: i32, height: i32, gap: i32) -> POINT {
    fn axis(cursor: i32, start: i32, end: i32, size: i32, gap: i32) -> i32 {
        let limit = (end - size).max(start);
        let forward = cursor + gap;
        let backward = cursor - gap - size;
        let edge = if forward > limit && backward >= start {
            backward
        } else {
            forward
        };
        edge.clamp(start, limit)
    }
    POINT {
        x: axis(cursor.x, work.left, work.right, width, gap),
        y: axis(cursor.y, work.top, work.bottom, height, gap),
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_PAINT => {
            paint(window);
            0
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn paint(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    let mut bounds = RECT::default();
    let dpi = window_dpi(window);
    unsafe {
        let dc = BeginPaint(window, &mut paint);
        if !dc.is_null() && GetClientRect(window, &mut bounds) != 0 {
            let style = if GetWindowLongPtrW(window, GWLP_USERDATA) == 0 {
                NotificationStyle::Minimal
            } else {
                NotificationStyle::Styled
            };
            let brush = GetStockObject(DC_BRUSH);
            match style {
                NotificationStyle::Minimal => {
                    SetDCBrushColor(dc, MINIMAL_BACKGROUND);
                    FillRect(dc, &bounds, brush);
                    SetTextColor(dc, WHITE);
                }
                NotificationStyle::Styled => {
                    SetDCBrushColor(dc, TRANSPARENT_KEY);
                    FillRect(dc, &bounds, brush);
                    let old_brush = SelectObject(dc, brush);
                    let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
                    SetDCBrushColor(dc, BACKGROUND);
                    SetDCPenColor(dc, BORDER);
                    let diameter = px(10, dpi);
                    RoundRect(dc, 0, 0, bounds.right, bounds.bottom, diameter, diameter);
                    SelectObject(dc, old_pen);
                    SelectObject(dc, old_brush);

                    let accent_height = px(13, dpi);
                    let top = (bounds.bottom - accent_height) / 2;
                    SetDCBrushColor(dc, ACCENT);
                    FillRect(
                        dc,
                        &RECT {
                            left: px(8, dpi),
                            top,
                            right: px(10, dpi),
                            bottom: top + accent_height,
                        },
                        brush,
                    );
                    SetTextColor(dc, TEXT);
                }
            }
            SetBkMode(dc, TRANSPARENT as i32);
            let mut title = vec![0u16; GetWindowTextLengthW(window) as usize + 1];
            let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            let (left, right, _) = padding(style, dpi);
            bounds.left += left;
            bounds.right -= right;
            with_font(dc, style, dpi, || {
                DrawTextW(
                    dc,
                    title.as_ptr(),
                    length,
                    &mut bounds,
                    TEXT_FLAGS | DT_VCENTER | DT_END_ELLIPSIS,
                );
            });
        }
        EndPaint(window, &paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_positions_use_the_target_work_area_and_dpi() {
        let left_monitor = RECT {
            left: -1600,
            top: -200,
            right: 0,
            bottom: 680,
        };
        let dpi = 144;
        let width = px(88, dpi);
        let height = px(31, dpi);
        let gap = px(OFFSET, dpi);
        assert_eq!((width, height, gap), (132, 47, 24));

        for (x, y, expected) in [
            (-500, -100, (-476, -76)),
            (-2, 674, (-158, 603)),
            (-1550, 692, (-1526, 621)), // Cursor over a bottom taskbar.
            (-1601, -230, (-1577, -200)),
        ] {
            let placed = position(POINT { x, y }, left_monitor, width, height, gap);
            assert_eq!((placed.x, placed.y), expected);
        }
    }

    #[test]
    fn gdi_measures_custom_text_for_both_styles_and_dpi_values() {
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        assert!(!dc.is_null());
        let compact = notification_text("sm809 p1");
        let custom = notification_text("Café & office — profile one");
        let sizes = [NotificationStyle::Minimal, NotificationStyle::Styled].map(|style| {
            [96, 144].map(|dpi| {
                let short = text_metrics(dc, style, dpi, &compact).unwrap();
                let long = text_metrics(dc, style, dpi, &custom).unwrap();
                (short.right, long.right, long.bottom, padding(style, dpi))
            })
        });
        unsafe { DeleteDC(dc) };
        for [normal, scaled] in sizes {
            assert!(normal.1 > normal.0);
            assert!(scaled.1 > normal.1 && scaled.2 > normal.2);
        }
        assert_eq!(sizes[0][0].3, (6, 6, 3));
        assert_eq!(sizes[0][1].3, (9, 9, 5));
        assert_eq!(&notification_text("a\0b\nc"), &[97, 32, 98, 32, 99, 0]);
    }
}
