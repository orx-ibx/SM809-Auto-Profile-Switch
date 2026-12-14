use crate::{
    config::{Hotkey, NotificationStyle, Profile, Settings},
    engine::{AppState, Level},
    hid::{interface_guid, os_error, target_path},
    osd::{self, Overlay},
    policy::Context,
    protocol::Operation,
};
use std::{
    cell::{Cell, RefCell},
    ffi::{OsStr, OsString},
    mem::{offset_of, size_of},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    rc::{Rc, Weak},
    sync::Arc,
    thread::{self, JoinHandle},
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Controls::Dialogs::*,
            Input::KeyboardAndMouse::{
                GetKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
                RegisterHotKey, UnregisterHotKey, VK_CONTROL, VK_ESCAPE, VK_F1, VK_F24, VK_LWIN,
                VK_MENU, VK_RWIN, VK_SHIFT, VK_TAB,
            },
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

const CLASS: *const u16 = w!("SM809.AutoProfile.Control.6B5C337A");
const MUTEX: *const u16 = w!("Global\\SM809.AutoProfile.6B5C337A");
const STARTUP_KEY: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const STARTUP_NAME: *const u16 = w!("SM809 Auto-Profile Switch");
const TRAY_CALLBACK: u32 = WM_APP + 101;
const SHOW_EXISTING: u32 = WM_APP + 102;
const HOTKEY_ID: i32 = 1;
const TRAY_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;

thread_local! {
    static CONTROL: RefCell<Weak<Native>> = const { RefCell::new(Weak::new()) };
}

pub struct Instance(HANDLE);

#[derive(Clone, Default)]
pub enum ShortcutCapture {
    #[default]
    Idle,
    Listening(Option<&'static str>),
    Recorded(String),
}

impl Instance {
    pub fn acquire() -> Result<Option<Self>, String> {
        unsafe {
            let handle = CreateMutexW(null(), 0, MUTEX);
            let status = GetLastError();
            if handle.is_null() && status != ERROR_ACCESS_DENIED {
                return Err(os_error("Create the application instance mutex"));
            }
            if status == ERROR_ALREADY_EXISTS || status == ERROR_ACCESS_DENIED {
                if !handle.is_null() {
                    CloseHandle(handle);
                }
                // Only a competing launch waits, while the first instance creates its window.
                for _ in 0..100 {
                    let window = FindWindowW(CLASS, null());
                    if !window.is_null() {
                        let mut process = 0;
                        GetWindowThreadProcessId(window, &mut process);
                        AllowSetForegroundWindow(process);
                        if PostMessageW(window, SHOW_EXISTING, 0, 0) != 0 {
                            return Ok(None);
                        }
                        if GetLastError() != ERROR_ACCESS_DENIED {
                            return Err(os_error("Show the existing SM809 window"));
                        }
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                return Err("Another SM809 instance owns the device. Its window is unavailable in this session.".into());
            }
            Ok(Some(Self(handle)))
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub struct Native {
    pub app: Arc<AppState>,
    executable: PathBuf,
    worker: RefCell<Option<JoinHandle<()>>>,
    gui: Cell<HWND>,
    control: Cell<HWND>,
    hid_notification: Cell<HDEVNOTIFY>,
    hooks: Cell<[HWINEVENTHOOK; 2]>,
    tray_version4: Cell<bool>,
    tray_installed: Cell<bool>,
    tray_restart: u32,
    minimize_gesture: Cell<bool>,
    show_requested: Cell<bool>,
    exiting: Cell<bool>,
    registered_hotkey: Cell<bool>,
    shortcut_capture: RefCell<ShortcutCapture>,
    overlay: RefCell<Option<Overlay>>,
    foreground: RefCell<Option<Context>>,
    startup_status: RefCell<String>,
}

impl Native {
    pub fn new(
        app: Arc<AppState>,
        worker: JoinHandle<()>,
        executable: PathBuf,
    ) -> Result<Rc<Self>, String> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(control_proc),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            app.stop();
            let _ = worker.join();
            return Err(os_error("Register the SM809 control window class"));
        }
        let tray_restart = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let native = Rc::new(Self {
            app,
            executable,
            worker: RefCell::new(Some(worker)),
            gui: Cell::new(null_mut()),
            control: Cell::new(null_mut()),
            hid_notification: Cell::new(null_mut()),
            hooks: Cell::new([null_mut(); 2]),
            tray_version4: Cell::new(false),
            tray_installed: Cell::new(false),
            tray_restart,
            minimize_gesture: Cell::new(false),
            show_requested: Cell::new(false),
            exiting: Cell::new(false),
            registered_hotkey: Cell::new(false),
            shortcut_capture: RefCell::default(),
            overlay: RefCell::default(),
            foreground: RefCell::new(None),
            startup_status: RefCell::new(String::new()),
        });
        CONTROL.with(|control| *control.borrow_mut() = Rc::downgrade(&native));
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                w!("SM809 control"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if window.is_null() {
            return Err(os_error("Create the SM809 control window"));
        }
        native.control.set(window);
        native.app.attach_control(window as isize);
        // The only cross-integrity command this app accepts is opening its UI.
        if unsafe { ChangeWindowMessageFilterEx(window, SHOW_EXISTING, MSGFLT_ALLOW, null_mut()) }
            == 0
        {
            native
                .app
                .log(Level::Warn, os_error("Allow second-instance activation"));
        }
        native.add_tray();

        let filter = DEV_BROADCAST_DEVICEINTERFACE_W {
            dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
            dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE,
            dbcc_classguid: interface_guid(),
            ..Default::default()
        };
        let notification = unsafe {
            RegisterDeviceNotificationW(
                window,
                (&filter as *const DEV_BROADCAST_DEVICEINTERFACE_W).cast(),
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        };
        native.hid_notification.set(notification);
        if notification.is_null() {
            native.app.log(
                Level::Error,
                os_error("Register HID connection notifications"),
            );
        }
        native.hooks.set(
            [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_NAMECHANGE].map(|event| {
                let hook = unsafe {
                    SetWinEventHook(
                        event,
                        event,
                        null_mut(),
                        Some(win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if hook.is_null() {
                    native.app.log(
                        Level::Error,
                        os_error(&format!("Register WinEvent {event:#x}")),
                    );
                }
                hook
            }),
        );

        native.capture_foreground(unsafe { GetForegroundWindow() });
        let snapshot = native.app.snapshot();
        native.register_hotkey(&snapshot.settings.hotkey);
        if snapshot.settings_issue.is_none() {
            native.update_startup(snapshot.settings.start_with_windows, false);
        }
        native.app.read();
        Ok(native)
    }

    pub fn wait_for_show(&self) -> Result<bool, String> {
        let mut message = MSG::default();
        while self.tray_installed.get() && !self.show_requested.get() && !self.exiting.get() {
            match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
                -1 => return Err(os_error("Read the Windows message queue")),
                0 => return Ok(false),
                _ => unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                },
            }
        }
        Ok(!self.exiting.get())
    }

    pub fn attach(&self, gui: HWND, ctx: eframe::egui::Context) -> Result<(), String> {
        if unsafe { SetWindowSubclass(gui, Some(gui_proc), 1, 0) } == 0 {
            return Err(os_error("Subclass the SM809 window"));
        }
        self.gui.set(gui);
        self.app.attach(gui as isize, ctx);
        if self.show_requested.get() {
            self.app.read();
        }
        Ok(())
    }

    fn visible(&self) -> bool {
        let gui = self.gui.get();
        !gui.is_null() && unsafe { IsWindowVisible(gui) != 0 && IsIconic(gui) == 0 }
    }

    fn icon_data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.control.get(),
            uID: TRAY_ID,
            ..Default::default()
        };
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = TRAY_CALLBACK;
        data.hIcon = unsafe { LoadIconW(GetModuleHandleW(null()), 101usize as *const u16) };
        if data.hIcon.is_null() {
            data.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
        }
        for (output, value) in data
            .szTip
            .iter_mut()
            .zip("SM809 Auto-Profile Switch".encode_utf16())
        {
            *output = value;
        }
        data
    }

    fn add_tray(&self) {
        let mut data = self.icon_data();
        let installed = unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0;
        self.tray_installed.set(installed);
        self.app.tray_status(installed);
        if installed {
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            self.tray_version4
                .set(unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) } != 0);
        } else {
            self.app.log(
                Level::Error,
                "Windows could not add the notification-area icon.",
            );
        }
    }

    fn register_hotkey(&self, text: &str) {
        let window = self.control.get();
        if self.registered_hotkey.replace(false) {
            unsafe { UnregisterHotKey(window, HOTKEY_ID) };
        }
        let Ok(Some(hotkey)) = Hotkey::parse(text) else {
            self.app.hotkey_status(false, "Shortcut disabled".into());
            return;
        };
        let registered = unsafe {
            RegisterHotKey(
                window,
                HOTKEY_ID,
                hotkey.modifiers | MOD_NOREPEAT,
                hotkey.key,
            )
        } != 0;
        self.registered_hotkey.set(registered);
        if registered {
            self.app.hotkey_status(true, format!("{text} registered"));
            self.app
                .log(Level::Info, format!("Global shortcut registered · {text}"));
        } else {
            let message = if unsafe { GetLastError() } == ERROR_HOTKEY_ALREADY_REGISTERED {
                format!("{text} is already registered by Windows or another app.")
            } else {
                os_error(&format!("Register shortcut {text}"))
            };
            self.app.hotkey_status(false, message.clone());
            self.app.log(Level::Warn, message);
        }
    }

    pub fn begin_shortcut_capture(&self) {
        *self.shortcut_capture.borrow_mut() = ShortcutCapture::Listening(None);
        self.app.repaint();
    }

    pub fn cancel_shortcut_capture(&self) {
        *self.shortcut_capture.borrow_mut() = ShortcutCapture::Idle;
        self.app.repaint();
    }

    pub fn shortcut_capture(&self) -> ShortcutCapture {
        let mut capture = self.shortcut_capture.borrow_mut();
        if matches!(*capture, ShortcutCapture::Recorded(_)) {
            std::mem::take(&mut *capture)
        } else {
            capture.clone()
        }
    }

    fn recording_shortcut(&self) -> bool {
        matches!(
            *self.shortcut_capture.borrow(),
            ShortcutCapture::Listening(_)
        )
    }

    fn record_shortcut(&self, key: u16, modifiers: u32) {
        if matches!(key, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN) {
            return;
        }
        let capture = match shortcut_text(key, modifiers) {
            Ok(text) => ShortcutCapture::Recorded(text),
            Err(error) => ShortcutCapture::Listening(Some(error)),
        };
        *self.shortcut_capture.borrow_mut() = capture;
        self.app.repaint();
    }

    pub fn apply_settings(&self, settings: Settings) -> Result<(), String> {
        let previous = self.app.snapshot().settings;
        self.app.save_settings(settings.clone())?;
        if previous.show_profile_notifications
            && !settings.show_profile_notifications
            && let Some(overlay) = self.overlay.borrow_mut().as_mut()
        {
            overlay.hide();
        }
        if previous.hotkey != settings.hotkey || !self.registered_hotkey.get() {
            self.register_hotkey(&settings.hotkey);
        }
        if previous.start_with_windows != settings.start_with_windows {
            self.update_startup(settings.start_with_windows, true);
        }
        Ok(())
    }

    pub fn preview_notification(
        &self,
        settings: &Settings,
        profile: Profile,
    ) -> Result<(), String> {
        self.show_notification(
            osd::cursor_position()?,
            settings.notification_style,
            settings.notification_message(profile),
            settings.notification_duration_ms,
        )
    }

    fn show_notification(
        &self,
        cursor: POINT,
        style: NotificationStyle,
        message: &str,
        duration_ms: u32,
    ) -> Result<(), String> {
        let mut overlay = self.overlay.borrow_mut();
        if overlay.is_none() {
            *overlay = Some(Overlay::new(self.control.get(), cursor)?);
        }
        overlay
            .as_mut()
            .unwrap()
            .show(cursor, style, message, duration_ms)
    }

    fn update_startup(&self, enabled: bool, explicit: bool) {
        let result = sync_startup(&self.executable, enabled, explicit);
        let status = match result {
            Ok(()) if enabled => "Starts at Windows sign-in".into(),
            Ok(()) => "Startup registration off".into(),
            Err(error) => {
                self.app.log(Level::Error, error.clone());
                error
            }
        };
        *self.startup_status.borrow_mut() = status;
        self.app.repaint();
    }

    pub fn startup_status(&self) -> String {
        self.startup_status.borrow().clone()
    }

    fn capture_foreground(&self, window: HWND) -> bool {
        if window.is_null() || unsafe { IsWindow(window) } == 0 {
            return false;
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, &mut process) };
        if process == 0 || process == std::process::id() {
            return false;
        }
        let mut class = [0u16; 64];
        unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
        if matches!(
            crate::hid::utf16z(&class).as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow"
        ) {
            // The notification area can briefly gain focus while opening our tray menu.
            return false;
        }
        let title = window_title(window);
        let cached = self.foreground.borrow();
        let executable = if let Some(cached) = cached.as_ref().filter(|cached| {
            (cached.window, cached.process) == (window as isize, process)
                && !cached.executable.is_empty()
        }) {
            cached.executable.clone()
        } else {
            match process_exe(process) {
                Ok(executable) => executable,
                Err(error) => {
                    if cached.as_ref().is_none_or(|cached| {
                        (cached.window, cached.process) != (window as isize, process)
                    }) {
                        self.app.log(
                            Level::Debug,
                            format!("Inspect foreground process {process} · {error}"),
                        );
                    }
                    String::new()
                }
            }
        };
        drop(cached);
        let context = Context {
            window: window as isize,
            process,
            executable,
            title,
        };
        *self.foreground.borrow_mut() = Some(context.clone());
        self.app.foreground(context);
        true
    }

    fn show(&self) {
        self.show_requested.set(true);
        let gui = self.gui.get();
        if gui.is_null() {
            return;
        }
        let was_hidden = unsafe { IsWindowVisible(gui) == 0 };
        unsafe {
            ShowWindow(
                gui,
                if IsIconic(gui) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(gui);
        }
        if was_hidden {
            self.app.read();
        }
        self.app.repaint();
    }

    pub fn hide(&self) {
        let gui = self.gui.get();
        if self.tray_installed.get() && !gui.is_null() {
            unsafe { ShowWindow(gui, SW_HIDE) };
        }
    }

    fn toggle_visible(&self) {
        if self.visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    fn exit(&self) {
        self.exiting.set(true);
        let gui = self.gui.get();
        if gui.is_null() {
            unsafe { PostQuitMessage(0) };
        } else if unsafe { PostMessageW(gui, WM_CLOSE, 0, 0) } == 0 {
            self.app
                .log(Level::Error, os_error("Close the SM809 window"));
        }
    }

    fn tray_menu(&self, mut point: POINT) {
        unsafe {
            let screen = virtual_screen();
            if point.x < screen.left
                || point.x >= screen.right
                || point.y < screen.top
                || point.y >= screen.bottom
            {
                GetCursorPos(&mut point);
            }
            let menu = CreatePopupMenu();
            if menu.is_null() {
                self.app.log(Level::Error, os_error("Create tray menu"));
                return;
            }
            let snapshot = self.app.snapshot();
            let shown = self.visible();
            AppendMenuW(
                menu,
                MF_STRING,
                1,
                if shown {
                    w!("Hide window")
                } else {
                    w!("Show window")
                },
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 2, w!("Select Profile 1"));
            AppendMenuW(menu, MF_STRING, 3, w!("Select Profile 2"));
            AppendMenuW(menu, MF_STRING, 4, w!("Toggle hardware profile"));
            AppendMenuW(menu, MF_STRING, 5, w!("Read hardware profile"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            let flags = MF_STRING
                | if snapshot.settings.automation {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            AppendMenuW(menu, flags, 6, w!("Automatic switching"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 7, w!("Exit"));
            let control = self.control.get();
            SetForegroundWindow(control);
            let choice = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                point.x,
                point.y,
                0,
                control,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(control, WM_NULL, 0, 0);
            match choice {
                1 => self.toggle_visible(),
                2 => self.app.manual(Operation::Select(Profile::One), "Tray"),
                3 => self.app.manual(Operation::Select(Profile::Two), "Tray"),
                4 => self.app.manual(Operation::Toggle, "Tray"),
                5 => self.app.read(),
                6 => {
                    let mut settings = snapshot.settings;
                    settings.automation = !settings.automation;
                    if let Err(error) = self.apply_settings(settings) {
                        error_dialog(self.gui.get(), &error);
                    }
                }
                7 => self.exit(),
                _ => {}
            }
        }
    }

    pub fn export_path(&self) -> Result<Option<PathBuf>, String> {
        let mut name = vec![0; 32768];
        let suggestion: Vec<_> = "sm809-diagnostics.txt".encode_utf16().collect();
        name[..suggestion.len()].copy_from_slice(&suggestion);
        let filter: Vec<_> = "Text documents\0*.txt\0All files\0*.*\0\0"
            .encode_utf16()
            .collect();
        let mut open = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.gui.get(),
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as u32,
            Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST,
            lpstrDefExt: w!("txt"),
            lpstrTitle: w!("Export SM809 diagnostics"),
            ..Default::default()
        };
        if unsafe { GetSaveFileNameW(&mut open) } != 0 {
            let end = name
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(name.len());
            return Ok(Some(OsString::from_wide(&name[..end]).into()));
        }
        let error = unsafe { CommDlgExtendedError() };
        if error != 0 {
            return Err(format!(
                "Open the export dialog failed (common dialog status {error:#X})."
            ));
        }
        Ok(None)
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        self.app.stop();
        self.overlay.get_mut().take();
        unsafe {
            let gui = self.gui.get();
            if !gui.is_null() && IsWindow(gui) != 0 {
                RemoveWindowSubclass(gui, Some(gui_proc), 1);
            }
            for hook in self.hooks.get().into_iter().filter(|hook| !hook.is_null()) {
                UnhookWinEvent(hook);
            }
            let notification = self.hid_notification.get();
            if !notification.is_null() {
                UnregisterDeviceNotification(notification);
            }
            let control = self.control.get();
            if !control.is_null() {
                if self.registered_hotkey.get() {
                    UnregisterHotKey(control, HOTKEY_ID);
                }
                if self.tray_installed.get() {
                    Shell_NotifyIconW(NIM_DELETE, &self.icon_data());
                }
                DestroyWindow(control);
            }
            UnregisterClassW(CLASS, GetModuleHandleW(null()));
        }
        if let Some(worker) = self.worker.get_mut().take() {
            let _ = worker.join();
        }
    }
}

fn active_native() -> Option<Rc<Native>> {
    CONTROL.with(|control| control.borrow().upgrade())
}

fn shortcut_text(key: u16, modifiers: u32) -> Result<String, &'static str> {
    let mut keys = Vec::with_capacity(5);
    for (mask, name) in [
        (MOD_CONTROL, "Ctrl"),
        (MOD_SHIFT, "Shift"),
        (MOD_ALT, "Alt"),
        (MOD_WIN, "Win"),
    ] {
        if modifiers & mask != 0 {
            keys.push(name);
        }
    }
    if keys.is_empty() {
        return Err("Hold Ctrl, Shift, Alt, or Win with another key.");
    }
    let key = match key {
        0x30..=0x39 | 0x41..=0x5A => char::from(key as u8).to_string(),
        VK_ESCAPE => "Escape".into(),
        VK_F1..=VK_F24 => format!("F{}", key - VK_F1 + 1),
        _ => return Err("Use Escape, a letter, a number, or F1–F24."),
    };
    keys.push(&key);
    Ok(keys.join("+"))
}

fn shortcut_modifiers() -> u32 {
    let pressed = |key| unsafe { GetKeyState(i32::from(key)) } < 0;
    (u32::from(pressed(VK_CONTROL)) * MOD_CONTROL)
        | (u32::from(pressed(VK_SHIFT)) * MOD_SHIFT)
        | (u32::from(pressed(VK_MENU)) * MOD_ALT)
        | (u32::from(pressed(VK_LWIN) || pressed(VK_RWIN)) * MOD_WIN)
}

unsafe extern "system" fn control_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(native) = active_native() {
        match message {
            osd::PROFILE_ONE | osd::PROFILE_TWO => {
                let profile = if message == osd::PROFILE_ONE {
                    Profile::One
                } else {
                    Profile::Two
                };
                if !native.exiting.get()
                    && let Some((style, text, duration)) = native.app.notification(profile)
                {
                    let cursor = POINT {
                        x: wparam as i32,
                        y: lparam as i32,
                    };
                    if let Err(error) = native.show_notification(cursor, style, &text, duration) {
                        native.app.log(Level::Warn, error);
                    }
                }
                return 0;
            }
            WM_TIMER if wparam == osd::DISMISS_TIMER => {
                if let Some(overlay) = native.overlay.borrow_mut().as_mut()
                    && let Err(error) = overlay.timer_elapsed()
                {
                    native.app.log(Level::Warn, error);
                }
                return 0;
            }
            SHOW_EXISTING => {
                native.show();
                return 0;
            }
            WM_HOTKEY if wparam == HOTKEY_ID as usize => {
                if native.recording_shortcut()
                    && unsafe { GetForegroundWindow() } == native.gui.get()
                {
                    // Windows delivers the currently registered combination as WM_HOTKEY.
                    native.record_shortcut((lparam >> 16) as u16, u32::from(lparam as u16));
                    return 0;
                }
                native.app.log(Level::Info, "Global shortcut pressed");
                native.app.manual(Operation::Toggle, "Hotkey");
                return 0;
            }
            TRAY_CALLBACK => {
                let notification = lparam as u32 & 0xffff;
                let version4 = native.tray_version4.get();
                if (version4 && matches!(notification, NIN_SELECT | NIN_KEYSELECT))
                    || (!version4 && notification == WM_LBUTTONUP)
                {
                    native.toggle_visible();
                } else if (version4 && notification == WM_CONTEXTMENU)
                    || (!version4 && notification == WM_RBUTTONUP)
                {
                    let mut cursor = POINT::default();
                    if version4 {
                        cursor.x = wparam as i16 as i32;
                        cursor.y = (wparam >> 16) as i16 as i32;
                    } else {
                        unsafe { GetCursorPos(&mut cursor) };
                    }
                    native.tray_menu(cursor);
                }
                return 0;
            }
            WM_DEVICECHANGE
                if lparam != 0
                    && matches!(wparam as u32, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) =>
            {
                let header = unsafe { &*(lparam as *const DEV_BROADCAST_HDR) };
                if header.dbch_devicetype == DBT_DEVTYP_DEVICEINTERFACE {
                    let offset = offset_of!(DEV_BROADCAST_DEVICEINTERFACE_W, dbcc_name);
                    let size = header.dbch_size as usize;
                    if size > offset && size <= 65536 {
                        let name = unsafe {
                            std::slice::from_raw_parts(
                                (lparam as *const u8).add(offset).cast::<u16>(),
                                (size - offset) / 2,
                            )
                        };
                        if target_path(name) {
                            native
                                .app
                                .device_changed(wparam as u32 == DBT_DEVICEARRIVAL);
                        }
                    }
                }
                return 1;
            }
            _ if native.tray_restart != 0 && message == native.tray_restart => {
                native.add_tray();
                return 0;
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn gui_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if let Some(native) = active_native() {
        match message {
            WM_KEYDOWN | WM_SYSKEYDOWN if native.recording_shortcut() => match wparam as u16 {
                VK_TAB => native.cancel_shortcut_capture(),
                key => {
                    if lparam & (1 << 30) == 0 {
                        native.record_shortcut(key, shortcut_modifiers());
                    }
                    return 0;
                }
            },
            WM_KILLFOCUS if native.recording_shortcut() => native.cancel_shortcut_capture(),
            WM_NCLBUTTONDOWN if wparam == HTMINBUTTON as usize => {
                // Windows tracks the caption button and sends SC_MINIMIZE inside that gesture.
                let previous = native.minimize_gesture.replace(true);
                let result = unsafe { DefSubclassProc(window, message, wparam, lparam) };
                native.minimize_gesture.set(previous);
                return result;
            }
            WM_SYSCOMMAND
                if wparam & 0xfff0 == SC_MINIMIZE as usize && native.minimize_gesture.get() =>
            {
                if native.tray_installed.get() && native.app.snapshot().settings.minimize_to_tray {
                    native.hide();
                    return 0;
                }
            }
            WM_CLOSE if !native.exiting.get() => {
                if native.tray_installed.get() && native.app.snapshot().settings.close_to_tray {
                    native.hide();
                    return 0;
                }
            }
            WM_NCDESTROY => {
                unsafe { RemoveWindowSubclass(window, Some(gui_proc), 1) };
            }
            _ => {}
        }
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

unsafe extern "system" fn win_event(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW
        && child == CHILDID_SELF as i32
        && (event == EVENT_SYSTEM_FOREGROUND || window == unsafe { GetForegroundWindow() })
        && let Some(native) = active_native()
    {
        native.capture_foreground(window);
    }
}

fn window_title(window: HWND) -> String {
    let mut title = [0u16; 1024];
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

fn process_exe(process: u32) -> Result<String, String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return Err(os_error("OpenProcess"));
        }
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length);
        let error = (result == 0).then(|| os_error("QueryFullProcessImageNameW"));
        CloseHandle(handle);
        if let Some(error) = error {
            return Err(error);
        }
        let path = PathBuf::from(OsString::from_wide(&path[..length as usize]));
        Ok(path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned())
    }
}

pub fn open_windows() -> Vec<Context> {
    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> i32 {
        if unsafe { IsWindowVisible(window) } == 0 {
            return 1;
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, &mut process) };
        if process == 0 || process == std::process::id() {
            return 1;
        }
        let title = window_title(window);
        if !title.is_empty() {
            let executable = process_exe(process).unwrap_or_default();
            unsafe { &mut *(data as *mut Vec<Context>) }.push(Context {
                window: window as isize,
                process,
                executable,
                title,
            });
        }
        1
    }
    let mut windows: Vec<Context> = Vec::new();
    unsafe { EnumWindows(Some(collect), &mut windows as *mut Vec<Context> as LPARAM) };
    windows.sort_by(|left, right| {
        (&left.executable, &left.title).cmp(&(&right.executable, &right.title))
    });
    windows
        .dedup_by(|left, right| left.executable == right.executable && left.title == right.title);
    windows
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

pub fn error_dialog(window: HWND, text: &str) {
    let text = wide(OsStr::new(text));
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            w!("SM809 Auto-Profile Switch"),
            MB_ICONERROR | MB_OK,
        )
    };
}

fn virtual_screen() -> RECT {
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left,
            top,
            right: left + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: top + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

fn sync_startup(executable: &Path, enabled: bool, explicit: bool) -> Result<(), String> {
    let mut command = OsString::from("\"");
    command.push(executable);
    command.push("\"");
    let command = wide(&command);
    let mut old = vec![0u16; 32768];
    let mut size = (old.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            STARTUP_KEY,
            STARTUP_NAME,
            RRF_RT_REG_SZ,
            null_mut(),
            old.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let same = status == ERROR_SUCCESS && old.get(..size as usize / 2) == Some(&command);
    let status = if enabled && !same {
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                STARTUP_KEY,
                STARTUP_NAME,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else if !enabled && (same || explicit) {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, STARTUP_KEY, STARTUP_NAME) }
    } else {
        ERROR_SUCCESS
    };
    if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(format!(
            "Update Windows sign-in registration: {}",
            std::io::Error::from_raw_os_error(status as i32)
        ))
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn recorded_virtual_keys_round_trip_to_the_windows_registration() {
        for (key, modifiers, expected) in [
            (0x4F, MOD_CONTROL | MOD_SHIFT, "Ctrl+Shift+O"),
            (VK_F24, MOD_ALT | MOD_WIN, "Alt+Win+F24"),
            (0x39, MOD_CONTROL, "Ctrl+9"),
            (VK_ESCAPE, MOD_SHIFT, "Shift+Escape"),
            (VK_ESCAPE, MOD_CONTROL, "Ctrl+Escape"),
            (VK_ESCAPE, MOD_ALT, "Alt+Escape"),
        ] {
            let text = shortcut_text(key, modifiers).unwrap();
            assert_eq!(text, expected);
            assert_eq!(
                Hotkey::parse(&text).unwrap(),
                Some(Hotkey {
                    key: u32::from(key),
                    modifiers
                })
            );
        }
        assert!(shortcut_text(0x4F, 0).is_err());
        assert!(shortcut_text(VK_ESCAPE, 0).is_err());
    }
}
