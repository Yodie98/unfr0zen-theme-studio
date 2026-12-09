//! Self-bootstrapping workspace, embedded starter/common assets, custom theme
//! scaffolding, and `.tar.gz` theme archive import.

use std::fs;
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;

const EMBEDDED_AGENTS_MD: &[u8] = include_bytes!("../../AGENTS.md");

const COMMON_FILES: &[(&str, &[u8])] = &[
    ("anim.lua", include_bytes!("../../themes/common/anim.lua")),
    ("color.lua", include_bytes!("../../themes/common/color.lua")),
    ("geom.lua", include_bytes!("../../themes/common/geom.lua")),
    ("thermostat.lua", include_bytes!("../../themes/common/thermostat.lua")),
];

const STARTER_FILES: &[(&str, &[u8])] = &[
    ("theme.lua", include_bytes!("../../themes/starter/theme.lua")),
    ("home.lua", include_bytes!("../../themes/starter/home.lua")),
    ("palette.lua", include_bytes!("../../themes/starter/palette.lua")),
    ("fonts/Figtree-Light.ttf", include_bytes!("../../themes/starter/fonts/Figtree-Light.ttf")),
    ("fonts/Figtree-Medium.ttf", include_bytes!("../../themes/starter/fonts/Figtree-Medium.ttf")),
    ("fonts/OFL-Figtree.txt", include_bytes!("../../themes/starter/fonts/OFL-Figtree.txt")),
];

const SOLSTICE_SEED_FILES: &[(&str, &[u8])] = &[
    ("theme.lua", include_bytes!("../../themes/solstice/theme.lua")),
    ("home.lua", include_bytes!("../../themes/solstice/home.lua")),
    ("palette.lua", include_bytes!("../../themes/solstice/palette.lua")),
    ("LICENSE", include_bytes!("../../themes/solstice/LICENSE")),
    ("fonts/Figtree-Light.ttf", include_bytes!("../../themes/solstice/fonts/Figtree-Light.ttf")),
    ("fonts/Figtree-Regular.ttf", include_bytes!("../../themes/solstice/fonts/Figtree-Regular.ttf")),
    ("fonts/Figtree-Medium.ttf", include_bytes!("../../themes/solstice/fonts/Figtree-Medium.ttf")),
    ("fonts/OFL-Figtree.txt", include_bytes!("../../themes/solstice/fonts/OFL-Figtree.txt")),
];

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}

/// Default standalone user workspace (`~/Documents/unfr0zen-themes` when available).
pub fn default_user_workspace() -> PathBuf {
    if let Some(home) = home_dir() {
        let docs = home.join("Documents");
        if docs.is_dir() {
            return docs.join("unfr0zen-themes");
        }
        return home.join("unfr0zen-themes");
    }
    PathBuf::from("unfr0zen-themes")
}

/// Resolves the active workspace directory:
/// 1. Explicit `--workspace` / `--themes-dir` override
/// 2. Existing initialized workspace or repo in CWD (or its ancestors)
/// 3. Existing repo ancestor of the executable (when running via `./run.sh` / `cargo run`)
/// 4. Standalone default (`~/Documents/unfr0zen-themes`) for installed `.app` / `.exe`
pub fn resolve_workspace(explicit: Option<&Path>) -> PathBuf {
    if let Some(p) = explicit {
        // If user passed `.../themes` directly, treat its parent as the workspace when sensible.
        if p.file_name().and_then(|n| n.to_str()) == Some("themes") {
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    return parent.to_path_buf();
                }
            }
        }
        return p.to_path_buf();
    }
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("themes/common").is_dir() || ancestor.join(".unfr0zen-studio").is_file() {
                return ancestor.to_path_buf();
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        // Skip `.app/Contents/MacOS` bundles — those should use `~/Documents/unfr0zen-themes`.
        let in_app_bundle = exe.to_string_lossy().contains(".app/Contents/");
        if !in_app_bundle {
            for ancestor in exe.ancestors() {
                if ancestor.join("themes/common").is_dir() && ancestor.join("AGENTS.md").is_file() {
                    return ancestor.to_path_buf();
                }
            }
        }
    }
    default_user_workspace()
}

