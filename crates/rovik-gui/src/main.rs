//! Rovik GUI entry point.

#![forbid(unsafe_code)]

mod app;
mod design;
mod hosts;
mod icons;
mod ids;
mod prompt_dialog;
mod settings_panel;
mod terminal;
mod theme;
mod widgets;

use app::RovikApp;
use design::dim;
use eframe::egui;

fn usage() -> &'static str {
    "Usage: rovik-gui [TARGET]\n\n\
     TARGET is an SSH config alias or [user@]host[:port].\n\
     Without TARGET, Rovik opens an empty workspace."
}

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let target = match args.next() {
        Some(arg) if arg == "-h" || arg == "--help" => {
            println!("{}", usage());
            return Ok(());
        }
        Some(arg) if arg.starts_with('-') && arg != "-" => {
            eprintln!("unknown option: {arg}\n\n{}", usage());
            std::process::exit(2);
        }
        Some(arg) => Some(arg),
        None => None,
    };
    if args.next().is_some() {
        eprintln!("expected at most one target argument\n\n{}", usage());
        std::process::exit(2);
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([dim::WINDOW_DEFAULT_WIDTH, dim::WINDOW_DEFAULT_HEIGHT])
        .with_min_inner_size([dim::WINDOW_MIN_WIDTH, dim::WINDOW_MIN_HEIGHT]);

    // Hide the native title bar on Windows and Linux; macOS keeps its
    // default titlebar with native traffic-light buttons.
    #[cfg(not(target_os = "macos"))]
    {
        viewport = viewport.with_decorations(false);
        viewport = viewport.with_transparent(true);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Rovik",
        options,
        Box::new(move |cc| Ok(Box::new(RovikApp::new(cc, target)))),
    )
}
