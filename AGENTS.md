# AI Agent Guide — Designing Themes with unfr0zen Theme Studio

This repository lets you design, live-preview, visually verify, and SSH-deploy custom Lua home screen themes for stock **[unfr0zen](https://github.com/unfr0zen/unfr0zen)** Nest thermostats using the exact `nestlocal-theme` rendering engine.

## Workflow (Follow This Loop)

1. **Create or select a theme folder** under `themes/<id>/` (lowercase ASCII letters, digits, `-`, `_` only; copy `themes/starter/` as a clean starting point, or inspect `themes/solstice/` and `vendor/unfr0zen/crates/nestlocal/themes/` for advanced patterns).
2. **Launch unfr0zen Theme Studio in the background** so the user can interactively test every mode, ring step, display size (`Gen 3 (480px)` / `Gen 1 / 2 / E (320px)`), weather condition, and flag live:
   ```sh
   ./run.sh <id>        # macOS / Linux
   .\run.ps1 <id>       # Windows (PowerShell)
   ```
   Studio hot-reloads automatically within 250 ms whenever you edit any file in `themes/<id>/`.
3. **Iterate & self-verify visually:**
   - Validate all 12 stock scenes (Heating °F/°C, Cooling, Heat-Cool range pick, Eco °F/°C, Off + safety, Rainy Night, Snowy Day, Storm, Locked + turning, Missing Data) at **both 480px and 320px**:
     ```sh
     ./run.sh --check <id>
     ```
   - Render a 2×2 showcase PNG (or individual snapshots) and **open the PNG to visually inspect layout, contrast, alignment, and spacing**:
     ```sh
     ./run.sh --grid <id> previews/<id>-showcase.png
     ./run.sh --snapshot <id> previews/<id>-heat.png heat 14 heating 0 partlycloudy
     ```
4. **Deploy to a thermostat (only when the user asks):**
   The user can deploy directly from the **Advanced** tab over SSH, or via:
   ```sh
   ./deploy.sh <id> root@<thermostat-ip>
   ```
5. **Submit to the official community catalog (when the user wants to share it):**
   Follow the [unfr0zen/themes — Contribute a theme](https://github.com/unfr0zen/themes#contribute-a-theme) guide and [`metadata.schema.json`](https://github.com/unfr0zen/themes/blob/main/metadata.schema.json):
   - Fork `https://github.com/unfr0zen/themes` and copy the finished folder to `themes/<id>/` (unique lowercase ID).
   - Keep the theme self-contained (only its own files and the shared `common:` modules — no cross-theme imports).
   - Include a `LICENSE` file plus the license of every bundled font/image (e.g. `OFL-*.txt`), and set `license` in `metadata.json` to an SPDX expression covering all of them (e.g. `MIT AND OFL-1.1`).
   - Add `metadata.json` (`schema: 1`, `id`, `name`, `version: "0.1.0"`, `api: 1`, `author`, `license`, `description`, and optional 12-language `translations` — see `themes/solstice/metadata.json` as a working example).
   - Validate in the fork before opening a PR: `python3 scripts/catalog.py validate`, `python3 scripts/catalog.py versions`, and `python3 scripts/catalog.py previews --renderer /path/to/unfr0zen`.

---

## Theme Structure & Stock `unfr0zen` Rules

```text
themes/<id>/
  theme.lua      manifest (required, <= 256 KiB): name, api = 1, design = 480, fonts, draw
  home.lua       rendering logic (by convention)
  palette.lua    colors, layout coordinates, timings (by convention)
  fonts/         open-licensed TTF/OTF fonts + license file (e.g. OFL-*.txt)
  metadata.json  optional — required only if submitting to unfr0zen/themes
  LICENSE        optional — required only if submitting to unfr0zen/themes
```

- **Allowed catalog file types (`unfr0zen/themes`):** `.lua`, `.ttf`, `.otf`, `.png`, `.txt`, `.md`, `LICENSE`, `COPYING`, and `metadata.json`. Do not add other `.json` files.
- **Lua 5.1 sandbox** (`table`, `string`, `math` only — no `io`, `os`, `load`, `dofile`).
- Wrap every user-visible string in `tr("...")`.
- `require("common:anim")`, `require("common:color")`, `require("common:geom")`, `require("common:thermostat")` are available to every theme.
- **Coordinate system:** Square `0..design` (usually `480×480`), center at `(design/2, design/2)`, clipped to a circle of radius `design/2`. Angles are degrees clockwise from 12 o'clock.
- **Both display sizes:** Design coordinates automatically scale to both `480×480` (Gen 3) and `320×320` (Gen 1/2/E). Keep small labels crisp and legible at `320px`.

## Hardware Performance & Visual Quality Rules

Nest thermostats run on modest embedded hardware (ARMv7 Cortex-A8). Follow these rules so themes run smoothly at 60 FPS on GPU / 30 FPS on CPU:

- **Never animate font sizes per frame** — fractional font size changes trigger FreeType re-rasterization stutter. Keep font sizes constant during motion.
- **Cache static or slowly changing graphics in layers:** `gfx:layer(name, key, fn, w, h)` + `gfx:paint_layer(name, tint)`. Use a small fixed set of layer names; change `key` when content changes.
- **Use `gfx:radial_glow` inside a cached layer** for smooth ambient glows (avoid stacked translucent circles that band).
- **Keep filled polygons convex** (concave fills force expensive stencil offscreen passes).
- **Batch strokes and particles:** use `gfx:lines(segs, width, color)` instead of many `gfx:line(...)` calls, and `gfx:warp_layer` with a cached sprite for rain/snow/particles.
- **Keep ring-turn transitions stateful:** maintain a module-level progress follower so rapid ring steps stay smoothly open instead of flashing back to 0 on every click.
- **Stop animating at rest:** return `false` from `draw(gfx, ui)` when nothing moves, and call `gfx:wake(thermostat.next_minute(ui.clock))` (or the next scheduled wake).

## Available Stock Data in `ui`

- `ui.now`, `ui.dial.size`, `ui.dial.px`, `ui.dial.scale`, `ui.changed.turned`, `ui.changed.target`, `ui.changed.screen`, `ui.fan_on`
- `ui.thermostat`: `target`, `current`, `min`, `max`, `unit` (`"F"` / `"C"`), `mode` (`"heat"`, `"cool"`, `"heat-cool"`, `"eco"`, `"off"`), `hvac` (`"idle"`, `"heating"`, `"cooling"`), `low`, `high`, `range` (`"low"` / `"high"` / `nil`), `range_editing`, `humidity`, `eco`, `leaf_on`, `nudge`, `time_to_target`, `can_heat`, `can_cool`, `stage`, `aux`, `emergency`, `alt`, `preconditioning`, `sunblock`, `safety`, `outdoor`, `weather_image`
- `ui.clock`: `hour`, `minute`, `second`, `weekday`, `twelve_hour`, `epoch`, `utc_offset`
- `ui.nest.device`: raw device bucket (`away_temperature_low`, `away_temperature_high`, `away_temperature_*_enabled`, `lower_safety_temp`, `upper_safety_temp`, `lower/upper_safety_temp_enabled`, `temperature_lock`, …)
- `ui.nest.shared`: raw shared bucket (`current_temperature`, `target_temperature`, `hvac_*_state`, …)
- `ui.nest.weather`: `temp_c`, `humidity`, `condition`, `sunrise`, `sunset`, `forecast.hourly[]`, `forecast.daily[]` (`temp_high_c`, `temp_low_c`)

Always handle missing optional data (`humidity`, `weather`, `forecast`, Eco/Safety limits) gracefully, and always run `./run.sh --check <id>` after edits.
