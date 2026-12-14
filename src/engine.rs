use crate::{
    config::{NotificationStyle, Profile, Settings},
    hid::{Device, Discovery},
    osd,
    policy::{Context, Pending, Policy},
    protocol::{self, Operation},
};
use eframe::egui;
use std::{
    collections::VecDeque,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::Instant,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

const LOG_CAPACITY: usize = 600;

#[derive(Clone, Copy)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Clone)]
pub struct Log {
    time: String,
    pub level: Level,
    pub message: String,
}

impl Log {
    pub fn line(&self) -> String {
        format!("{}  {:5}  {}", self.time, self.level.label(), self.message)
    }

    pub fn time(&self) -> &str {
        &self.time
    }
}

fn local_time() -> String {
    let mut time = Default::default();
    unsafe { GetLocalTime(&mut time) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeviceStatus {
    Searching,
    Connected,
    Absent,
    Error(String),
}

#[derive(Clone)]
pub struct Observation {
    pub profile: Profile,
    pub at: String,
}

#[derive(Clone)]
pub struct Snapshot {
    pub settings: Settings,
    pub settings_issue: Option<String>,
    pub context: Option<Context>,
    pub matched: bool,
    pub manual: bool,
    pub pending: bool,
    pub device: DeviceStatus,
    pub last_read: Option<Observation>,
    pub confirmed: bool,
    pub hotkey_status: String,
    pub hotkey_active: bool,
    pub tray_available: bool,
    pub transactions: u64,
}

struct Model {
    policy: Policy,
    snapshot: Snapshot,
    logs: VecDeque<Log>,
    window: isize,
    control_window: isize,
    gui: Option<egui::Context>,
    stopping: bool,
}

enum Command {
    Wake,
    Read,
    Manual(Operation, &'static str),
    DeviceChanged(bool),
    Quit,
}

pub struct AppState {
    pub path: PathBuf,
    model: Mutex<Model>,
    sender: Sender<Command>,
}

impl AppState {
    pub fn start(
        path: PathBuf,
        settings: Settings,
        issue: Option<String>,
    ) -> io::Result<(Arc<Self>, JoinHandle<()>)> {
        let (sender, receiver) = mpsc::channel();
        let app = Arc::new(Self {
            path,
            sender,
            model: Mutex::new(Model {
                policy: Policy::default(),
                snapshot: Snapshot {
                    settings,
                    settings_issue: issue.clone(),
                    context: None,
                    matched: false,
                    manual: false,
                    pending: false,
                    device: DeviceStatus::Searching,
                    last_read: None,
                    confirmed: false,
                    hotkey_status: "Registering".into(),
                    hotkey_active: false,
                    tray_available: false,
                    transactions: 0,
                },
                logs: VecDeque::with_capacity(LOG_CAPACITY),
                window: 0,
                control_window: 0,
                gui: None,
                stopping: false,
            }),
        });
        app.log(
            Level::Info,
            format!("SM809 Auto-Profile Switch {}", env!("CARGO_PKG_VERSION")),
        );
        if let Some(issue) = issue {
            app.log(Level::Warn, issue);
        }
        let worker = Arc::clone(&app);
        let handle = thread::Builder::new()
            .name("SM809 HID".into())
            .spawn(move || worker.run(receiver))?;
        Ok((app, handle))
    }

    fn model(&self) -> MutexGuard<'_, Model> {
        self.model
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn attach(&self, window: isize, gui: egui::Context) {
        let mut model = self.model();
        model.window = window;
        model.gui = Some(gui);
    }

    pub fn attach_control(&self, window: isize) {
        self.model().control_window = window;
    }

    pub fn notification(&self, profile: Profile) -> Option<(NotificationStyle, String, u32)> {
        let model = self.model();
        let settings = &model.snapshot.settings;
        (settings.show_profile_notifications && !model.stopping).then(|| {
            (
                settings.notification_style,
                settings.notification_message(profile).to_owned(),
                settings.notification_duration_ms,
            )
        })
    }

    pub fn repaint(&self) {
        let model = self.model();
        let window = model.window as windows_sys::Win32::Foundation::HWND;
        if !window.is_null()
            && unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(window) != 0
                    && windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(window) == 0
            }
        {
            let gui = model.gui.clone();
            drop(model);
            if let Some(gui) = gui {
                gui.request_repaint();
            }
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let model = self.model();
        let mut result = model.snapshot.clone();
        result.context = model.policy.context.clone();
        result.matched = model.policy.matched;
        result.manual = model.policy.manual;
        result.pending = model.policy.pending.is_some();
        result
    }

    pub fn logs(&self) -> Vec<Log> {
        self.model().logs.iter().cloned().collect()
    }

    pub fn clear_log(&self) {
        self.model().logs.clear();
        self.repaint();
    }

    pub fn log(&self, level: Level, message: impl Into<String>) {
        let mut model = self.model();
        if matches!(level, Level::Debug) && !model.snapshot.settings.verbose {
            return;
        }
        if model.logs.len() == LOG_CAPACITY {
            model.logs.pop_front();
        }
        model.logs.push_back(Log {
            time: local_time(),
            level,
            message: message.into(),
        });
        drop(model);
        self.repaint();
    }

    pub fn hotkey_status(&self, active: bool, text: String) {
        let mut model = self.model();
        model.snapshot.hotkey_active = active;
        model.snapshot.hotkey_status = text;
        drop(model);
        self.repaint();
    }

    pub fn tray_status(&self, available: bool) {
        self.model().snapshot.tray_available = available;
        self.repaint();
    }

    pub fn save_settings(&self, settings: Settings) -> Result<(), String> {
        let before = self.model().snapshot.settings.clone();
        let had_issue = self.model().snapshot.settings_issue.is_some();
        if before == settings && !had_issue {
            return Ok(());
        }
        if let Err(error) = settings.save(&self.path) {
            self.model().snapshot.settings_issue = Some(error.clone());
            self.log(Level::Error, error.clone());
            return Err(error);
        }
        let mut model = self.model();
        let reevaluate = model.policy.settings(&before, &settings, Instant::now());
        model.snapshot.settings = settings;
        model.snapshot.settings_issue = None;
        drop(model);
        self.log(Level::Info, "Settings saved");
        if reevaluate {
            let _ = self.sender.send(Command::Wake);
        }
        Ok(())
    }

    pub fn foreground(&self, context: Context) {
        let mut model = self.model();
        if model.policy.context.as_ref() == Some(&context) {
            return;
        }
        let settings = model.snapshot.settings.clone();
        let reevaluate = model.policy.focus(context, &settings, Instant::now());
        let message = reevaluate.then(|| {
            let context = model.policy.context.as_ref().unwrap();
            let reason = settings
                .rules
                .iter()
                .find(|rule| rule.matches(&context.executable, &context.title))
                .map_or("default profile", |rule| rule.label());
            let executable = if context.executable.is_empty() {
                "(executable unavailable)"
            } else {
                &context.executable
            };
            format!(
                "Foreground {executable} · {} · {reason} → {}",
                context.title,
                model.policy.target(&settings).label()
            )
        });
        drop(model);
        if let Some(message) = message {
            self.log(Level::Debug, message);
            let _ = self.sender.send(Command::Wake);
        }
        self.repaint();
    }

    pub fn read(&self) {
        let _ = self.sender.send(Command::Read);
    }

    pub fn manual(&self, operation: Operation, origin: &'static str) {
        self.model().policy.manual();
        let _ = self.sender.send(Command::Manual(operation, origin));
        self.repaint();
    }

    pub fn device_changed(&self, arrival: bool) {
        if !arrival {
            let mut model = self.model();
            model.snapshot.confirmed = false;
            model.policy.cancel();
        }
        let _ = self.sender.send(Command::DeviceChanged(arrival));
    }

    pub fn stop(&self) {
        let mut model = self.model();
        model.stopping = true;
        model.policy.cancel();
        let _ = self.sender.send(Command::Quit);
    }

    fn run(&self, receiver: Receiver<Command>) {
        let mut device = None;
        loop {
            // Always handle queued commands before an expired debounce.
            let command = receiver.try_recv().ok();
            let command = if command.is_some() {
                command
            } else {
                let deadline = self.model().policy.pending.map(|pending| pending.due);
                match deadline {
                    Some(deadline) => match receiver
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    {
                        Ok(command) => Some(command),
                        Err(RecvTimeoutError::Timeout) => {
                            let pending = self.model().policy.take_due(Instant::now());
                            if let Some(pending) = pending {
                                self.operate(
                                    &mut device,
                                    Operation::Select(pending.target),
                                    Some(pending),
                                    "Automatic",
                                );
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                    None => receiver.recv().ok(),
                }
            };
            if self.model().stopping {
                break;
            }
            match command {
                Some(Command::Wake) => {}
                Some(Command::Read) => self.operate(&mut device, Operation::Read, None, "Refresh"),
                Some(Command::Manual(operation, origin)) => {
                    self.operate(&mut device, operation, None, origin)
                }
                Some(Command::DeviceChanged(false)) => {
                    device = None;
                    self.set_device(DeviceStatus::Absent);
                }
                Some(Command::DeviceChanged(true)) => {
                    device = None;
                    self.log(Level::Info, "SM809 HID arrival notification received");
                    self.operate(&mut device, Operation::Read, None, "Reconnect");
                    let mut model = self.model();
                    if model.snapshot.device == DeviceStatus::Connected {
                        let settings = model.snapshot.settings.clone();
                        model.policy.schedule(&settings, Instant::now());
                    }
                }
                Some(Command::Quit) | None => break,
            }
        }
    }

    fn set_device(&self, device: DeviceStatus) {
        let mut model = self.model();
        model.snapshot.confirmed = false;
        let previous = std::mem::replace(&mut model.snapshot.device, device.clone());
        drop(model);
        if previous != device {
            match device {
                DeviceStatus::Searching => {}
                DeviceStatus::Connected => self.log(
                    Level::Info,
                    "SM809 profile readback available (04D9:A09F · MI_02)",
                ),
                DeviceStatus::Absent => {
                    self.log(Level::Info, "SM809 configuration interface absent")
                }
                DeviceStatus::Error(error) => self.log(Level::Error, error),
            }
        }
        self.repaint();
    }

    fn operate(
        &self,
        device: &mut Option<Device>,
        operation: Operation,
        pending: Option<Pending>,
        origin: &str,
    ) {
        let current = || {
            let model = self.model();
            !model.stopping && pending.is_none_or(|pending| model.policy.is_current(pending))
        };
        if !current() {
            return;
        }
        if device.is_none() {
            match Device::discover() {
                Ok(Discovery::Found(found)) => *device = Some(found),
                Ok(Discovery::Absent) => {
                    self.set_device(DeviceStatus::Absent);
                    return;
                }
                Err(error) => {
                    self.set_device(DeviceStatus::Error(error));
                    return;
                }
            }
        }
        if !current() {
            return;
        }
        self.model().snapshot.transactions += 1;
        self.log(Level::Debug, format!("{origin} · HID {operation:?}"));
        let result = protocol::transaction(device.as_mut().unwrap(), operation, current);
        match result {
            Ok(Some(result)) => {
                let mut model = self.model();
                let notification_error = if result.changed
                    && model.snapshot.settings.show_profile_notifications
                    && model.control_window != 0
                    && !model.stopping
                {
                    osd::post_verified_switch(model.control_window as _, result.profile).err()
                } else {
                    None
                };
                let was_connected = model.snapshot.device == DeviceStatus::Connected;
                model.snapshot.device = DeviceStatus::Connected;
                model.snapshot.last_read = Some(Observation {
                    profile: result.profile,
                    at: local_time(),
                });
                model.snapshot.confirmed = true;
                drop(model);
                if let Some(error) = notification_error {
                    self.log(Level::Warn, error);
                }
                if !was_connected {
                    self.log(Level::Info, "SM809 connected (04D9:A09F · MI_02)");
                }
                if result.changed {
                    self.log(
                        Level::Info,
                        format!(
                            "{origin} · {} → {} verified",
                            result.before.label(),
                            result.profile.label()
                        ),
                    );
                } else if matches!(operation, Operation::Read) {
                    self.log(
                        Level::Debug,
                        format!("{origin} · {} read from device", result.profile.label()),
                    );
                } else {
                    self.log(
                        Level::Debug,
                        format!(
                            "{origin} · {} already active, select skipped",
                            result.profile.label()
                        ),
                    );
                }
            }
            Ok(None) => self.log(
                Level::Debug,
                "Discarded stale switch before sending a select report",
            ),
            Err(error) => {
                *device = None;
                self.set_device(DeviceStatus::Error(format!("{origin} · {error}")));
            }
        }
        self.repaint();
    }
}
