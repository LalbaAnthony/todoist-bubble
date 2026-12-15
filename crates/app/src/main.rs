// Release builds use the Windows GUI subsystem: no console window. Debug builds keep the console, so stderr stays visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

const APP_NAME: &str = "Bubble for Todoist";

fn main() -> eframe::Result {
    eframe::run_native(
        APP_NAME,
        eframe::NativeOptions::default(),
        Box::new(|_creation_context| Ok(Box::new(PlaceholderApp))),
    )
}

/// Empty window standing in for the bubble and the panel until they exist.
struct PlaceholderApp;

impl eframe::App for PlaceholderApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
