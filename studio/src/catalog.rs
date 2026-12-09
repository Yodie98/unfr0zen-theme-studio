//! Live client for the official `unfr0zen/themes` marketplace catalog.
//!
//! Fetches `index.json` from GitHub Pages, loads circular PNG preview thumbnails,
//! and downloads + SHA-256-verifies + safely unpacks theme packages from GHCR.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const INDEX_URL: &str = "https://unfr0zen.github.io/themes/index.json";
const GHCR_TOKEN_URL: &str = "https://ghcr.io/token?service=ghcr.io&scope=repository:unfr0zen/themes:pull";
const MAX_PACKAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 4 * 1024 * 1024;
const MAX_FILES: usize = 256;

/// Known official theme IDs (fallback before catalog index loads or when offline).
const KNOWN_OFFICIAL_IDS: &[&str] = &["analog", "hyperdrive", "lcd", "nest-gen4", "orbit-grid", "pixel", "weather"];
/// Known community theme IDs shipped as examples or fallback.
const KNOWN_COMMUNITY_IDS: &[&str] = &["solstice"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeOrigin {
    Official,
    Community,
    Remix,
}

impl ThemeOrigin {
    pub fn label(self) -> &'static str {
        match self {
            Self::Official => "Official",
            Self::Community => "Community",
            Self::Remix => "Remix",
        }
    }
}

impl CatalogTheme {
    pub fn origin(&self) -> ThemeOrigin {
        if self.author.name.to_ascii_lowercase().contains("unfr0zen") {
            ThemeOrigin::Official
        } else {
            ThemeOrigin::Community
        }
    }

    /// Best-effort GitHub profile/organization URL for the theme author.
    pub fn author_url(&self) -> Option<String> {
        if let Some(url) = self.author.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
            return Some(url.to_string());
        }
        let lower = self.author.name.to_ascii_lowercase();
        if lower.contains("unfr0zen") {
            return Some("https://github.com/unfr0zen".to_string());
        }
        let handle = self.author.name.trim().trim_start_matches('@');
        if !handle.is_empty() && handle.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Some(format!("https://github.com/{handle}"));
        }
        None
    }

    /// GitHub source folder URL in the official `unfr0zen/themes` repository.
    pub fn source_url(&self) -> String {
        format!("https://github.com/unfr0zen/themes/tree/main/themes/{}", self.id)
    }
}

pub fn classify_local_theme(id: &str, catalog_themes: &[CatalogTheme]) -> ThemeOrigin {
    if let Some(entry) = catalog_themes.iter().find(|t| t.id == id) {
        return entry.origin();
    }
    if KNOWN_OFFICIAL_IDS.contains(&id) {
        ThemeOrigin::Official
    } else if KNOWN_COMMUNITY_IDS.contains(&id) {
        ThemeOrigin::Community
    } else {
        ThemeOrigin::Remix
    }
}

pub fn remove_local_theme(themes_root: &Path, id: &str) -> Result<(), String> {
    validate_id(id)?;
    let target = themes_root.join(id);
    if !target.is_dir() {
        return Err(format!("Theme '{id}' is not installed locally"));
    }
    std::fs::remove_dir_all(&target).map_err(|e| format!("Failed to remove '{id}': {e}"))
}

