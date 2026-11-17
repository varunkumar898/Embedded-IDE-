mod app;
pub mod glass;
pub mod theme;
mod views;

use app::EmbeddedIdeApp;
use eframe::NativeOptions;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt::init();

    let native_options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Embedded IDE - Obsidian Glass")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 600.0])
            .with_active(true),
        ..Default::default()
    };

    eframe::run_native(
        "Embedded IDE",
        native_options,
        Box::new(|cc| {
            theme::ObsidianTokens::apply(&cc.egui_ctx);
            Ok(Box::new(EmbeddedIdeApp::default()))
        }),
    )
}
