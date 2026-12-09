<div align="center">

<img src="assets/icon.png?v=0.2.0" alt="unfr0zen Theme Studio" width="128">

# unfr0zen Theme Studio

**Design, live-preview, validate, and deploy custom Lua home screen themes for Nest Learning Thermostats running [unfr0zen](https://github.com/unfr0zen/unfr0zen) — pixel-for-pixel on macOS, Windows, and Linux.**

[![GitHub Release](https://img.shields.io/github/v/release/Yodie98/unfr0zen-theme-studio?color=f38020)](https://github.com/Yodie98/unfr0zen-theme-studio/releases/latest)
[![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-27272a)](#download)
[![Themes Catalog](https://img.shields.io/badge/catalog-unfr0zen%2Fthemes-06b6d4)](https://github.com/unfr0zen/themes)
[![License](https://img.shields.io/github/license/Yodie98/unfr0zen-theme-studio)](LICENSE)

**[Download](#download) · [Design with AI](#design-with-ai) · [Supported Thermostats](#supported-thermostats) · [CLI](#cli) · [Submit a Theme](#submit-to-the-official-catalog)**

</div>

<p align="center">
  <img src="assets/studio-screenshot.png?v=0.3.0" width="100%" alt="unfr0zen Theme Studio live preview and simulator">
</p>
<p align="center">
  <img src="assets/catalog-screenshot.png?v=0.3.0" width="100%" alt="unfr0zen Theme Studio Catalog browsing official and community themes">
</p>
<p align="center">
  <img src="assets/device-screenshot.png?v=0.3.0" width="100%" alt="unfr0zen Theme Studio Device console managing a live Nest thermostat">
</p>

Embeds `unfr0zen`'s exact `nestlocal-theme` Lua 5.1 sandbox and software renderer (`tiny-skia` + `fontdue`). What you preview on your desktop is pixel-for-pixel what renders on your thermostat — with 250 ms hot-reload, hardware refresh-rate matching, live ARMv7 frame-budget warnings, and one-click SSH deploy.

---

## Download

Grab the latest standalone build from **[GitHub Releases](https://github.com/Yodie98/unfr0zen-theme-studio/releases/latest)** — no Git or Rust required:

| Platform | Package |
| --- | --- |
| **macOS (Apple Silicon)** | `unfr0zen-Theme-Studio-macos-arm64.dmg` |
| **macOS (Intel)** | `unfr0zen-Theme-Studio-macos-x86_64.dmg` |
| **Windows (`x86_64`)** | `unfr0zen-theme-studio-windows-x86_64.exe` |
| **Linux (`x86_64`)** | `unfr0zen-theme-studio-linux-x86_64.tar.gz` |

When opened standalone, Studio automatically creates a clean workspace folder for your custom themes and `AGENTS.md`, while Catalog themes download into your OS cache so browsing never clutters your workspace:

| OS | Default Workspace | Catalog Cache |
| --- | --- | --- |
| **macOS** | `~/Documents/unfr0zen-themes` | `~/Library/Caches/unfr0zen-theme-studio/catalog` |
| **Windows** | `%USERPROFILE%\Documents\unfr0zen-themes` | `%LOCALAPPDATA%\unfr0zen-theme-studio\cache\catalog` |
| **Linux** | `~/Documents/unfr0zen-themes` *(or `~/unfr0zen-themes`)* | `$XDG_CACHE_HOME/unfr0zen-theme-studio/catalog` *(or `~/.cache/…`)* |

*(Passing `--workspace <dir>` or running `init .` inside a project folder uses that folder instead.)*

<details>
<summary>First-open notes (unsigned macOS / Windows builds) and building from source</summary>

- **macOS:** Builds are ad-hoc signed (not Apple-notarized). If Gatekeeper blocks the app on first launch, clear the quarantine attribute once:
  ```sh
  xattr -dr com.apple.quarantine "/Applications/unfr0zen Theme Studio.app"
  ```
  (or allow it under **System Settings → Privacy & Security**). For a downloaded CLI binary, run `xattr -d com.apple.quarantine <binary>`.
- **Windows:** Clear the downloaded file's Mark-of-the-Web in PowerShell once:
  ```powershell
  Unblock-File .\unfr0zen-theme-studio-windows-x86_64.exe
  ```
  (or on SmartScreen, click **More info → Run anyway**).
- **Build from source:** Requires Node.js 22+ and Rust. Clone with submodules (`git clone --recurse-submodules`), then run:
  ```sh
  (cd studio-ui && npm ci && npm run build) && cargo run --release --manifest-path studio/Cargo.toml
  ```

</details>

---

## Design with AI

Studio includes a zero-port live IPC layer (`ctl`) so any coding agent can scaffold a theme, drive your open Studio window across modes, weather, and display sizes, inspect frame times and Lua errors, and capture screenshots while you watch each step appear as live **AI activity pills** in the top bar.

Open an empty folder in **Claude Code, Cursor, Codex, Antigravity**, or your preferred coding agent and paste this prompt verbatim (no editing or placeholders required):

```text
Install or locate the latest unfr0zen Theme Studio release from https://github.com/Yodie98/unfr0zen-theme-studio/releases/latest for my OS:
- macOS: if "/Applications/unfr0zen Theme Studio.app" is not installed yet, download unfr0zen-Theme-Studio-macos-arm64.dmg (Apple Silicon) or unfr0zen-Theme-Studio-macos-x86_64.dmg (Intel), mount it with `hdiutil attach -nobrowse`, copy "unfr0zen Theme Studio.app" to /Applications/, detach the DMG, and clear quarantine with `xattr -dr com.apple.quarantine "/Applications/unfr0zen Theme Studio.app"`. Use "/Applications/unfr0zen Theme Studio.app/Contents/MacOS/unfr0zen-theme-studio" for CLI commands and `open -a "/Applications/unfr0zen Theme Studio.app" --args --workspace <dir>` to launch the window.
- Windows: download unfr0zen-theme-studio-windows-x86_64.exe into ./.studio/bin/ and run `Unblock-File` on it.
- Linux: download and extract unfr0zen-theme-studio-linux-x86_64.tar.gz into ./.studio/bin/.

If the current directory is my home directory, create and use `./unfr0zen-themes` as the workspace instead of `.`. Run `init` on the workspace folder, read the generated AGENTS.md, and open Studio on that workspace. Don't create a theme yet — once you've verified everything is ready and the Studio window is open, summarize the workspace and ask what theme I'd like to design.
```

> [!TIP]
> Already using the desktop app? Click **`+ New Theme`** or **`Remix Theme`** on any Official or Community dial to fork it into your workspace and copy a ready-to-paste AI handoff prompt tailored to that exact theme.

---

## Supported Thermostats

Studio mirrors both Nest display resolutions and frame-rate budgets so you catch layout scaling or ARMv7 performance issues before deploying:

| Device | Codename | Resolution | Target Refresh | Frame Budget | Live Preview & SSH Deploy |
| --- | --- | :---: | :---: | :---: | :---: |
| Nest Learning Thermostat (3rd gen) | `diamond3` | `480×480` | `60 FPS` (GLES2) | `16.7 ms` | ✅ |
| Nest Learning Thermostat (2nd gen) | `j49` | `320×320` | `30 FPS` (CPU) | `33.3 ms` | ✅ |
| Nest Learning Thermostat (1st gen) | `diamond` | `320×320` | `30 FPS` (CPU) | `33.3 ms` | ✅ |
| Nest Thermostat E | `onyx` | `320×320` | `30 FPS` (CPU) | `33.3 ms` | ✅ |

---

## What's Inside

- **Studio:** Built with **Tauri v2 + `shadcn/ui`**, featuring live 250 ms hot-reload, **Match Nest (60 / 30 FPS)** pacing, live **ARMv7 frame-budget badge** (`OK` / `Heavy` / `Over budget`), configurable **Auto Leaf thresholds**, smart mode/HVAC presets, all 15 Home Assistant weather conditions, interactive ring turning, 12-scene validator, `.tar.gz` export, and one-click AI prompt copy on remixes.
- **Catalog:** Browse live Official and Community themes from [`unfr0zen/themes`](https://github.com/unfr0zen/themes) with clickable GitHub author and `Source ↗` links, filter by `Official` / `Community` / `Ready`, import `.tar.gz` bundles, preview cleanly from cache, **`Remix`** any dial into your workspace, or **`Deploy`** directly to an online thermostat.
- **Device:** Multi-thermostat tabs with sleep-aware snapshot caching and **`Wait for Wake (60s)`** detection, live 4-card telemetry (**Indoor**, **Target**, **Humidity**, **Outdoor** + battery voltage), hardware & firmware specs with official **`unfr0zen` OTA update checker**, safe **Config Backup** and **Redacted Diagnostic Report**, service controls (`Restart nestlocal`), on-device theme manager (`Activate` / `Stock` / `Delete`), and a filterable `nestlocal.log` console.
- **Deploying to Your Thermostat (SSH):** Defaults to `root` / `unfr0zen` on port `22` (with optional custom credentials). Deploying copies your theme to `/media/scratch/.unfr0zen/themes/<id>` and reloads live — no reboot or reflashing. Once deployed, it automatically appears in the **Nest screen's Theme menu** as well as your **Home Assistant theme selector (MQTT, Zigbee, or Matter)**.

---

## CLI

The desktop app binary doubles as a headless CLI for scripting, CI checks, and live AI control:

```sh
# Initialize a theme workspace (writes AGENTS.md, themes/common/, themes/starter/)
unfr0zen-theme-studio init [dir]

# Create a new theme (auto-switches an open Studio window to it)
unfr0zen-theme-studio new my-dial
unfr0zen-theme-studio new my-remix --from solstice

# Drive a running Studio window live
unfr0zen-theme-studio ctl --theme my-dial --preset cooling --gen 320
unfr0zen-theme-studio ctl --status

# Validate all 12 stock scenes across both 320px and 480px
unfr0zen-theme-studio check my-dial

# Render a 2×2 circular showcase grid or single snapshot PNG
unfr0zen-theme-studio grid my-dial previews/my-dial-showcase.png
unfr0zen-theme-studio snapshot my-dial previews/heat.png heat 14 heating 0 partlycloudy
```

<details>
<summary>All live <code>ctl</code> flags and scene presets</summary>

| Flag | Values |
| --- | --- |
| `--theme <id>` | Switch the open Studio window to a workspace or cached theme |
| `--preset <name>` | `heating`, `heat-idle`, `cooling`, `heat-cool`, `eco`, `off`, `rainy-night`, `snowy-day`, `storm`, `locked`, `missing` |
| `--mode <m>` | `heat`, `cool`, `heat-cool`, `eco`, `off` |
| `--hvac <h>` | `idle`, `heating`, `cooling` |
| `--unit <F\|C>` | Display unit (`F` or `C`) |
| `--gen <480\|320>` | Display generation (`480` for Gen 3, `320` for Gen 1/2/E) |
| `--condition <c>` | Any of the 15 Home Assistant weather conditions (e.g. `sunny`, `rainy`, `snowy`, `lightning-rainy`, `fog`) |
| `--ring <±N>` | Simulate turning the Nest ring by `N` steps (e.g. `+2`, `-3`) |
| `--page <studio\|catalog>` | Switch active page |
| `--screenshot <out.png>` | Capture the current dial render to PNG |
| `--reload` / `--status` | Force reload or print current JSON render state & errors |

</details>

---

## Submit to the Official Catalog

Once your custom theme passes `check` and looks great on your thermostat, share it so anyone running `unfr0zen` can install it from Home Assistant:

1. Follow **[Contribute a theme](https://github.com/unfr0zen/themes#contribute-a-theme)** in [`unfr0zen/themes`](https://github.com/unfr0zen/themes).
2. Add a `LICENSE` (plus font/asset licenses) and a [`metadata.json`](https://github.com/unfr0zen/themes/blob/main/metadata.schema.json) (see `themes/solstice/metadata.json` for a complete example).
3. Open a pull request — CircleCI validates and renders your theme across every state, and merged themes are automatically signed and published to the marketplace.

---

<sub>Community-built companion tool for <a href="https://github.com/unfr0zen/unfr0zen">unfr0zen</a>, embedding its <code>nestlocal-theme</code> Lua runtime and software renderer.</sub>