/// OS cache directory holding downloaded Catalog themes (`<cache>/themes/<id>`),
/// keeping the user's workspace folder clean for their own custom/remixed themes.
pub fn resolve_catalog_cache_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(home) = home_dir() {
        return home.join("Library/Caches/unfr0zen-theme-studio/catalog");
    }
    #[cfg(target_os = "windows")]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("unfr0zen-theme-studio\\cache\\catalog");
    }
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(xdg).join("unfr0zen-theme-studio/catalog");
    }
    if let Some(home) = home_dir() {
        return home.join(".cache/unfr0zen-theme-studio/catalog");
    }
    std::env::temp_dir().join("unfr0zen-theme-studio-catalog")
}

fn write_bundle(base: &Path, files: &[(&str, &[u8])], overwrite: bool) -> Result<(), String> {
    fs::create_dir_all(base).map_err(|e| format!("{}: {e}", base.display()))?;
    for (rel, bytes) in files {
        let path = base.join(rel);
        if !overwrite && path.exists() {
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Ensures `<workspace>/themes/common/`, `<workspace>/AGENTS.md`, and (if no custom themes
/// exist yet) `<workspace>/themes/starter/` are present. Never overwrites existing user themes.
pub fn ensure_workspace(workspace: &Path) -> Result<PathBuf, String> {
    let themes_dir = workspace.join("themes");
    write_bundle(&themes_dir.join("common"), COMMON_FILES, true)?;

    let agents_path = workspace.join("AGENTS.md");
    if !agents_path.exists() {
        fs::write(&agents_path, EMBEDDED_AGENTS_MD).map_err(|e| format!("{}: {e}", agents_path.display()))?;
    }

    // Seed `starter` if the workspace has no themes yet.
    let has_any_theme = fs::read_dir(&themes_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            let name = e.file_name();
            name.to_str() != Some("common") && e.path().join("theme.lua").is_file()
        });
    if !has_any_theme {
        write_bundle(&themes_dir.join("starter"), STARTER_FILES, false)?;
    }
    Ok(themes_dir)
}

/// Ensures the internal catalog cache has `themes/common/` (required by `Theme::load`)
/// and pre-seeds `solstice` so Studio opens with a rich showcase dial even offline.
pub fn ensure_catalog_cache(cache_root: &Path) -> Result<PathBuf, String> {
    let cache_themes = cache_root.join("themes");
    write_bundle(&cache_themes.join("common"), COMMON_FILES, true)?;
    if !cache_themes.join("solstice/theme.lua").is_file() {
        write_bundle(&cache_themes.join("solstice"), SOLSTICE_SEED_FILES, false)?;
    }
    Ok(cache_themes)
}

pub fn sanitize_theme_id(raw: &str) -> Result<String, String> {
    let id: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c == ' ' { '-' } else { c })
        .collect();
    if id.is_empty() || id.len() > 64 {
        return Err("Theme ID must be 1–64 characters".into());
    }
    if matches!(id.as_str(), "common" | "stock" | ".marketplace") {
        return Err(format!("'{id}' is a reserved name"));
    }
    if !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_') {
        return Err("Use lowercase letters, numbers, '-' and '_' only".into());
    }
    Ok(id)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name.to_str() == Some(".DS_Store") {
            continue;
        }
        let s_path = entry.path();
        let d_path = dst.join(&name);
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if meta.is_dir() {
            copy_dir_recursive(&s_path, &d_path)?;
        } else if meta.is_file() {
            fs::copy(&s_path, &d_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn title_case_id(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut ch = part.chars();
            match ch.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + ch.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Creates a new custom theme in `<workspace>/themes/<new_id>/` from either the embedded
/// starter template (`base_dir == None`) or by copying an existing theme directory (`Remix`).
pub fn scaffold_theme(workspace: &Path, raw_id: &str, base_dir: Option<&Path>) -> Result<(String, PathBuf), String> {
    let id = sanitize_theme_id(raw_id)?;
    let themes_dir = ensure_workspace(workspace)?;
    let dest = themes_dir.join(&id);
    if dest.exists() {
        return Err(format!("Theme '{id}' already exists in your workspace"));
    }

    match base_dir {
        Some(src) => {
            if !src.join("theme.lua").is_file() {
                return Err(format!("Source theme has no theme.lua: {}", src.display()));
            }
            copy_dir_recursive(src, &dest)?;
            // Remove upstream catalog metadata.json on remixes so it's treated as a fresh custom theme.
            let _ = fs::remove_file(dest.join("metadata.json"));
        }
        None => {
            write_bundle(&dest, STARTER_FILES, true)?;
        }
    }

    // Update display `name = "..."` inside theme.lua when possible.
    let manifest_path = dest.join("theme.lua");
    if let Ok(text) = fs::read_to_string(&manifest_path) {
        let display = title_case_id(&id);
        let updated: Vec<String> = text
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("name =") || line.trim_start().starts_with("name=") {
                    format!("  name = \"{display}\",")
                } else {
                    line.to_string()
                }
            })
            .collect();
        let _ = fs::write(&manifest_path, updated.join("\n") + "\n");
    }

    Ok((id, dest))
}

/// Safely imports a `.tar.gz` theme package into `<workspace>/themes/<id>/`.
pub fn import_tarball(workspace: &Path, archive_path: &Path) -> Result<String, String> {
    let themes_dir = ensure_workspace(workspace)?;
    let bytes = fs::read(archive_path).map_err(|e| format!("Failed to read archive: {e}"))?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("Archive exceeds 16 MiB limit".into());
    }

    let staging = themes_dir.join(format!(".import-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let unpack: Result<PathBuf, String> = (|| {
        let gz = GzDecoder::new(bytes.as_slice());
        let mut tar = tar::Archive::new(gz);
        for item in tar.entries().map_err(|e| format!("Invalid tar.gz: {e}"))? {
            let mut file = item.map_err(|e| format!("Corrupt entry: {e}"))?;
            let kind = file.header().entry_type();
            if kind.is_symlink() || kind.is_hard_link() {
                return Err("Refusing archive containing links".into());
            }
            if !kind.is_file() && !kind.is_dir() {
                continue;
            }
            let rel = file.path().map_err(|e| e.to_string())?.into_owned();
            let mut clean = PathBuf::new();
            for comp in rel.components() {
                match comp {
                    Component::Normal(p) => clean.push(p),
                    Component::CurDir => {}
                    _ => return Err("Refusing unsafe path in archive".into()),
                }
            }
            if clean.as_os_str().is_empty() {
                continue;
            }
            let out = staging.join(&clean);
            if kind.is_dir() {
                fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            } else {
                if let Some(p) = out.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                file.unpack(&out).map_err(|e| e.to_string())?;
            }
        }
        if staging.join("theme.lua").is_file() {
            return Ok(staging.clone());
        }
        // Handle archives packed with a single top-level `<id>/theme.lua` folder.
        let mut subdirs = Vec::new();
        for entry in fs::read_dir(&staging).map_err(|e| e.to_string())?.flatten() {
            if entry.path().is_dir() {
                subdirs.push(entry.path());
            }
        }
        if subdirs.len() == 1 && subdirs[0].join("theme.lua").is_file() {
            return Ok(subdirs.remove(0));
        }
        Err("Archive does not contain a valid theme.lua".into())
    })();

    let extracted_root = match unpack {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    };

    let raw_name = if extracted_root != staging {
        extracted_root
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("imported-theme")
            .to_string()
    } else {
        archive_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("imported-theme")
            .trim_end_matches(".tar")
            .to_string()
    };
    let mut id = sanitize_theme_id(&raw_name).unwrap_or_else(|_| "imported-theme".into());
    if themes_dir.join(&id).exists() {
        let mut n = 2u32;
        while themes_dir.join(format!("{id}-{n}")).exists() {
            n += 1;
        }
        id = format!("{id}-{n}");
    }

    let final_dest = themes_dir.join(&id);
    copy_dir_recursive(&extracted_root, &final_dest)?;
    let _ = fs::remove_dir_all(&staging);
    Ok(id)
}
