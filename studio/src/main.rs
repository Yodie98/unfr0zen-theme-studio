//! unfr0zen Theme Studio — standalone desktop app, catalog, SSH deployer, and AI CLI toolkit.

#![allow(dead_code)]

mod app;
mod bootstrap;
mod catalog;
mod deploy;
mod engine;
mod ipc;
mod sim;

use std::path::{Path, PathBuf};

use app::StudioApp;
use eframe::egui;
use engine::soft::Renderer;
use engine::theme::Theme;
use ipc::CtlCommand;
use sim::{export_showcase_grid, render_to_rgba, save_png, validate_theme, SimState, DIAL_320, DIAL_480};

fn find_theme_dir(workspace_themes: &Path, cache_themes: &Path, workspace: &Path, name: &str) -> Result<PathBuf, String> {
    let candidates = [
        workspace_themes.join(name),
        cache_themes.join(name),
        workspace.join("vendor/unfr0zen/crates/nestlocal/themes").join(name),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("theme.lua").is_file())
        .ok_or_else(|| format!("theme '{name}' not found in {} or catalog cache", workspace_themes.display()))
}

fn print_subcommand_help(sub: &str) {
    match sub {
        "init" => println!(
            "USAGE: unfr0zen-theme-studio init [dir] [--force]\n\n\
             Initializes a workspace folder with AGENTS.md, themes/common/, and themes/starter/.\n\
             Refuses to initialize your home directory directly unless --force is passed."
        ),
        "new" => println!(
            "USAGE: unfr0zen-theme-studio new <theme-id> [--from <base-theme>] [--workspace <dir>]\n\n\
             Scaffolds a new theme in themes/<theme-id>/ and switches an open Studio window to it."
        ),
        "ctl" => println!(
            "USAGE: unfr0zen-theme-studio ctl [OPTIONS]\n\n\
             Drives a running Studio window live over local IPC.\n\
             OPTIONS:\n  \
               --workspace <dir>         Target workspace directory\n  \
               --theme <id>              Switch active theme\n  \
               --preset <name>           heating, heat-idle, cooling, heat-cool, eco, off, rainy-night, snowy-day, storm, locked, missing\n  \
               --mode <m>                heat, cool, heat-cool, eco, off\n  \
               --hvac <h>                idle, heating, cooling\n  \
               --unit <F|C>              Temperature display unit\n  \
               --gen <480|320>           Display size (480 = Gen 3, 320 = Gen 1/2/E)\n  \
               --condition <name>        Home Assistant weather condition\n  \
               --ring <+N|-N>            Simulate turning the Nest ring\n  \
               --page <studio|catalog>   Switch active page\n  \
               --screenshot <out.png>    Render current dial state to PNG\n  \
               --reload                  Force reload current theme\n  \
               --status                  Print current live JSON state without modifying it"
        ),
        "check" => println!(
            "USAGE: unfr0zen-theme-studio check <theme-id> [--workspace <dir>]\n\n\
             Validates theme rules and renders all 12 stock scenes at both 320px and 480px."
        ),
        "grid" => println!(
            "USAGE: unfr0zen-theme-studio grid <theme-id> <out.png> [--workspace <dir>]\n\n\
             Renders a 2x2 circular showcase grid PNG."
        ),
        "snapshot" => println!(
            "USAGE: unfr0zen-theme-studio snapshot <theme-id> <out.png> [mode] [hour] [hvac] [turned] [condition]\n\n\
             Renders a single 480x480 circular snapshot PNG."
        ),
        _ => print_help(),
    }
}

fn has_help_flag(args: &[String]) -> bool {
    args.iter().any(|a| matches!(a.as_str(), "-h" | "--help"))
}

fn cmd_init(args: &[String]) -> Result<(), String> {
    if has_help_flag(args) {
        print_subcommand_help("init");
        return Ok(());
    }
    let mut force = false;
    let mut raw_target: Option<PathBuf> = None;
    for arg in args {
        match arg.as_str() {
            "--force" => force = true,
            other if !other.starts_with('-') && raw_target.is_none() => {
                raw_target = Some(PathBuf::from(other));
            }
            _ => {}
        }
    }
    let target = raw_target
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let resolved = target.canonicalize().unwrap_or_else(|_| target.clone());
    if !force {
        let is_root = resolved.parent().is_none();
        let is_home = bootstrap::home_dir()
            .map(|h| h.canonicalize().unwrap_or(h))
            .is_some_and(|h| h == resolved);
        if is_home || is_root {
            let suggested = bootstrap::default_user_workspace();
            return Err(format!(
                "Refusing to initialize {} directly. Create or pick a dedicated folder instead, e.g.:\n  unfr0zen-theme-studio init \"{}\"\n(or pass --force if you really want to initialize this directory).",
                resolved.display(),
                suggested.display()
            ));
        }
    }
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    let _ = std::fs::write(target.join(".unfr0zen-studio"), "1\n");
    let themes_dir = bootstrap::ensure_workspace(&target)?;
    let cache_dir = bootstrap::resolve_catalog_cache_dir();
    let _ = bootstrap::ensure_catalog_cache(&cache_dir);
    let abs = target.canonicalize().unwrap_or(target);
    println!("Initialized unfr0zen Theme Studio workspace at {}", abs.display());
    println!("  AI guide: {}", abs.join("AGENTS.md").display());
    println!("  Themes:   {}", themes_dir.display());
    Ok(())
}

