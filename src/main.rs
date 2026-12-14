#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod engine;
mod hid;
mod native;
mod osd;
mod policy;
mod protocol;
mod ui;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{error::Error, ptr::null_mut, sync::Arc};

fn run() -> Result<(), Box<dyn Error>> {
    let Some(_instance) = native::Instance::acquire()? else {
        return Ok(());
    };
    let executable = std::env::current_exe()?;
    let path = config::path_for(&executable);
    let (settings, issue) = config::Settings::load(&path);
    let start_minimized = settings.start_minimized;
    let (app, worker) = engine::AppState::start(path, settings, issue)?;
    let control = native::Native::new(app, worker, executable)?;
    if start_minimized && !control.wait_for_show()? {
        return Ok(());
    }
    let icon = Arc::new(egui::IconData {
        rgba: include_bytes!("../assets/sm809.rgba").to_vec(),
        width: 64,
        height: 64,
    });
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([768.0, 542.0])
            .with_min_inner_size([580.0, 400.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "SM809 Auto-Profile Switch",
        options,
        Box::new(move |creation| {
            let RawWindowHandle::Win32(window) = creation.window_handle()?.as_raw() else {
                return Err("The native Win32 window is unavailable.".into());
            };
            control.attach(window.hwnd.get() as _, creation.egui_ctx.clone())?;
            Ok(Box::new(ui::Switcher::new(&creation.egui_ctx, control)))
        }),
    )?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        native::error_dialog(null_mut(), &error.to_string());
    }
}
