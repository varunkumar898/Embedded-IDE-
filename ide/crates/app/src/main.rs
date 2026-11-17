mod app;
pub mod dock;
pub mod glass;
pub mod theme;
mod views;

use app::EmbeddedIdeApp;
use eframe::NativeOptions;

fn main() {
    let _ = std::fs::write("ide_started.log", "main entered\n");
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {}\n", info);
        eprintln!("{}", msg);
        let _ = std::fs::write("ide_crash.log", msg);
    }));

    tracing_subscriber::fmt::init();

    let args: Vec<String> = std::env::args().collect();
    let mut screenshot_path = None;
    let mut show_wizard = false;
    let mut width = 1100.0_f32;
    let mut height = 680.0_f32;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                screenshot_path = Some(args[i + 1].clone());
                i += 1;
            }
            "--wizard" => {
                show_wizard = true;
            }
            "--width" if i + 1 < args.len() => {
                if let Ok(w) = args[i + 1].parse::<f32>() {
                    width = w;
                }
                i += 1;
            }
            "--height" if i + 1 < args.len() => {
                if let Ok(h) = args[i + 1].parse::<f32>() {
                    height = h;
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let native_options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Embedded IDE - Workbench (Matte Black)")
            .with_inner_size([width, height])
            .with_min_inner_size([1100.0, 680.0])
            .with_active(true),
        ..Default::default()
    };

    let shot_req = screenshot_path.clone();

    let res = eframe::run_native(
        "Embedded IDE",
        native_options,
        Box::new(move |cc| {
            let _ = std::fs::write("ide_run.log", "Creator callback invoked\n");
            theme::MatteBlackTheme::apply(&cc.egui_ctx);
            let app = EmbeddedIdeApp {
                screenshot_request: shot_req,
                show_first_run_wizard: show_wizard,
                ..Default::default()
            };
            Ok(Box::new(app))
        }),
    );

    let final_msg = format!("run_native returned: {:?}\n", res);
    let _ = std::fs::OpenOptions::new().create(true).append(true).open("ide_run.log").map(|mut f| {
        use std::io::Write;
        let _ = write!(f, "{}", final_msg);
    });
}
