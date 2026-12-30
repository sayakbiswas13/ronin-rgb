#![windows_subsystem = "windows"]
//! Ronin RGB - lighting control for the EvoFox Ronin Wireless keyboard.
mod app;
mod audio;
mod backdrop;
mod config;
mod effects;
mod engine;
mod layout;
mod osd;
mod proto;

use eframe::egui;

fn main() -> eframe::Result {
    let minimized = std::env::args().any(|a| a == "--minimized");
    let shared = engine::Shared::new(config::Config::load());
    let s = shared.clone();
    std::thread::Builder::new().name("engine".into()).spawn(move || engine::run(s)).unwrap();
    let s = shared.clone();
    std::thread::Builder::new().name("osd".into()).spawn(move || osd::run(s)).unwrap();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ronin RGB")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo.png")).expect("logo"))
            .with_inner_size([1220.0, 840.0])
            .with_min_inner_size([1060.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native("Ronin RGB", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, shared, minimized)))))
}
