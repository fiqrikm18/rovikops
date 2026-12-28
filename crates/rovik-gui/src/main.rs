//! Rovik GUI entry point.

#![forbid(unsafe_code)]

mod app;
mod auth;
mod design;
mod hosts;
mod icons;
mod ids;
mod prompt_dialog;
mod settings_panel;
mod store_unlock;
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

fn native_options() -> eframe::NativeOptions {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([dim::WINDOW_DEFAULT_WIDTH, dim::WINDOW_DEFAULT_HEIGHT])
        .with_min_inner_size([dim::WINDOW_MIN_WIDTH, dim::WINDOW_MIN_HEIGHT])
        .with_resizable(true);

    // Hide the native title bar on Windows and Linux; macOS keeps its
    // default titlebar with native traffic-light buttons.
    #[cfg(not(target_os = "macos"))]
    {
        viewport = viewport.with_decorations(false);
    }

    eframe::NativeOptions {
        viewport,
        // Window bounds are intentionally not restored from eframe's state:
        // an old maximized snapshot used to reopen the window full-screen with
        // no visible restore path. The app keeps its own settings persistence.
        persist_window: false,
        // eframe still reads a saved window entry before the app starts, so
        // force a normal resizable window regardless of stale persisted state.
        window_builder: Some(Box::new(|viewport| {
            viewport
                .with_resizable(true)
                .with_maximized(false)
                .with_fullscreen(false)
                .with_inner_size([dim::WINDOW_DEFAULT_WIDTH, dim::WINDOW_DEFAULT_HEIGHT])
        })),
        ..Default::default()
    }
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

    let options = native_options();
    eframe::run_native(
        "Rovik",
        options,
        Box::new(move |cc| Ok(Box::new(RovikApp::new(cc, target)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_options_force_a_normal_resizable_window() {
        let mut options = native_options();

        assert!(!options.persist_window);
        assert_eq!(options.viewport.resizable, Some(true));
        #[cfg(not(target_os = "macos"))]
        assert_eq!(options.viewport.decorations, Some(false));

        // Simulate the stale app.ron state that previously reopened the
        // window maximized and full-screen with a non-resizable frame.
        let stale = egui::ViewportBuilder::default()
            .with_resizable(false)
            .with_maximized(true)
            .with_fullscreen(true)
            .with_inner_size([1920.0, 1032.0]);
        let hook = options.window_builder.take().expect("window builder hook");
        let sanitized = hook(stale);

        assert_eq!(sanitized.resizable, Some(true));
        assert_eq!(sanitized.maximized, Some(false));
        assert_eq!(sanitized.fullscreen, Some(false));
        assert_eq!(
            sanitized.inner_size,
            Some(egui::vec2(
                dim::WINDOW_DEFAULT_WIDTH,
                dim::WINDOW_DEFAULT_HEIGHT
            ))
        );
    }
}