#[derive(Clone, Debug, Deserialize)]
pub struct CatalogAuthor {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CatalogTheme {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: CatalogAuthor,
    pub license: String,
    pub description: String,
    pub preview: String,
    pub url: String,
}

#[derive(Deserialize)]
struct CatalogIndex {
    themes: Vec<CatalogTheme>,
}

#[derive(Deserialize)]
struct GhcrToken {
    token: String,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .user_agent(concat!("unfr0zen-theme-studio/", env!("CARGO_PKG_VERSION")))
        .build()
}

pub fn fetch_index() -> Result<Vec<CatalogTheme>, String> {
    let resp = agent()
        .get(INDEX_URL)
        .call()
        .map_err(|e| format!("Failed to reach unfr0zen/themes catalog: {e}"))?;
    let parsed: CatalogIndex = resp.into_json().map_err(|e| format!("Invalid catalog JSON: {e}"))?;
    Ok(parsed.themes)
}

pub fn fetch_preview_rgba(url: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let resp = agent().get(url).call().map_err(|e| format!("Preview fetch failed: {e}"))?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take((MAX_PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Preview read failed: {e}"))?;
    if bytes.len() > MAX_PREVIEW_BYTES {
        return Err("Preview image exceeds size limit".into());
    }
    let img = image::load_from_memory(&bytes).map_err(|e| format!("Invalid preview PNG: {e}"))?;
    let resized = img.resize_exact(168, 168, image::imageops::FilterType::Lanczos3).to_rgba8();
    Ok((resized.width(), resized.height(), resized.into_raw()))
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || matches!(id, "common" | "stock" | ".marketplace")
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!("Refusing unsafe theme id '{id}'"));
    }
    Ok(())
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads a catalog theme package, verifies its SHA-256 digest, and unpacks it
/// atomically into `themes_root/<id>`.
pub fn download_theme(entry: &CatalogTheme, themes_root: &Path) -> Result<PathBuf, String> {
    validate_id(&entry.id)?;
    let http = agent();

    let mut req = http.get(&entry.url);
    if entry.url.starts_with("https://ghcr.io/") {
        let tok: GhcrToken = http
            .get(GHCR_TOKEN_URL)
            .call()
            .map_err(|e| format!("Failed to get GHCR pull token: {e}"))?
            .into_json()
            .map_err(|e| format!("Invalid GHCR token response: {e}"))?;
        req = req.set("Authorization", &format!("Bearer {}", tok.token));
    }

    let resp = req.call().map_err(|e| format!("Download failed for '{}': {e}", entry.id))?;
    let mut tarball = Vec::new();
    resp.into_reader()
        .take((MAX_PACKAGE_BYTES + 1) as u64)
        .read_to_end(&mut tarball)
        .map_err(|e| format!("Failed to read package stream: {e}"))?;
    if tarball.len() > MAX_PACKAGE_BYTES {
        return Err("Package exceeds 16 MiB limit".into());
    }

    if let Some((_, expected_sha)) = entry.url.rsplit_once("sha256:") {
        let expected = expected_sha.split('?').next().unwrap_or(expected_sha);
        let actual = hex_sha256(&tarball);
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!("SHA-256 mismatch for '{}' (expected {expected}, got {actual})", entry.id));
        }
    }

    std::fs::create_dir_all(themes_root).map_err(|e| e.to_string())?;
    let staging = themes_root.join(format!(".{}.downloading", entry.id));
    let dest = themes_root.join(&entry.id);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let unpack_result: Result<(), String> = (|| {
        let gz = GzDecoder::new(tarball.as_slice());
        let mut archive = tar::Archive::new(gz);
        let entries = archive.entries().map_err(|e| format!("Corrupt tar archive: {e}"))?;
        let mut count = 0usize;
        for item in entries {
            let mut file = item.map_err(|e| format!("Corrupt tar entry: {e}"))?;
            let kind = file.header().entry_type();
            if kind.is_symlink() || kind.is_hard_link() {
                return Err("Refusing archive containing links".into());
            }
            if !kind.is_file() && !kind.is_dir() {
                continue;
            }
            let rel = file.path().map_err(|e| format!("Invalid entry path: {e}"))?.into_owned();
            let mut clean = PathBuf::new();
            for comp in rel.components() {
                match comp {
                    Component::Normal(part) => clean.push(part),
                    Component::CurDir => {}
                    Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                        return Err(format!("Refusing unsafe archive path: {}", rel.display()));
                    }
                }
            }
            if clean.as_os_str().is_empty() {
                continue;
            }
            let out_path = staging.join(&clean);
            if kind.is_dir() {
                std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
            } else {
                count += 1;
                if count > MAX_FILES {
                    return Err("Archive exceeds file count limit".into());
                }
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                file.unpack(&out_path).map_err(|e| format!("Failed to extract {}: {e}", clean.display()))?;
            }
        }
        if !staging.join("theme.lua").is_file() {
            return Err("Downloaded archive does not contain theme.lua".into());
        }
        Ok(())
    })();

    if let Err(err) = unpack_result {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(err);
    }

    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| format!("Failed to replace existing theme: {e}"))?;
    }
    std::fs::rename(&staging, &dest).map_err(|e| format!("Failed to install theme: {e}"))?;
    Ok(dest)
}
