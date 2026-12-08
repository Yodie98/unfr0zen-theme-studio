//! unfr0zen Theme Studio — interactive hot-reloading studio for stock unfr0zen Lua themes.

#![allow(dead_code)]

mod app;
mod deploy;
mod engine;
mod sim;

use std::path::{Path, PathBuf};

use app::{StudioApp, ThemeSource};
use eframe::egui;
use engine::soft::Renderer;
use engine::theme::Theme;
use sim::{export_showcase_grid, render_to_rgba, save_png, validate_theme, SimState, DIAL_480};

fn resolve_workspace_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            if ancestor.join("themes").is_dir() {
                return ancestor.to_path_buf();
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("themes").is_dir() {
                return ancestor.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

fn find_builtin_themes(root: &Path) -> Option<PathBuf> {
    let candidates = [
        root.join("vendor/unfr0zen/crates/nestlocal/themes"),
        root.join("crates/nestlocal/themes"),
        root.join("../unfr0zen/crates/nestlocal/themes"),
    ];
    candidates.into_iter().find(|p| p.is_dir())
}

fn find_theme_dir(sources: &[ThemeSource], name: &str) -> Result<PathBuf, String> {
    sources
        .iter()
        .map(|s| s.dir.join(name))
        .find(|p| p.join("theme.lua").is_file())
        .ok_or_else(|| format!("theme '{name}' not found"))
}

fn render_snapshot(sources: &[ThemeSource], args: &[String]) -> Result<(), String> {
    let name = args
        .first()
        .ok_or("usage: --snapshot <theme> <out.png> [mode] [hour] [hvac] [turned] [condition]")?;
    let out = args.get(1).ok_or("missing output png path")?;
    let dir = find_theme_dir(sources, name)?;
    let theme = Theme::load(&dir)?;
    let mut renderer = Renderer::new(DIAL_480, DIAL_480).map_err(|e| e.to_string())?;
    renderer.use_fonts(&theme.fonts)?;

    let mut sim = SimState::default();
    if let Some(mode) = args.get(2) {
        sim.mode = mode.clone();
        sim.hvac = match mode.as_str() {
            "heat" => "heating",
            "cool" => "cooling",
            _ => "idle",
        };
    }
    if let Some(hour) = args.get(3).and_then(|s| s.parse::<u8>().ok()) {
        sim.live_clock = false;
        sim.manual_hour = hour % 24;
        sim.manual_minute = 30;
    }
    if let Some(hvac) = args.get(4) {
        sim.hvac = match hvac.as_str() {
            "heating" => "heating",
            "cooling" => "cooling",
            _ => "idle",
        };
    }
    let turned = if args.get(5).map(String::as_str) == Some("turned") { 0.7 } else { -100.0 };
    if let Some(cond) = args.get(6) {
        sim.condition = cond.clone();
    }
    sim.sanitize();

    let ui = sim.build_ui(2.4, theme.design, 0.0, 0.0, 0.0, turned);
    let rgba = render_to_rgba(&theme, &mut renderer, &ui, DIAL_480)?;
    save_png(Path::new(out), &rgba, DIAL_480, DIAL_480)
}

fn render_grid(sources: &[ThemeSource], args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("usage: --grid <theme> <out.png>")?;
    let out = args.get(1).ok_or("missing output png path")?;
    let dir = find_theme_dir(sources, name)?;
    let sim = SimState::default();
    export_showcase_grid(&dir, &sim, Path::new(out))
}

fn check_theme_cli(sources: &[ThemeSource], args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("usage: --check <theme>")?;
    let dir = find_theme_dir(sources, name)?;
    let report = validate_theme(&dir, name)?;
    for w in &report.warnings {
        eprintln!("WARN: {w}");
    }
    println!(
        "PASS {}: {}/{} scenes ok (320px & 480px) · load {:.1} ms · frame avg {:.1} ms / max {:.1} ms",
        report.theme_id, report.scene_count, report.scene_count, report.load_ms, report.avg_ms, report.max_ms
    );
    Ok(())
}

fn print_help() {
    println!(
        "unfr0zen Theme Studio — interactive previewer & SSH deployer for stock unfr0zen Lua themes\n\n\
         USAGE:\n  \
           unfr0zen-theme-studio [theme] [--themes-dir <path>]\n  \
           unfr0zen-theme-studio --check <theme>\n  \
           unfr0zen-theme-studio --snapshot <theme> <out.png> [mode] [hour] [hvac] [turned] [condition]\n  \
           unfr0zen-theme-studio --grid <theme> <out.png>"
    );
}

fn main() -> eframe::Result<()> {
    let root = resolve_workspace_root();
    let mut custom_dir: Option<PathBuf> = None;
    let mut snapshot_args: Option<Vec<String>> = None;
    let mut grid_args: Option<Vec<String>> = None;
    let mut check_args: Option<Vec<String>> = None;
    let mut screenshot_out: Option<PathBuf> = None;
    let mut initial: Option<String> = None;

    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "--themes-dir" => {
                if let Some(p) = raw_args.get(i + 1) {
                    custom_dir = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
            }
            "--screenshot" => {
                if let Some(p) = raw_args.get(i + 1) {
                    screenshot_out = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
            }
            "--check" => {
                check_args = Some(raw_args[i + 1..].to_vec());
                break;
            }
            "--snapshot" => {
                snapshot_args = Some(raw_args[i + 1..].to_vec());
                break;
            }
            "--grid" => {
                grid_args = Some(raw_args[i + 1..].to_vec());
                break;
            }
            other if !other.starts_with('-') && initial.is_none() => {
                initial = Some(other.to_string());
            }
            _ => {}
        }
        i += 1;
    }

    let mut sources = Vec::new();
    let primary_dir = custom_dir.unwrap_or_else(|| root.join("themes"));
    if primary_dir.is_dir() {
        sources.push(ThemeSource { label: "Custom".into(), dir: primary_dir });
    }
    if let Some(builtin) = find_builtin_themes(&root) {
        if !sources.iter().any(|s| s.dir == builtin) {
            sources.push(ThemeSource { label: "Built-in".into(), dir: builtin });
        }
    }
    if sources.is_empty() {
        sources.push(ThemeSource { label: "Themes".into(), dir: root.join("themes") });
    }

    if let Some(args) = check_args {
        if let Err(e) = check_theme_cli(&sources, &args) {
            eprintln!("FAIL: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(args) = snapshot_args {
        if let Err(e) = render_snapshot(&sources, &args) {
            eprintln!("snapshot error: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(args) = grid_args {
        if let Err(e) = render_grid(&sources, &args) {
            eprintln!("grid error: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("unfr0zen Theme Studio")
            .with_inner_size([1000.0, 690.0])
            .with_min_inner_size([920.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "unfr0zen Theme Studio",
        options,
        Box::new(move |_cc| Ok(Box::new(StudioApp::new(sources, initial, screenshot_out)))),
    )
}
