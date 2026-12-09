# AI Agent Guide — Designing Themes with unfr0zen Theme Studio

You are working in an **unfr0zen Theme Studio** workspace to design, live-preview, visually verify, and deploy custom Lua home screen themes for Nest Learning Thermostats running stock **[unfr0zen](https://github.com/unfr0zen/unfr0zen)**.

---

## 1. Studio CLI & Live Window Control

> **IMPORTANT — Keep the user's Studio window live:** Immediately run `<studio> ctl --theme <id>` right after creating or switching to a theme so the user sees every edit hot-reload live in the open Studio window. (`<studio> new <id>` also attempts to switch an open Studio window automatically.)

Locate the `unfr0zen-theme-studio` executable (either passed in the user's prompt, at `./.studio/bin/unfr0zen-theme-studio`, `./run.sh` / `.\run.ps1`, or `/Applications/unfr0zen Theme Studio.app/Contents/MacOS/unfr0zen-theme-studio`). Let `<studio>` denote that binary path.

### Workspace & Scaffolding Commands
```sh
# Initialize a workspace folder (writes AGENTS.md, themes/common/, themes/starter/)
<studio> init [workspace-dir]

# Create a new custom theme in themes/<id>/ (from starter, or --from <existing-theme>)
<studio> new <id> [--from <base-id>] [--workspace <dir>]

# Launch the interactive GUI window in the background
<studio> [theme-id] [--workspace <dir>]
```

### Live GUI Control (`ctl`) — Drive the User's Open Window
While the Studio window is open, use `ctl` to switch themes, test modes/weather/generations live on the user's screen, capture screenshots, and check live frame times or Lua errors:
```sh
# Switch the open window to your theme and test different presets / display sizes
<studio> ctl --theme <id> --preset heating --gen 480
<studio> ctl --preset cooling
<studio> ctl --preset rainy-night --unit C --gen 320
<studio> ctl --ring +2

# Presets: heating, heat-idle, cooling, heat-cool, eco, off, rainy-night, snowy-day, storm, locked, missing
# Fine-grained overrides: --mode <heat|cool|heat-cool|eco|off> --hvac <idle|heating|cooling> --condition <name>
# Pages: --page <studio|catalog>

# Capture a live screenshot of the Studio window or inspect current render status / errors
<studio> ctl --screenshot previews/<id>-window.png
<studio> ctl --status
```

### Headless Verification & Rendering
```sh
# Validate manifest, file limits, and all 12 stock scenes at BOTH 320px and 480px
<studio> check <id>

# Render a 2x2 circular showcase PNG (Heating, Cooling, Eco, Heat-Cool + rain)
<studio> grid <id> previews/<id>-showcase.png

# Render a single 480x480 circular snapshot PNG
<studio> snapshot <id> previews/<id>-heat.png heat 14 heating 0 partlycloudy
```

---

## 2. Recommended AI Design Loop

If the user pasted a setup or handoff prompt without a design spec yet, **read this guide, inspect the current workspace/theme files and live Studio status (`ctl --status`), and ask what style, colors, layout, or changes they want before writing any Lua**.

1. **Scaffold:** When the user gives a theme name and idea, run `<studio> new <id>` (lowercase ASCII letters, digits, `-`, `_` only) if the folder does not already exist. Inspect `themes/starter/` (minimal template) or cached catalog themes for patterns.
2. **Keep Studio visible:** Ensure the Studio GUI is running and switch it to `<id>` via `<studio> ctl --theme <id>`. Studio auto-reloads within 250 ms on every file save.
3. **Iterate & self-verify visually:**
   - Run `<studio> check <id>` after edits to catch any Lua or bounds error across all 12 scenes (320px & 480px).
   - Walk the live window through key states (`heating`, `cooling`, `heat-cool`, `eco`, `off`, `rainy-night`, `320`px) using `<studio> ctl`, and render `<studio> grid <id> previews/<id>-showcase.png` — **open and visually inspect the PNG** to verify typography, alignment, contrast, and spacing.
4. **Deploy over SSH (only when the user asks):** The user can click **Deploy & Activate** in the **Advanced** tab, or use `./deploy.sh <id> root@<thermostat-ip>`.
5. **Submit to the official catalog (when the user wants to share it):**
   Follow [unfr0zen/themes — Contribute a theme](https://github.com/unfr0zen/themes#contribute-a-theme) and [`metadata.schema.json`](https://github.com/unfr0zen/themes/blob/main/metadata.schema.json):
   - Keep the theme self-contained (`common:` modules + its own files only; allowed extensions: `.lua`, `.ttf`, `.otf`, `.png`, `.txt`, `.md`, `LICENSE`, `COPYING`, and `metadata.json`).
   - Add `LICENSE`, font/asset license files (e.g. `OFL-*.txt`), and `metadata.json` (`schema: 1`, `id`, `name`, `version: "0.1.0"`, `api: 1`, `author`, SPDX `license` such as `"MIT AND OFL-1.1"`, `description`, optional 12-language `translations`).
   - Validate in a fork of `unfr0zen/themes` with `python3 scripts/catalog.py validate`, `versions`, and `previews --renderer /path/to/unfr0zen`.

---

## 3. Theme Structure & Stock `unfr0zen` Sandbox Rules

```text
themes/<id>/
  theme.lua      manifest (required, <= 256 KiB): name, api = 1, design = 480, fonts, draw
  home.lua       rendering logic (by convention)
  palette.lua    colors, layout coordinates, timings (by convention)
  fonts/         open-licensed TTF/OTF fonts + license file (e.g. OFL-*.txt)
```

- **Lua 5.1 sandbox:** Only `table`, `string`, `math` (`no io`, `os`, `load`, `dofile`).
- Wrap user-visible strings in `tr("...")`.
- Shared helpers: `require("common:anim")`, `require("common:color")`, `require("common:geom")`, `require("common:thermostat")`.
- **Coordinates:** Square `0..design` (default `480×480`), center `(design/2, design/2)`, clipped to a circle of radius `design/2`. Angles are degrees clockwise from 12 o'clock. Scales automatically to both **480×480** (Gen 3) and **320×320** (Gen 1/2/E).

## 4. Hardware Performance Rules (ARMv7 Thermostat Budget)

- **Never animate font sizes per frame** — fractional font sizes force FreeType re-rasterization stutter.
- **Cache static/slow layers:** `gfx:layer(name, key, fn, w, h)` + `gfx:paint_layer(name, tint)` with a fixed set of layer names.
- **Use `gfx:radial_glow` inside a cached layer** for smooth ambient glows (avoid stacked circles).
- **Keep filled polygons convex** (concave polygons trigger costly stencil passes).
- **Batch strokes & particles:** `gfx:lines(segs, width, color)` and `gfx:warp_layer` with cached sprites.
- **Stop at rest:** return `false` from `draw(gfx, ui)` when idle and schedule `gfx:wake(thermostat.next_minute(ui.clock))`.

## 5. Available Stock Data in `ui`

- `ui.now`, `ui.dial.size`, `ui.dial.px`, `ui.dial.scale`, `ui.changed.turned`, `ui.changed.target`, `ui.changed.screen`, `ui.fan_on`
- `ui.thermostat`: `target`, `current` (active selected sensor: backplate, Nest sensor, or external), `min`, `max`, `unit` (`"F"` / `"C"`), `mode` (`"heat"`, `"cool"`, `"heat-cool"`, `"eco"`, `"off"`), `hvac` (`"idle"`, `"heating"`, `"cooling"`), `low`, `high`, `range` (`"low"` / `"high"` / `nil`), `range_editing`, `humidity`, `eco`, `leaf_on`, `nudge`, `time_to_target`, `can_heat`, `can_cool`, `stage`, `aux`, `emergency`, `alt`, `preconditioning`, `sunblock`, `safety`, `outdoor`, `weather_image`
- `ui.clock`: `hour`, `minute`, `second`, `weekday`, `twelve_hour`, `epoch`, `utc_offset`
- `ui.nest.device`: raw device bucket (`away_temperature_low/high`, `away_temperature_*_enabled`, `lower/upper_safety_temp*`, `temperature_lock`, …)
- `ui.nest.shared`: raw shared bucket (`current_temperature`, `target_temperature`, `hvac_*_state`, …)
- `ui.nest.weather`: `temp_c`, `humidity`, `condition`, `sunrise`, `sunset`, `forecast.hourly[]`, `forecast.daily[]` (`temp_high_c`, `temp_low_c`)

Always handle missing optional data (`humidity`, `weather`, `forecast`, Eco/Safety limits) gracefully.
