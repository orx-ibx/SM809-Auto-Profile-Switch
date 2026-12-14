mod widgets;

use crate::{
    config::{
        MAX_NOTIFICATION_MS, MIN_NOTIFICATION_MS, NotificationStyle, Profile, Rule, Settings,
    },
    engine::{DeviceStatus, Level, Snapshot},
    native::{Native, ShortcutCapture, open_windows},
    policy::Context,
    protocol::Operation,
};
use eframe::egui::{self, Align, Color32, Frame, Layout, Margin, Sense, Ui, Vec2, vec2};
use std::rc::Rc;
use widgets::*;

const PROFILES: [(Profile, &str); 2] = [(Profile::One, "Profile 1"), (Profile::Two, "Profile 2")];
const NOTIFICATION_STYLES: [(NotificationStyle, &str); 2] = [
    (NotificationStyle::Minimal, "Minimal"),
    (NotificationStyle::Styled, "Styled"),
];

#[derive(Clone, Copy, Eq, PartialEq)]
enum Tab {
    General,
    Rules,
    Settings,
    Debug,
}

impl Tab {
    fn navigation(self) -> (&'static str, Icon) {
        match self {
            Self::General => ("General", Icon::Overview),
            Self::Rules => ("App rules", Icon::Rules),
            Self::Settings => ("Settings", Icon::Settings),
            Self::Debug => ("Debug", Icon::Debug),
        }
    }
}

struct RuleEdit {
    index: Option<usize>,
    rule: Rule,
    error: Option<String>,
    windows: Option<Vec<Context>>,
    include_title: bool,
}

pub struct Switcher {
    control: Rc<Native>,
    tab: Tab,
    preferences: Option<Settings>,
    rule: Option<RuleEdit>,
    notice: Option<(String, Color32)>,
    icon: egui::TextureHandle,
}

