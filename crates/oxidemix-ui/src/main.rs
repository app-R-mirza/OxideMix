mod app;

use app::OxideMixApp;
use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OxideMix — Live Video Switcher (Phase 2)")
            .with_inner_size([1280.0, 760.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "OxideMix",
        options,
        Box::new(|_cc| Ok(Box::new(OxideMixApp::new()))),
    )
}
