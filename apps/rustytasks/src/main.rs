#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::assets::AllAssets;
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use monitor_core::load_settings;
use monitor_ui::{BackdropMode, MonitorConfig, MonitorView, apply_root_theme_transparency};

fn parse_config() -> MonitorConfig {
    let mut args = std::env::args().skip(1);
    let mut config = MonitorConfig::default();

    while let Some(arg) = args.next() {
        if arg == "--file-lock"
            && let Some(path) = args.next()
        {
            config.initial_file_lock_path = Some(path);
        }
    }

    config
}

fn main() {
    if std::env::args().any(|arg| arg == "--mcp") {
        monitor_core::run_mcp_stdio();
        return;
    }

    let config = parse_config();
    let settings = load_settings();

    gpui_kit::application()
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let backdrop = BackdropMode::from_key(&settings.backdrop);
            apply_root_theme_transparency(settings.dark_mode, backdrop, None, cx);

            let bounds = Bounds::centered(None, size(px(1340.), px(850.)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(640.), px(480.))),
                    window_background: backdrop.to_window_appearance(),
                    titlebar: Some(TitlebarOptions {
                        title: Some("TaskPulse".into()),
                        ..TitleBar::title_bar_options()
                    }),
                    ..TitleBar::window_options()
                },
                cx,
                |window, cx| cx.new(|cx| MonitorView::with_config(config, window, cx)),
            )
            .expect("failed to open TaskPulse window");
        });
}
