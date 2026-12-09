# unfr0zen Theme Studio

A standalone desktop app, theme catalog, SSH deployer, and AI-controllable workshop for **[unfr0zen](https://github.com/unfr0zen/unfr0zen)** Nest thermostats on **macOS, Windows, and Linux**.

It embeds `unfr0zen`'s exact `nestlocal-theme` Lua 5.1 sandbox and software renderer (`tiny-skia` + `fontdue`) — so what you preview on your desktop is pixel-for-pixel what renders on your thermostat.

![unfr0zen Theme Studio](assets/studio-screenshot.png)

---

## Two Ways to Start (No Git or Rust Required)

### Option 1 — Download the Desktop App (Browse, Preview, Deploy, or Build with AI)

Grab the latest installer from **[GitHub Releases](https://github.com/Yodie98/unfr0zen-theme-studio/releases/latest)**:

- **macOS (Apple Silicon):** `unfr0zen-Theme-Studio-macos-arm64.dmg`
- **macOS (Intel):** `unfr0zen-Theme-Studio-macos-x86_64.dmg`
- **Windows (`x86_64`):** `unfr0zen-theme-studio-windows-x86_64.exe`
- **Linux (`x86_64`):** `unfr0zen-theme-studio-linux-x86_64.tar.gz`

> **First-open note (unsigned builds):** On macOS, if Gatekeeper blocks the app, run `xattr -cr "/Applications/unfr0zen Theme Studio.app"` once (or Right-click → Open). On Windows SmartScreen, click **More info → Run anyway**.

When opened standalone, Studio automatically creates a clean workspace at `~/Documents/unfr0zen-themes/` (with `AGENTS.md`, `themes/common/`, and `themes/starter/`). Browse the **Catalog**, preview any Official or Community theme on the live Nest dial, push straight to your thermostat over SSH, or click **`+ New Theme`** / **`Remix`** to create a custom dial and copy a ready-to-paste prompt for your AI coding agent.

---

### Option 2 — Paste One Prompt into Your AI Coding Agent

Open an empty folder in Claude Code, Cursor, Codex, Antigravity, or any coding agent and paste this prompt verbatim (no editing or placeholders needed) — the agent will download the prebuilt app for your OS, initialize the workspace, read `AGENTS.md`, launch Studio, and ask what you want to create:

```text
Download the latest prebuilt unfr0zen-theme-studio release binary for my OS from https://github.com/Yodie98/unfr0zen-theme-studio/releases/latest into ./.studio/bin/ (using unfr0zen-theme-studio-macos-arm64.tar.gz, unfr0zen-theme-studio-macos-x86_64.tar.gz, unfr0zen-theme-studio-linux-x86_64.tar.gz, or unfr0zen-theme-studio-windows-x86_64.exe). Run `init .` with that binary to initialize this folder, read the generated AGENTS.md, and launch it with `--workspace .` in the background. Don't create a theme yet — once you've verified everything is ready and the Studio window is open, summarize the workspace and ask what theme I'd like to design.
```

---

## Highlights

- **Two-Page `Studio` + `Catalog` Experience:**
  - **Catalog:** Browse live Official and Community themes from [`unfr0zen/themes`](https://github.com/unfr0zen/themes) with clickable GitHub author & `Source ↗` links, filter by `Official` / `Community` / `Ready`, import `.tar.gz` bundles, preview cleanly from cache without cluttering your workspace, or click **`Remix`** to fork any dial into your workspace.
  - **Studio:** Live 250 ms hot-reload, **Gen 3 (480px · 60 FPS)** & **Gen 1 / 2 / E (320px · 30 FPS)** hardware refresh matching with live **ARMv7 frame-budget badge**, all modes (`Heat`, `Cool`, `Heat·Cool`, `Eco`, `Off`), all 15 Home Assistant weather conditions, clock & status flags, SSH deploy, `.tar.gz` export, and 12-scene validator.
- **Full AI Agent Live Control (`ctl`):** AI agents can drive the open Studio window in real time (`ctl --theme ... --preset rainy-night --gen 320 --ring +2 --screenshot ...`) with live chained **AI activity pills** in the top bar while reading back frame times and Lua errors.
- **Origin Badges:** Every theme is tagged **`Official`**, **`Community`**, or **`Remix`** automatically.

---

## CLI Reference (Built into the App Binary)

```sh
# Initialize a theme workspace (writes AGENTS.md, themes/common/, themes/starter/)
unfr0zen-theme-studio init [dir]

# Create a new custom theme (from starter, or remix an existing theme)
unfr0zen-theme-studio new my-dial
unfr0zen-theme-studio new my-remix --from solstice

# Drive a running Studio window live
unfr0zen-theme-studio ctl --theme my-dial --preset cooling --gen 320
unfr0zen-theme-studio ctl --status

# Validate all 12 stock scenes across both 320px and 480px
unfr0zen-theme-studio check my-dial

# Render circular showcase grid or single snapshot PNG
unfr0zen-theme-studio grid my-dial previews/my-dial-showcase.png
unfr0zen-theme-studio snapshot my-dial previews/heat.png heat 14 heating 0 partlycloudy
```

*(Building from source is also supported anytime via `./run.sh` on macOS/Linux or `.\run.ps1` on Windows.)*

---

## Submit Your Theme to the Official Catalog

Once your custom theme passes `check` and looks great on your thermostat, share it so anyone running `unfr0zen` can install it from Home Assistant:

1. Follow **[Contribute a theme](https://github.com/unfr0zen/themes#contribute-a-theme)** in [`unfr0zen/themes`](https://github.com/unfr0zen/themes).
2. Add a `LICENSE` (plus font/asset licenses) and a [`metadata.json`](https://github.com/unfr0zen/themes/blob/main/metadata.schema.json) (see `themes/solstice/metadata.json` for a complete example).
3. Open a pull request — CircleCI validates and renders your theme across every state, and merged themes are automatically signed and published to the marketplace.