impl Switcher {
    pub fn new(ctx: &egui::Context, control: Rc<Native>) -> Self {
        setup_style(ctx);
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [64, 64],
            include_bytes!("../assets/sm809.rgba"),
        );
        let icon = ctx.load_texture("sm809-app-icon", image, egui::TextureOptions::LINEAR);
        Self {
            control,
            tab: Tab::General,
            preferences: None,
            rule: None,
            notice: None,
            icon,
        }
    }

    fn apply(&mut self, settings: Settings) -> bool {
        match self.control.apply_settings(settings) {
            Ok(()) => {
                self.notice = None;
                true
            }
            Err(error) => {
                self.notice = Some((error, RED));
                false
            }
        }
    }

    fn rail(&mut self, ui: &mut Ui, state: &Snapshot, compact: bool) {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((self.icon.id(), Vec2::splat(30.0))));
            if !compact {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(heading("SM809", 15.0));
                    ui.label(small("Profile switch").size(11.0));
                });
            }
        });
        ui.add_space(22.0);
        for tab in [Tab::General, Tab::Rules, Tab::Settings, Tab::Debug] {
            let (label, icon) = tab.navigation();
            if nav(ui, label, icon, self.tab == tab, compact).clicked() && self.tab != tab {
                self.control.cancel_shortcut_capture();
                self.tab = tab;
                self.notice = None;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if state.tray_available {
                if nav(ui, "Hide to tray", Icon::Tray, false, compact).clicked() {
                    self.control.hide();
                }
            } else {
                ui.label(small("Tray unavailable").color(AMBER));
            }
        });
    }

    fn general(&mut self, ui: &mut Ui, state: &Snapshot) {
        page_title(ui, "General");
        let (status, tint) = match &state.device {
            DeviceStatus::Searching => ("Connecting", AMBER),
            DeviceStatus::Connected => ("Connected", GREEN),
            DeviceStatus::Absent => ("Disconnected", MUTED),
            DeviceStatus::Error(_) => ("Connection issue", RED),
        };
        well()
            .inner_margin(Margin::symmetric(15, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(heading("Solakaka SM809", 14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(heading(status, 11.5).color(tint));
                        let (rect, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 2.9, tint);
                    });
                });
                ui.add_space(5.0);
                rule(ui);
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    let label = if state.confirmed || state.last_read.is_none() {
                        "Hardware profile"
                    } else {
                        "Last known profile"
                    };
                    ui.label(heading(label, 12.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(read) = &state.last_read {
                            let time = read.at.get(11..19).unwrap_or(&read.at);
                            ui.label(mono(time)).on_hover_text(&read.at);
                            ui.label(small("Read at"));
                        } else {
                            ui.label(small("Awaiting readback"));
                        }
                    });
                });
                let profile_control = |ui: &mut Ui| {
                    let selected = state.last_read.as_ref().map(|read| read.profile);
                    if let Some(profile) = segments(ui, &PROFILES, selected, 88.0, 26.0) {
                        self.control
                            .app
                            .manual(Operation::Select(profile), "Window");
                    }
                };
                let actions = |ui: &mut Ui| {
                    if ui.add(button("Toggle", false)).clicked() {
                        self.control.app.manual(Operation::Toggle, "Window");
                    }
                    if ui.add(button("Read profile", false)).clicked() {
                        self.control.app.read();
                    }
                };
                if ui.available_width() >= 356.0 {
                    ui.horizontal(|ui| {
                        profile_control(ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(156.0, 28.0),
                                Layout::left_to_right(Align::Center),
                                actions,
                            );
                        });
                    });
                } else {
                    ui.horizontal(profile_control);
                    ui.horizontal(actions);
                }
                if let DeviceStatus::Error(error) = &state.device {
                    ui.label(small(error).color(AMBER));
                }
            });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(heading("Automatic switching", 15.0));
                ui.label(small(if state.pending {
                    "Switch queued"
                } else if state.settings.automation {
                    "Follows the focused window"
                } else {
                    "Manual profile selection"
                }));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut enabled = state.settings.automation;
                if toggle(ui, &mut enabled, "Automatic switching").changed() {
                    let mut settings = state.settings.clone();
                    settings.automation = enabled;
                    self.apply(settings);
                }
            });
        });
        ui.add_space(2.0);
        rule(ui);
        let align_right = ui.available_width() >= 351.0;
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(heading("Default profile", 13.0));
                ui.label(small(format!(
                    "Matching rules select {}",
                    state.settings.default_profile.other().label()
                )));
            });
            let choose = |ui: &mut Ui| {
                ui.allocate_ui_with_layout(
                    vec2(160.0, 30.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        segments(
                            ui,
                            &PROFILES,
                            Some(state.settings.default_profile),
                            76.0,
                            24.0,
                        )
                    },
                )
                .inner
            };
            let profile = if align_right {
                ui.with_layout(Layout::right_to_left(Align::Center), choose)
                    .inner
            } else {
                choose(ui)
            };
            if let Some(profile) = profile {
                let mut settings = state.settings.clone();
                settings.default_profile = profile;
                self.apply(settings);
            }
        });

        ui.add_space(11.0);
        rule(ui);
        eyebrow(ui, "FOREGROUND");
        if let Some(context) = &state.context {
            let title = if context.title.is_empty() {
                &context.executable
            } else {
                &context.title
            };
            let title = if title.is_empty() {
                "Untitled window"
            } else {
                title
            };
            ui.add(egui::Label::new(heading(title, 14.0)).truncate())
                .on_hover_text(title);
            let reason = if state.manual {
                "Manual override for this focus session".into()
            } else if state.matched {
                state
                    .settings
                    .rules
                    .iter()
                    .find(|item| item.matches(&context.executable, &context.title))
                    .map_or_else(
                        || "Rule matched".into(),
                        |item| format!("Matched {}", item.label()),
                    )
            } else {
                "Default profile".into()
            };
            ui.horizontal_wrapped(|ui| {
                if !context.executable.is_empty() {
                    ui.label(mono(&context.executable));
                    ui.label(small("·"));
                }
                ui.add(
                    egui::Label::new(small(&reason).color(if state.manual {
                        AMBER
                    } else {
                        MUTED
                    }))
                    .truncate(),
                )
                .on_hover_text(reason);
            });
        } else {
            ui.label(small("Waiting for an application window"));
        }
    }

    fn rules(&mut self, ui: &mut Ui, state: &Snapshot) {
        if self.rule.is_some() {
            self.edit_rule(ui, state);
            return;
        }
        page_title(ui, "Application rules");
        ui.horizontal_wrapped(|ui| {
            if ui.add(button("Add rule", true)).clicked() {
                self.make_rule(false);
            }
            if ui.add(button("Capture window", false)).clicked() {
                self.make_rule(true);
            }
            ui.add(
                egui::Label::new(small(format!(
                    "Matches use {}",
                    state.settings.default_profile.other().label()
                )))
                .extend(),
            );
        });
        ui.add_space(9.0);
        if state.settings.rules.is_empty() {
            well().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(heading("No application rules", 14.0));
                ui.label(small("Match an executable, a window title, or both."));
            });
            return;
        }
        Frame::new()
            .fill(SURFACE)
            .stroke(egui::Stroke::new(1.0, LINE))
            .corner_radius(5)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, condition) in state.settings.rules.iter().enumerate() {
                    if index > 0 {
                        rule(ui);
                    }
                    Frame::new()
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.push_id(index, |ui| {
                                ui.horizontal(|ui| {
                                    let text_width = (ui.available_width() - 105.0).max(40.0);
                                    ui.allocate_ui_with_layout(
                                        vec2(text_width, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(text_width);
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            ui.add(
                                                egui::Label::new(
                                                    heading(condition.label(), 13.5).color(
                                                        if condition.enabled {
                                                            TEXT
                                                        } else {
                                                            MUTED
                                                        },
                                                    ),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(condition.label());
                                            let detail = match (
                                                condition.executable.trim(),
                                                condition.title.trim(),
                                            ) {
                                                ("", title) => format!("Title contains “{title}”"),
                                                (exe, "") => format!("Executable is {exe}"),
                                                (exe, title) => {
                                                    format!("{exe}  ·  Title contains “{title}”")
                                                }
                                            };
                                            ui.add(egui::Label::new(small(&detail)).truncate())
                                                .on_hover_text(detail);
                                        },
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(button("Edit", false)).clicked() {
                                            self.rule = Some(RuleEdit {
                                                index: Some(index),
                                                rule: condition.clone(),
                                                error: None,
                                                windows: None,
                                                include_title: false,
                                            });
                                        }
                                        let mut enabled = condition.enabled;
                                        let label = format!("Enable {}", condition.label());
                                        if toggle(ui, &mut enabled, &label)
                                            .on_hover_text(if enabled {
                                                "Enabled"
                                            } else {
                                                "Disabled"
                                            })
                                            .changed()
                                        {
                                            let mut settings = state.settings.clone();
                                            settings.rules[index].enabled = enabled;
                                            self.apply(settings);
                                        }
                                    });
                                });
                            });
                        });
                }
            });
    }

    fn make_rule(&mut self, capture: bool) {
        self.rule = Some(RuleEdit {
            index: None,
            rule: Rule::new(),
            error: None,
            windows: capture.then(open_windows),
            include_title: false,
        });
    }

    fn edit_rule(&mut self, ui: &mut Ui, state: &Snapshot) {
        let edit = self.rule.as_mut().unwrap();
        page_title(
            ui,
            if edit.index.is_some() {
                "Edit application rule"
            } else {
                "New application rule"
            },
        );
        let (mut save, mut cancel, mut delete) = (false, false, false);
        well().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                eyebrow(ui, "MATCH CONDITIONS");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(button("Capture window", false)).clicked() {
                        edit.windows = Some(open_windows());
                    }
                });
            });
            if let Some(windows) = &mut edit.windows {
                let mut chosen = None;
                let mut close_picker = false;
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut edit.include_title, "Include window title");
                    if ui.small_button("Refresh list").clicked() {
                        *windows = open_windows();
                    }
                    close_picker = ui.small_button("Dismiss").clicked();
                });
                egui::ScrollArea::vertical()
                    .id_salt("window-capture")
                    .max_height(116.0)
                    .show(ui, |ui| {
                        if windows.is_empty() {
                            ui.label(small("No titled windows were found."));
                        }
                        for window in windows {
                            let label = format!("{}  ·  {}", window.executable, window.title);
                            if ui
                                .add(
                                    button(&label, false)
                                        .truncate()
                                        .min_size(vec2(ui.available_width(), 24.0)),
                                )
                                .on_hover_text(&window.title)
                                .clicked()
                            {
                                chosen = Some(window.clone());
                            }
                        }
                    });
                if let Some(window) = chosen {
                    edit.rule.executable = window.executable;
                    if edit.include_title || edit.rule.executable.is_empty() {
                        edit.rule.title = window.title;
                    }
                    edit.windows = None;
                } else if close_picker {
                    edit.windows = None;
                }
                rule(ui);
            }
            text_field(ui, "Friendly name", &mut edit.rule.name, "Optional");
            text_field(
                ui,
                "Executable filename",
                &mut edit.rule.executable,
                "javaw.exe",
            );
            text_field(
                ui,
                "Window title contains",
                &mut edit.rule.title,
                "Minecraft",
            );
            ui.label(small(
                "Fill in either condition. When both are set, both must match.",
            ));
            ui.horizontal(|ui| {
                toggle(ui, &mut edit.rule.enabled, "Rule enabled");
                ui.label("Rule enabled");
            });
            if let Some(error) = &edit.error {
                ui.label(small(error).color(RED));
            }
        });
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            save = ui.add(button("Save rule", true)).clicked();
            cancel = ui.add(button("Cancel", false)).clicked();
            if edit.index.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    delete = ui
                        .add(
                            egui::Button::new(heading("Delete rule", 12.5).color(RED))
                                .min_size(vec2(0.0, 28.0)),
                        )
                        .clicked();
                });
            }
        });
        if cancel {
            self.rule = None;
        } else if save || delete {
            let mut settings = state.settings.clone();
            if delete {
                settings.rules.remove(edit.index.unwrap());
            } else if let Err(error) = edit.rule.validate() {
                edit.error = Some(error.into());
                return;
            } else if let Some(index) = edit.index {
                settings.rules[index] = edit.rule.clone();
            } else {
                settings.rules.push(edit.rule.clone());
            }
            if self.apply(settings) {
                self.rule = None;
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui, state: &Snapshot) {
        page_title(ui, "Settings");
        let values = self
            .preferences
            .get_or_insert_with(|| state.settings.clone());
        let capture = self.control.shortcut_capture();
        if let ShortcutCapture::Recorded(text) = &capture {
            values.hotkey.clone_from(text);
        }
        let listening = matches!(capture, ShortcutCapture::Listening(_));

        well().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(heading("Switch delay", 13.0));
                    ui.label(small("Wait after focus changes"));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::DragValue::new(&mut values.debounce_ms)
                            .range(0..=5_000)
                            .speed(10)
                            .suffix(" ms"),
                    )
                    .on_hover_text("Click to enter a delay in milliseconds.");
                });
            });
            rule(ui);
            ui.horizontal(|ui| {
                ui.label(heading("Global profile toggle", 13.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let changed = values.hotkey != state.settings.hotkey;
                    if changed {
                        ui.label(small("Unsaved").color(AMBER));
                    } else if state.hotkey_active {
                        ui.label(small("Registered").color(GREEN));
                    } else if values.hotkey.is_empty() {
                        ui.label(small("Disabled"));
                    }
                });
            });
            let recorder = ui.horizontal_wrapped(|ui| {
                if listening {
                    ui.label(heading("Press a shortcut", 12.5).color(GREEN));
                } else if values.hotkey.is_empty() {
                    ui.label(small("No shortcut assigned"));
                } else {
                    for key in values.hotkey.split('+').map(str::trim) {
                        keycap(ui, key);
                    }
                }
                if ui
                    .add(button(
                        if listening {
                            "Cancel recording"
                        } else {
                            "Record shortcut"
                        },
                        listening,
                    ))
                    .clicked()
                {
                    if listening {
                        self.control.cancel_shortcut_capture();
                    } else {
                        self.control.begin_shortcut_capture();
                    }
                }
                if !listening
                    && !values.hotkey.is_empty()
                    && ui.add(button("Clear", false)).clicked()
                {
                    values.hotkey.clear();
                }
            });
            if listening
                && ui.input(|input| {
                    input.pointer.any_pressed()
                        && input
                            .pointer
                            .interact_pos()
                            .is_some_and(|point| !recorder.response.rect.contains(point))
                })
            {
                self.control.cancel_shortcut_capture();
            }
            match capture {
                ShortcutCapture::Listening(error) => {
                    ui.label(
                        small(error.unwrap_or(
                            "Use a modifier with Escape, a letter, a number, or an F-key.",
                        ))
                        .color(if error.is_some() {
                            AMBER
                        } else {
                            MUTED
                        }),
                    );
                }
                _ if !state.hotkey_active && !state.settings.hotkey.is_empty() => {
                    ui.label(small(&state.hotkey_status).color(AMBER));
                }
                _ => {}
            }
        });

        ui.add_space(3.0);
        eyebrow(ui, "PROFILE NOTIFICATIONS");
        switch_row(
            ui,
            "Show profile switch notifications",
            &mut values.show_profile_notifications,
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Style");
            if let Some(style) = segments(
                ui,
                &NOTIFICATION_STYLES,
                Some(values.notification_style),
                57.0,
                23.0,
            ) {
                values.notification_style = style;
            }
            ui.add_space(8.0);
            let label = ui.label("Duration");
            ui.add(
                egui::DragValue::new(&mut values.notification_duration_ms)
                    .range(MIN_NOTIFICATION_MS..=MAX_NOTIFICATION_MS)
                    .speed(25)
                    .suffix(" ms"),
            )
            .labelled_by(label.id);
        });
        let mut preview = None;
        let mut message_row = |ui: &mut Ui, profile: Profile| {
            let (label, text, action) = match profile {
                Profile::One => (
                    "Profile 1 message",
                    &mut values.notification_message_1,
                    "Preview 1",
                ),
                Profile::Two => (
                    "Profile 2 message",
                    &mut values.notification_message_2,
                    "Preview 2",
                ),
            };
            let label = ui.label(heading(label, 12.0));
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 88.0).max(50.0);
                ui.add_sized(
                    [width, 26.0],
                    egui::TextEdit::singleline(text).hint_text(profile.default_notification()),
                )
                .labelled_by(label.id);
                if ui.add(button(action, false)).clicked() {
                    preview = Some(profile);
                }
            });
        };
        if ui.available_width() >= 380.0 {
            ui.columns(2, |columns| {
                for (column, (profile, _)) in columns.iter_mut().zip(PROFILES) {
                    message_row(column, profile);
                }
            });
        } else {
            for (profile, _) in PROFILES {
                message_row(ui, profile);
            }
        }
        if let Some(profile) = preview
            && let Err(error) = self.control.preview_notification(values, profile)
        {
            self.notice = Some((error, RED));
        }
        ui.add_space(3.0);
        eyebrow(ui, "WINDOW & STARTUP");
        switch_row(
            ui,
            "Title-bar minimize hides to tray",
            &mut values.minimize_to_tray,
        );
        switch_row(ui, "Close hides to tray", &mut values.close_to_tray);
        switch_row(ui, "Start hidden in the tray", &mut values.start_minimized);
        let startup = switch_row(
            ui,
            "Start at Windows sign-in",
            &mut values.start_with_windows,
        );
        let startup_status = self.control.startup_status();
        if !startup_status.is_empty() {
            startup.on_hover_text(&startup_status);
            if startup_status.starts_with("Update Windows") {
                ui.label(small(startup_status).color(AMBER));
            }
        }

        let settings = Settings {
            hotkey: values.hotkey.clone(),
            debounce_ms: values.debounce_ms,
            minimize_to_tray: values.minimize_to_tray,
            close_to_tray: values.close_to_tray,
            start_minimized: values.start_minimized,
            start_with_windows: values.start_with_windows,
            show_profile_notifications: values.show_profile_notifications,
            notification_duration_ms: values.notification_duration_ms,
            notification_style: values.notification_style,
            notification_message_1: values.notification_message_1.clone(),
            notification_message_2: values.notification_message_2.clone(),
            ..state.settings.clone()
        };
        ui.add_space(4.0);
        rule(ui);
        let changed = settings != state.settings;
        let retry = !state.hotkey_active && !state.settings.hotkey.trim().is_empty();
        let apply_label = if !changed && retry {
            "Retry shortcut"
        } else {
            "Apply changes"
        };
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !listening && (changed || retry || state.settings_issue.is_some()),
                    button(apply_label, true),
                )
                .clicked()
                && self.apply(settings)
            {
                self.preferences = None;
            }
            if ui
                .add_enabled(!listening && changed, button("Discard edits", false))
                .clicked()
            {
                self.preferences = None;
            }
        });
        ui.horizontal(|ui| {
            let path = &self.control.app.path;
            let full = path.display().to_string();
            let folder = path
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str());
            let compact = folder.map_or_else(
                || "settings.toml".into(),
                |folder| format!(r"…\{folder}\settings.toml"),
            );
            ui.label(small("Config"));
            let width = (ui.available_width() - 78.0).max(30.0);
            ui.allocate_ui_with_layout(
                vec2(width, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_max_width(width);
                    ui.add(egui::Label::new(mono(compact)).truncate())
                        .on_hover_text(&full);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(button("Copy path", false)).clicked() {
                    ui.ctx().copy_text(full);
                }
            });
        });
    }

    fn debug(&mut self, ui: &mut Ui, state: &Snapshot) {
        page_title(ui, "Debug");
        let logs = self.control.app.logs();
        let all_text = || {
            logs.iter()
                .map(|row| row.line())
                .collect::<Vec<_>>()
                .join("\r\n")
        };
        ui.horizontal_wrapped(|ui| {
            if ui.add(button("Copy log", false)).clicked() {
                ui.ctx().copy_text(all_text());
                self.notice = Some(("Log copied.".into(), GREEN));
            }
            if ui.add(button("Export…", false)).clicked() {
                let result = self.control.export_path().and_then(|path| {
                    path.map(|path| {
                        std::fs::write(&path, all_text())
                            .map_err(|error| format!("Could not export log. {error}"))?;
                        Ok(path)
                    })
                    .transpose()
                });
                match result {
                    Ok(Some(path)) => {
                        self.notice = Some((format!("Exported to {}", path.display()), GREEN))
                    }
                    Err(error) => self.notice = Some((error, RED)),
                    Ok(None) => {}
                }
            }
            if ui.add(button("Clear", false)).clicked() {
                self.control.app.clear_log();
                self.notice = None;
            }
            ui.add(
                egui::Label::new(small(format!(
                    "{} HID {}",
                    state.transactions,
                    if state.transactions == 1 {
                        "transaction"
                    } else {
                        "transactions"
                    },
                )))
                .extend(),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let mut settings = state.settings.clone();
            let verbose = toggle(ui, &mut settings.verbose, "Verbose logging").changed();
            ui.label(small("Verbose"));
            ui.add_space(8.0);
            let scrolling =
                toggle(ui, &mut settings.auto_scroll, "Follow newest entries").changed();
            ui.label(small("Follow log"));
            if verbose || scrolling {
                self.apply(settings);
            }
        });
        ui.add_space(4.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(egui::Stroke::new(1.0, LINE))
            .corner_radius(5)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                Frame::new()
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        columns(
                            ui,
                            |ui| {
                                eyebrow(ui, "TIME");
                            },
                            |ui| {
                                eyebrow(ui, "LEVEL");
                            },
                            |ui| {
                                eyebrow(ui, "EVENT");
                            },
                        );
                    });
                rule(ui);
                if logs.is_empty() {
                    Frame::new()
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| ui.label(small("No diagnostic entries.")));
                    return;
                }
                Frame::new()
                    .inner_margin(Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        let height = (ui.available_height() - 5.0).max(24.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        egui::ScrollArea::vertical()
                            .id_salt("diagnostic-log")
                            .max_height(height)
                            .min_scrolled_height(24.0)
                            .stick_to_bottom(state.settings.auto_scroll)
                            .auto_shrink([false, false])
                            .show_rows(ui, 20.0, logs.len(), |ui, range| {
                                for row in &logs[range] {
                                    let severity = match row.level {
                                        Level::Debug => MUTED,
                                        Level::Info => GREEN,
                                        Level::Warn => AMBER,
                                        Level::Error => RED,
                                    };
                                    columns(
                                        ui,
                                        |ui| {
                                            let time = row.time();
                                            ui.label(mono(time.get(11..23).unwrap_or(time)))
                                                .on_hover_text(time);
                                        },
                                        |ui| {
                                            ui.label(
                                                heading(row.level.label(), 10.5).color(severity),
                                            );
                                        },
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&row.message)
                                                        .size(12.5)
                                                        .color(TEXT),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(&row.message);
                                        },
                                    );
                                }
                            });
                    });
            });
    }
}

