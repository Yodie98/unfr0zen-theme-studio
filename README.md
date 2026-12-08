# unfr0zen Theme Studio

An interactive, hot-reloading desktop studio and AI-friendly workshop for building and deploying custom Lua home screen themes for **[unfr0zen](https://github.com/unfr0zen/unfr0zen)** Nest thermostats on **macOS, Linux, and Windows**.

It embeds `unfr0zen`'s exact `nestlocal-theme` Lua 5.1 sandbox and software renderer (`tiny-skia` + `fontdue`) — so what you preview on your desktop is pixel-for-pixel what renders on your thermostat.

![unfr0zen Theme Studio](assets/studio-screenshot.png)

---

## Fastest Start: Copy This Prompt to Your AI Agent

**No Rust required** — `./run.sh` and `.\run.ps1` automatically download the prebuilt binary for macOS, Linux, or Windows (and fall back to `cargo` if you want to build from source). Copy this block and paste it into Claude Code, Cursor, Codex, Antigravity, or any coding agent to set everything up and launch Studio:

```text
Clone https://github.com/Yodie98/unfr0zen-theme-studio.git with --recursive, read AGENTS.md to learn the unfr0zen theme API and workflow, and launch unfr0zen Theme Studio in the background (`./run.sh` on macOS/Linux or `.\run.ps1` on Windows). Don't create a theme yet — once the studio window is open and everything is ready, let me know and ask what theme I'd like to build.
```

Once Studio is open, you can also copy ready-made **New Theme** and **Edit Theme** prompts directly from the **Advanced** tab.

---

## Features

- **Live hot-reload:** Save any `.lua` file and the circular Nest dial updates automatically within 250 ms.
- **Both Nest display sizes:** Switch between **Gen 3 (480px)** and **Gen 1 / 2 / E (320px)** live from the top bar.
- **Complete stock `unfr0zen` simulator:** Organized across three clean tabs:
  - **General:** Mode (`Heat`, `Cool`, `Heat·Cool`, `Eco`, `Off`), HVAC activity, Target / Heat-Cool range & dial focus, Indoor temp, Humidity, Time to target, and Outdoor Weather (all 15 HA conditions + `none`, temp, humidity, forecast).
  - **System:** Clock (`12h` / `24h`, live/manual, Dawn/Noon/Dusk/Night), Status flags (`Leaf`, `Fan`, `Early-On`, `Sunblock`, `Aux Heat`, `Emergency`, `PIN Lock`), Eco & Safety limits, and collapsible Wiring & Multi-Stage options.
  - **Advanced:** Push & activate themes straight to your Nest over **SSH**, test SSH connectivity, switch back to the Stock dial, run the built-in 12-scene validator (at both 320px & 480px), export circular PNGs, 2×2 showcase grids, or `.tar.gz` bundles with a native Save dialog, and copy AI agent prompts.
- **Built for stock `unfr0zen` & `unfr0zen/themes`:** Every theme you build works on stock `unfr0zen` out of the box and can be submitted directly to the [community theme catalog](https://github.com/unfr0zen/themes).
- **Side-by-side Custom + Built-in browsing:** Compare your custom `themes/` folder against `unfr0zen`'s built-in reference themes.

---

## Manual Quickstart

Works out of the box on macOS, Linux, and Windows via [prebuilt binaries](https://github.com/Yodie98/unfr0zen-theme-studio/releases) (or builds from source automatically if [Rust](https://rustup.rs/) is installed).

```sh
git clone --recursive https://github.com/Yodie98/unfr0zen-theme-studio.git
cd unfr0zen-theme-studio

# macOS / Linux
./run.sh solstice

# Windows (PowerShell)
.\run.ps1 solstice
```

### CLI Commands

```sh
# Launch interactive Studio on a specific theme
./run.sh starter

# Validate a theme across 12 stock scenes at both 320px and 480px
./run.sh --check solstice

# Render a 2x2 showcase grid PNG
./run.sh --grid solstice previews/solstice-showcase.png

# Render a single circular snapshot PNG
./run.sh --snapshot solstice previews/heat.png heat 14 heating 0 partlycloudy

# Preview themes from another directory
./run.sh --themes-dir /path/to/my/themes
```

### Deploying to a Thermostat (SSH)

Use the **Advanced** tab inside Studio, or run the CLI script:

```sh
./deploy.sh solstice root@<thermostat-ip>
# or set NEST_HOST=root@<thermostat-ip> (optional: NEST_SSH_PASS=...)
```

Copies the theme atomically to `/media/scratch/.unfr0zen/themes/<id>` and triggers an immediate live reload on the thermostat.

---

## Included Themes

- **`themes/starter/`** — Minimal ~150-line template covering every stock thermostat mode, ring turn, humidity, clock, and layer caching.
- **`themes/solstice/`** — Dark obsidian climate dial with subtle mode-tinted atmosphere, smooth heating and cooling animations, turn-revealed tick scale, Eco `MIN`/`MAX` + Safety limits, bespoke vector weather glyphs, animated rain/snow/lightning, outdoor thermal range bar, and Leaf/PIN Lock indicators (also published in [unfr0zen/themes](https://github.com/unfr0zen/themes)).

---

## Submit Your Theme to the Official Catalog

Once your theme passes `--check` and looks great on your thermostat, you can share it so anyone running `unfr0zen` can install it straight from Home Assistant:

1. Follow the **[Contribute a theme](https://github.com/unfr0zen/themes#contribute-a-theme)** guide in [`unfr0zen/themes`](https://github.com/unfr0zen/themes).
2. Add a `LICENSE` (plus font/asset licenses) and a [`metadata.json`](https://github.com/unfr0zen/themes/blob/main/metadata.schema.json) (see `themes/solstice/metadata.json` for a complete example).
3. Open a pull request — CircleCI validates and renders your theme across every state, and merged themes are automatically signed and published to the marketplace.