fn cmd_new(default_workspace: &Path, cache_themes: &Path, args: &[String]) -> Result<(), String> {
    let mut id: Option<String> = None;
    let mut from: Option<String> = None;
    let mut workspace = default_workspace.to_path_buf();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--from" => {
                from = args.get(i + 1).cloned();
                i += 2;
                continue;
            }
            "--workspace" | "--themes-dir" => {
                if let Some(p) = args.get(i + 1) {
                    workspace = bootstrap::resolve_workspace(Some(Path::new(p)));
                    i += 2;
                    continue;
                }
            }
            other if !other.starts_with('-') && id.is_none() => {
                id = Some(other.to_string());
            }
            _ => {}
        }
        i += 1;
    }

    let raw_id = id.ok_or("usage: unfr0zen-theme-studio new <theme-id> [--from <base-theme>] [--workspace <dir>]")?;
    let ws_themes = bootstrap::ensure_workspace(&workspace)?;
    let base_dir = match from {
        Some(ref base_id) => Some(find_theme_dir(&ws_themes, cache_themes, &workspace, base_id)?),
        None => None,
    };
    let (clean_id, created) = bootstrap::scaffold_theme(&workspace, &raw_id, base_dir.as_deref())?;
    println!("Created theme '{clean_id}' at {}", created.display());
    let switched = ipc::try_notify_running(
        &workspace,
        CtlCommand {
            page: Some("studio".into()),
            theme: Some(clean_id.clone()),
            reload: true,
            ..Default::default()
        },
    );
    if switched {
        println!("Switched open Studio window to '{clean_id}' (live hot-reload active).");
    }
    Ok(())
}