impl eframe::App for Switcher {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let state = self.control.app.snapshot();
        let compact = ui.available_width() < 510.0;
        egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(if compact { 49.0 } else { 138.0 })
            .frame(
                Frame::new()
                    .fill(RAIL)
                    .stroke(egui::Stroke::new(1.0, LINE))
                    .inner_margin(Margin::symmetric(8, 10)),
            )
            .show(ui, |ui| self.rail(ui, &state, compact));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BASE)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| {
                if let Some(issue) = state
                    .settings_issue
                    .as_ref()
                    .filter(|_| self.tab != Tab::Debug && self.notice.is_none())
                {
                    ui.label(small(issue.lines().next().unwrap_or(issue)).color(AMBER))
                        .on_hover_text(issue);
                }
                if let Some((message, tint)) = &self.notice {
                    ui.add(egui::Label::new(small(message).color(*tint)).truncate())
                        .on_hover_text(message);
                }
                if self.tab == Tab::Debug {
                    self.debug(ui, &state);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt(self.tab.navigation().0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| match self.tab {
                            Tab::General => self.general(ui, &state),
                            Tab::Rules => self.rules(ui, &state),
                            Tab::Settings => self.settings(ui, &state),
                            Tab::Debug => unreachable!(),
                        });
                }
            });
    }
}

fn page_title(ui: &mut Ui, title: &str) {
    ui.label(heading(title, 24.0));
    ui.add_space(5.0);
}

fn text_field(ui: &mut Ui, name: &str, value: &mut String, hint: &str) {
    let label = ui.label(heading(name, 12.0));
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(ui.available_width()),
    )
    .labelled_by(label.id);
}

fn switch_row(ui: &mut Ui, label: &str, value: &mut bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            toggle(ui, value, label)
        })
        .inner
    })
    .inner
}

fn columns(
    ui: &mut Ui,
    time: impl FnOnce(&mut Ui),
    level: impl FnOnce(&mut Ui),
    message: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(83.0, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(83.0);
                time(ui);
            },
        );
        ui.allocate_ui_with_layout(
            vec2(52.0, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(52.0);
                level(ui);
            },
        );
        message(ui);
    });
}
