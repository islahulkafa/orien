#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod state;
mod views;

use gpui::{
    App, AppContext, Bounds, Pixels, Point, Size, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use orien_core::{Config, WindowBoundsConfig};
use orien_platform::{AppPaths, InstanceAcquisition, SingleInstanceGuard};
use orien_ui::OrienAssets;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;
use views::OrienShell;

fn resolve_window_bounds_for_displays(
    saved: &WindowBoundsConfig,
    has_saved: bool,
    display_bounds: &[Bounds<Pixels>],
) -> Option<WindowBounds> {
    if !has_saved {
        return None;
    }

    let w = saved.width.max(640.0);
    let h = saved.height.max(480.0);
    let candidate = Bounds::new(Point::new(px(saved.x), px(saved.y)), size(px(w), px(h)));

    let visible_on_any = display_bounds.iter().any(|d| {
        let overlap_x = (f32::from(candidate.origin.x) + f32::from(candidate.size.width))
            .min(f32::from(d.origin.x) + f32::from(d.size.width))
            - f32::from(candidate.origin.x).max(f32::from(d.origin.x));
        let overlap_y = (f32::from(candidate.origin.y) + f32::from(candidate.size.height))
            .min(f32::from(d.origin.y) + f32::from(d.size.height))
            - f32::from(candidate.origin.y).max(f32::from(d.origin.y));
        overlap_x >= 120.0 && overlap_y >= 80.0
    });

    let final_bounds = if visible_on_any {
        candidate
    } else {
        let primary = display_bounds.first()?;
        let clamped_w = w.min(f32::from(primary.size.width).max(640.0));
        let clamped_h = h.min(f32::from(primary.size.height).max(480.0));
        let cx = f32::from(primary.origin.x) + (f32::from(primary.size.width) - clamped_w) * 0.5;
        let cy = f32::from(primary.origin.y) + (f32::from(primary.size.height) - clamped_h) * 0.5;
        Bounds::new(
            Point::new(px(cx), px(cy)),
            size(px(clamped_w), px(clamped_h)),
        )
    };

    if saved.maximized {
        Some(WindowBounds::Maximized(final_bounds))
    } else {
        Some(WindowBounds::Windowed(final_bounds))
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli_paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    let paths = AppPaths::resolve();
    let config_dir = paths
        .config_file
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let guard = match SingleInstanceGuard::acquire(config_dir, &cli_paths) {
        InstanceAcquisition::Primary(g) => g,
        InstanceAcquisition::Secondary => return,
    };

    let config = Config::load_or_default(&paths.config_file).unwrap_or_default();

    gpui_platform::application()
        .with_assets(OrienAssets)
        .run(move |cx: &mut App| {
            let displays: Vec<Bounds<Pixels>> =
                cx.displays().into_iter().map(|d| d.bounds()).collect();
            let bounds = resolve_window_bounds_for_displays(
                &config.window_bounds,
                config.has_saved_window_bounds,
                &displays,
            )
            .unwrap_or_else(|| {
                WindowBounds::Windowed(Bounds::centered(None, size(px(1280.0), px(820.0)), cx))
            });

            let options = WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(Size {
                    width: px(880.0),
                    height: px(580.0),
                }),
                titlebar: Some(TitlebarOptions {
                    title: Some("Orien".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(gpui::point(px(12.0), px(12.0))),
                }),
                ..Default::default()
            };

            let should_maximize = matches!(bounds, WindowBounds::Maximized(_));
            let mut guard_opt = Some(guard);
            let mut cli_opt = Some(cli_paths);

            cx.open_window(options, move |window, cx| {
                window.set_window_title("Orien");
                if should_maximize {
                    window.zoom_window();
                }
                let g = guard_opt.take();
                let initial_paths = cli_opt.take().unwrap_or_default();
                cx.new(|cx| OrienShell::new(g, initial_paths, window, cx))
            })
            .detach();

            cx.activate(true);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disp(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(Point::new(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn first_run_returns_none() {
        let cfg = WindowBoundsConfig::default();
        assert!(
            resolve_window_bounds_for_displays(&cfg, false, &[disp(0.0, 0.0, 1920.0, 1080.0)])
                .is_none()
        );
    }

    #[test]
    fn restores_valid_and_maximized_bounds() {
        let cfg = WindowBoundsConfig {
            x: 100.0,
            y: 80.0,
            width: 1100.0,
            height: 760.0,
            maximized: true,
        };
        let res = resolve_window_bounds_for_displays(&cfg, true, &[disp(0.0, 0.0, 1920.0, 1080.0)]);
        assert!(matches!(res, Some(WindowBounds::Maximized(_))));
    }

    #[test]
    fn clamps_offscreen_disconnected_monitor_onto_primary() {
        let cfg = WindowBoundsConfig {
            x: 2400.0,
            y: 100.0,
            width: 1200.0,
            height: 800.0,
            maximized: false,
        };
        let res = resolve_window_bounds_for_displays(&cfg, true, &[disp(0.0, 0.0, 1920.0, 1080.0)]);
        let Some(WindowBounds::Windowed(b)) = res else {
            panic!("expected Windowed bounds");
        };
        assert_eq!(f32::from(b.origin.x), 360.0);
        assert_eq!(f32::from(b.origin.y), 140.0);
    }
}
