-- Starter theme: clean stock-unfr0zen reference implementing every thermostat mode,
-- ring turns, indoor humidity, clock, and layer caching for smooth hardware performance.

local color = require("common:color")
local geom = require("common:geom")
local thermostat = require("common:thermostat")
local P = require("palette")

local C = P.colors
local R = P.ring
local WHITE = "#ffffff"

local home = {}

local function temp_to_angle(t, value)
  return R.from + thermostat.fraction(t, value) * (R.to - R.from)
end

local function resolve_status(t)
  if t.mode == "off" then
    return C.off, tr("OFF")
  end
  if t.hvac == "heating" then
    return C.heat, tr("HEATING")
  end
  if t.hvac == "cooling" then
    return C.cool, tr("COOLING")
  end
  if t.eco or t.mode == "eco" then
    return C.eco, tr("ECO")
  end
  if t.mode == "heat-cool" then
    return C.idle, tr("HEAT · COOL")
  end
  if t.mode == "cool" then
    return C.cool, tr("COOL")
  end
  return C.heat, tr("HEAT")
end

local function clock_label(clock)
  local txt = thermostat.time_text(clock)
  if clock.twelve_hour then
    return txt .. (clock.hour < 12 and " AM" or " PM")
  end
  return txt
end

function home.draw(gfx, ui)
  local size = ui.dial.size
  local c = size / 2
  local t = ui.thermostat
  local accent, status_text = resolve_status(t)

  -- 1. Background + cached soft radial ambient glow.
  gfx:clear(C.bg)
  gfx:layer("starter_glow", "v1", function(g)
    g:radial_glow(220, 220, 210, 96)
  end, 440, 440)
  if t.mode ~= "off" then
    local glow_a = (t.hvac == "heating" or t.hvac == "cooling") and 0.34 or 0.14
    gfx:save()
    gfx:translate(c - 220, c - 220)
    gfx:paint_layer("starter_glow", color.with_alpha(accent, glow_a))
    gfx:restore()
  end

  -- 2. Outer temperature track + current/target markers.
  gfx:arc(c, c, R.r, R.from, R.to, R.width, C.track)
  local cur_a = temp_to_angle(t, t.current)
  if t.mode == "heat-cool" then
    local lo_a = temp_to_angle(t, t.low + (t.range == "low" and t.nudge or 0))
    local hi_a = temp_to_angle(t, t.high + (t.range == "high" and t.nudge or 0))
    if hi_a > lo_a then
      gfx:gradient_arc(c, c, R.r, lo_a, hi_a, R.active_width, C.heat, C.cool)
    end
    local lx, ly = geom.polar(c, R.r, lo_a)
    local hx, hy = geom.polar(c, R.r, hi_a)
    gfx:circle(lx, ly, 6, C.heat)
    gfx:circle(hx, hy, 6, C.cool)
  elseif t.mode ~= "off" then
    local tgt_a = temp_to_angle(t, t.target + t.nudge)
    local a0, a1 = math.min(cur_a, tgt_a), math.max(cur_a, tgt_a)
    if a1 - a0 > 0.5 then
      gfx:arc(c, c, R.r, a0, a1, R.active_width, accent)
    end
    local tx, ty = geom.polar(c, R.r, tgt_a)
    gfx:circle(tx, ty, 6.5, WHITE)
  end
  local cx, cy = geom.polar(c, R.r, cur_a)
  gfx:circle(cx, cy, 4.5, C.text_dim)

  -- 3. Top status eyebrow.
  gfx:text(status_text, c, 128, {
    font = "medium",
    size = 16,
    spacing = 1.8,
    color = accent,
    align = "center",
  })

  -- 4. Center hero temperature.
  if t.mode == "off" then
    gfx:text(tr("Off"), c, 268, {
      font = "light",
      size = 96,
      color = C.text_dim,
      align = "center",
    })
  elseif t.mode == "heat-cool" then
    local txt = thermostat.text(t.low, t.unit) .. "° · " .. thermostat.text(t.high, t.unit) .. "°"
    gfx:text(txt, c, 266, {
      font = "light",
      size = 78,
      color = C.text,
      align = "center",
    })
  else
    gfx:text(thermostat.text(t.target, t.unit) .. "°", c, 282, {
      font = "light",
      size = 148,
      color = C.text,
      align = "center",
    })
  end

  -- 5. Indoor temp + humidity + clock.
  local info = tr("Inside") .. " " .. thermostat.text(t.current, t.unit) .. "°"
  if t.humidity then
    info = info .. string.format("  ·  %d%%", math.floor(t.humidity + 0.5))
  end
  gfx:text(info, c, 336, {
    font = "medium",
    size = 18,
    color = C.text_dim,
    align = "center",
  })

  gfx:text(clock_label(ui.clock), c, 396, {
    font = "medium",
    size = 20,
    color = C.text_dim,
    align = "center",
  })

  gfx:wake(thermostat.next_minute(ui.clock))
  return false
end

return home