fn cmd_ctl(default_workspace: &Path, args: &[String]) -> Result<(), String> {
    let mut workspace = default_workspace.to_path_buf();
    let mut cmd = CtlCommand::default();
    let mut status_only = false;
    let mut any_action = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--workspace" | "--themes-dir" => {
                if let Some(p) = args.get(i + 1) {
                    workspace = bootstrap::resolve_workspace(Some(Path::new(p)));
                    i += 2;
                    continue;
                }
            }
            "--status" => {
                status_only = true;
            }
            "--reload" => {
                cmd.reload = true;
                any_action = true;
            }
            "--page" => {
                cmd.page = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--theme" => {
                cmd.theme = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--preset" => {
                cmd.preset = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--mode" => {
                cmd.mode = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--hvac" => {
                cmd.hvac = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--unit" => {
                cmd.unit = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--gen" | "--dial-px" => {
                if let Some(v) = args.get(i + 1) {
                    cmd.dial_px = Some(match v.as_str() {
                        "1" | "2" | "e" | "E" | "320" => DIAL_320,
                        _ => DIAL_480,
                    });
                    any_action = true;
                    i += 2;
                    continue;
                }
            }
            "--condition" => {
                cmd.condition = args.get(i + 1).cloned();
                any_action = true;
                i += 2;
                continue;
            }
            "--ring" => {
                if let Some(v) = args.get(i + 1) {
                    let steps = v.trim_start_matches('+').parse::<i32>().map_err(|_| format!("invalid --ring step '{v}'"))?;
                    cmd.ring_steps = Some(steps);
                    any_action = true;
                    i += 2;
                    continue;
                }
            }
            "--screenshot" => {
                if let Some(v) = args.get(i + 1) {
                    let p = PathBuf::from(v);
                    let abs = if p.is_absolute() {
                        p
                    } else {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
                    };
                    cmd.screenshot = Some(abs.to_string_lossy().to_string());
                    any_action = true;
                    i += 2;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let state = if status_only || !any_action {
        ipc::read_state(&workspace)?
    } else {
        ipc::send_command_and_wait(&workspace, cmd)?
    };
    println!("{}", serde_json::to_string_pretty(&state).unwrap_or_default());
    Ok(())
}

fn render_snapshot(ws_themes: &Path, cache_themes: &Path, ws: &Path, args: &[String]) -> Result<(), String> {
    let name = args
        .first()
        .ok_or("usage: snapshot <theme> <out.png> [mode] [hour] [hvac] [turned] [condition]")?;
    let out = args.get(1).ok_or("missing output png path")?;
    let dir = find_theme_dir(ws_themes, cache_themes, ws, name)?;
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

fn render_grid(ws_themes: &Path, cache_themes: &Path, ws: &Path, args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("usage: grid <theme> <out.png>")?;
    let out = args.get(1).ok_or("missing output png path")?;
    let dir = find_theme_dir(ws_themes, cache_themes, ws, name)?;
    let sim = SimState::default();
    export_showcase_grid(&dir, &sim, Path::new(out))
}

fn check_theme_cli(ws_themes: &Path, cache_themes: &Path, ws: &Path, args: &[String]) -> Result<(), String> {
    let name = args.first().ok_or("usage: check <theme>")?;
    let dir = find_theme_dir(ws_themes, cache_themes, ws, name)?;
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
        "unfr0zen Theme Studio v{} — desktop studio, catalog, SSH deployer & AI CLI for unfr0zen themes\n\n\
         USAGE:\n  \
           unfr0zen-theme-studio [theme] [--workspace <dir>]\n  \
           unfr0zen-theme-studio init [dir]\n  \
           unfr0zen-theme-studio new <id> [--from <base-theme>] [--workspace <dir>]\n  \
           unfr0zen-theme-studio ctl [--theme <id>] [--preset <name>] [--gen 480|320] [--unit F|C] [--ring +1|-1] [--screenshot <out.png>] [--status]\n  \
           unfr0zen-theme-studio check <theme>\n  \
           unfr0zen-theme-studio grid <theme> <out.png>\n  \
           unfr0zen-theme-studio snapshot <theme> <out.png> [mode] [hour] [hvac] [turned] [condition]",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_or_exit(res: Result<(), String>) {
    if let Err(e) = res {
        eprintln!("FAIL: {e}");
        std::process::exit(1);
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
    let img = image::load_from_memory(ICON_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();

    if matches!(raw_args.first().map(String::as_str), Some("-h" | "--help" | "help")) {
        print_help();
        return Ok(());
    }
    if raw_args.first().map(String::as_str) == Some("init") {
        run_or_exit(cmd_init(&raw_args[1..]));
        return Ok(());
    }

    let mut explicit_ws: Option<PathBuf> = None;
    let mut screenshot_out: Option<PathBuf> = None;
    let mut initial: Option<String> = None;
    let mut cleaned_args: Vec<String> = Vec::with_capacity(raw_args.len());

    let mut i = 0;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "--workspace" | "--themes-dir" => {
                if let Some(p) = raw_args.get(i + 1) {
                    explicit_ws = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
            }
            other => cleaned_args.push(other.to_string()),
        }
        i += 1;
    }

    let mut subcmd: Option<(&str, Vec<String>)> = None;
    if let Some(first) = cleaned_args.first().map(String::as_str) {
        if matches!(first, "new" | "ctl" | "check" | "grid" | "snapshot") {
            let rest = cleaned_args[1..].to_vec();
            if has_help_flag(&rest) {
                print_subcommand_help(first);
                return Ok(());
            }
            subcmd = Some((first, rest));
        }
    }

    if subcmd.is_none() {
        let mut i = 0;
        while i < cleaned_args.len() {
            match cleaned_args[i].as_str() {
                "--screenshot" => {
                    if let Some(p) = cleaned_args.get(i + 1) {
                        screenshot_out = Some(PathBuf::from(p));
                        i += 2;
                        continue;
                    }
                }
                "--check" => {
                    subcmd = Some(("check", cleaned_args[i + 1..].to_vec()));
                    break;
                }
                "--snapshot" => {
                    subcmd = Some(("snapshot", cleaned_args[i + 1..].to_vec()));
                    break;
                }
                "--grid" => {
                    subcmd = Some(("grid", cleaned_args[i + 1..].to_vec()));
                    break;
                }
                other if !other.starts_with('-') && initial.is_none() => {
                    initial = Some(other.to_string());
                }
                _ => {}
            }
            i += 1;
        }
    }

    let workspace = bootstrap::resolve_workspace(explicit_ws.as_deref());
    let ws_themes = match bootstrap::ensure_workspace(&workspace) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Workspace error: {e}");
            std::process::exit(1);
        }
    };
    let cache_root = bootstrap::resolve_catalog_cache_dir();
    let cache_themes = bootstrap::ensure_catalog_cache(&cache_root).unwrap_or_else(|_| ws_themes.clone());

    if let Some((cmd, args)) = subcmd {
        let res = match cmd {
            "new" => cmd_new(&workspace, &cache_themes, &args),
            "ctl" => cmd_ctl(&workspace, &args),
            "check" => check_theme_cli(&ws_themes, &cache_themes, &workspace, &args),
            "grid" => render_grid(&ws_themes, &cache_themes, &workspace, &args),
            "snapshot" => render_snapshot(&ws_themes, &cache_themes, &workspace, &args),
            _ => unreachable!(),
        };
        run_or_exit(res);
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("unfr0zen Theme Studio")
        .with_inner_size([1040.0, 725.0])
        .with_min_inner_size([940.0, 660.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "unfr0zen Theme Studio",
        options,
        Box::new(move |cc| {
            Ok(Box::new(StudioApp::new(
                cc.egui_ctx.clone(),
                workspace,
                ws_themes,
                cache_themes,
                initial,
                screenshot_out,
            )))
        }),
    )
}
