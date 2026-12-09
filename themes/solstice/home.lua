-- Solstice: obsidian climate dial with subtle mode-armed atmosphere,
-- smooth heating and cooling animations, turn-revealed precision tick scale,
-- Eco min/max limits, indoor/humidity readout, and compact weather range bar.

local anim = require("common:anim")
local color = require("common:color")
local geom = require("common:geom")
local thermostat = require("common:thermostat")
local palette = require("palette")

local BG = palette.backdrop
local C = palette.colors
local R = palette.ring
local L = palette.layout
local P = palette.precip
local M = palette.motion

local DAY = 86400
local WHITE = "#ffffff"
local CLIP_SPAN = 48
local TICK_PAD = 4

local home = {}

local pointer_angle = nil
local scale_p = 0
local run_p = 0
local prev_hvac = nil
local ignite_at = -100
local last_now = nil

local function day_seconds(clock, epoch)
  return (epoch + clock.utc_offset) % DAY
end

local function is_daytime(clock, weather)
  local now = day_seconds(clock, clock.epoch)
  local has_real = weather and weather.sunrise and weather.sunset
  local rise = has_real and day_seconds(clock, weather.sunrise) or (palette.sun_times.rise * 3600)
  local set = has_real and day_seconds(clock, weather.sunset) or (palette.sun_times.set * 3600)
  if set <= rise then
    set = set + DAY
    if now < rise and now + DAY <= set then
      now = now + DAY
    end
  end
  return now >= rise and now <= set
end

local function clock_label(clock)
  local base = thermostat.time_text(clock)
  if clock.twelve_hour then
    return base .. (clock.hour < 12 and " AM" or " PM")
  end
  return base
end

local function resolve_backdrop(t)
  local stops = { BG[1], BG[2], BG[3] }
  if t.mode ~= "off" then
    if t.eco or t.mode == "eco" then
      stops[2] = color.mix(stops[2], C.eco_sky_mid, 0.42)
      stops[3] = color.mix(stops[3], C.eco_sky_low, 0.58)
    elseif t.hvac == "heating" then
      stops[2] = color.mix(stops[2], C.heat_glow, 0.14)
      stops[3] = color.mix(stops[3], C.heat_glow, 0.34)
    elseif t.hvac == "cooling" then
      stops[2] = color.mix(stops[2], C.cool_glow, 0.14)
      stops[3] = color.mix(stops[3], C.cool_glow, 0.34)
    elseif t.mode == "heat" then
      stops[2] = color.mix(stops[2], C.heat_glow, 0.06)
      stops[3] = color.mix(stops[3], C.heat_glow, 0.17)
    elseif t.mode == "cool" then
      stops[2] = color.mix(stops[2], C.cool_glow, 0.06)
      stops[3] = color.mix(stops[3], C.cool_glow, 0.17)
    end
  end
  return stops
end

local function temp_to_angle(t, value)
  local f = thermostat.fraction(t, value)
  return R.from + f * (R.to - R.from)
end

-- Resolves Eco (away_temperature_*) and Safety (lower/upper_safety_temp) limits
-- from Nest's device/state buckets, converted into the thermostat's display unit.
local function resolve_limits(ui, t)
  local dev = ui.nest and type(ui.nest.device) == "table" and ui.nest.device or nil
  local st = ui.nest and type(ui.nest.state) == "table" and ui.nest.state or nil

  local function num_field(key)
    local v = dev and dev[key]
    if type(v) == "number" then
      return v
    end
    v = st and st[key]
    if type(v) == "number" then
      return v
    end
    return nil
  end

  local function bool_field(key, default)
    local v = dev and dev[key]
    if type(v) == "boolean" then
      return v
    end
    v = st and st[key]
    if type(v) == "boolean" then
      return v
    end
    return default
  end

  local eco_low, eco_high
  if t.can_heat ~= false and bool_field("away_temperature_low_enabled", true) then
    local v = num_field("away_temperature_low")
    if v then
      eco_low = thermostat.shown(v, t.unit)
    end
  end
  if t.can_cool ~= false and bool_field("away_temperature_high_enabled", true) then
    local v = num_field("away_temperature_high")
    if v then
      eco_high = thermostat.shown(v, t.unit)
    end
  end

  local safety_low, safety_high
  if bool_field("lower_safety_temp_enabled", false) then
    local v = num_field("lower_safety_temp")
    if v then
      safety_low = thermostat.shown(v, t.unit)
    end
  end
  if bool_field("upper_safety_temp_enabled", false) then
    local v = num_field("upper_safety_temp")
    if v then
      safety_high = thermostat.shown(v, t.unit)
    end
  end

  return eco_low, eco_high, safety_low, safety_high
end

local function resolve_status(t)
  if t.range then
    local side = t.range == "low" and tr("HEAT") or tr("COOL")
    local accent = t.range == "low" and C.heat or C.cool
    local glow = t.range == "low" and C.heat_glow or C.cool_glow
    local verb = t.range_editing and tr("SET ") or tr("SELECT ")
    return accent, glow, verb .. side, false
  end
  if t.mode == "off" then
    return C.off, nil, tr("SYSTEM OFF"), false
  end
  if t.hvac == "heating" then
    local label = t.emergency and tr("EMERGENCY HEAT")
      or (t.aux and tr("AUX HEAT") or ((t.eco or t.mode == "eco") and tr("ECO · HEATING") or tr("HEATING")))
    if t.time_to_target and t.time_to_target > 0 then
      label = label .. string.format(" · %dm", t.time_to_target)
    end
    return C.heat, C.heat_glow, label, true
  end
  if t.hvac == "cooling" then
    local label = (t.eco or t.mode == "eco") and tr("ECO · COOLING") or tr("COOLING")
    if t.time_to_target and t.time_to_target > 0 then
      label = label .. string.format(" · %dm", t.time_to_target)
    end
    return C.cool, C.cool_glow, label, true
  end
  if t.eco or t.mode == "eco" then
    return C.eco, C.eco_glow, tr("ECO"), false
  end
  if t.mode == "heat-cool" then
    return C.idle, nil, tr("HEAT · COOL"), false
  end
  if t.mode == "cool" then
    return C.cool, nil, tr("COOL"), false
  end
  return C.heat, nil, tr("HEAT"), false
end

-- Deterministic pseudo-random in [0, 1) for particle fields.
local function hash(i, k)
  local x = math.sin(i * 12.9898 + k * 78.233) * 43758.5453
  return x - math.floor(x)
end

-- Reusable quad corners table for batched warp_layer particle stamps.
local quad = { 0, 0, 0, 0, 0, 0, 0, 0 }

local function ensure_precip_sprites(gfx)
  -- Tapered rain streak sprite (12 x 64).
  gfx:layer("solstice_rain", "v1", function(g)
    local steps = 8
    for i = 1, steps do
      local y0 = (i - 1) / steps * 64
      local y1 = i / steps * 64
      local a = (i / steps) ^ 1.3
      g:line(6, y0, 6, y1, 3.2, color.with_alpha(P.rain_color, a), true)
    end
  end, 12, 64)

  -- Soft glowing snowflake sprite (28 x 28).
  gfx:layer("solstice_flake", "v1", function(g)
    local rings = 12
    for i = rings, 1, -1 do
      local f = i / rings
      local a = (1 - f ^ 1.15) * 0.28
      g:circle(14, 14, 13 * f, color.with_alpha(P.snow_color, a))
    end
    g:circle(14, 14, 3.2, color.with_alpha(WHITE, 0.85))
  end, 28, 28)
end

local function precip_profile(condition)
  if condition == "rainy" then
    return 0.65, 0, false
  elseif condition == "pouring" then
    return 1.0, 0, false
  elseif condition == "lightning" then
    return 0, 0, true
  elseif condition == "lightning-rainy" then
    return 1.0, 0, true
  elseif condition == "snowy" then
    return 0, 0.9, false
  elseif condition == "snowy-rainy" then
    return 0.45, 0.55, false
  elseif condition == "hail" then
    return 0.35, 0.75, false
  end
  return 0, 0, false
end

local function draw_rain(gfx, size, now, intensity, layer_band)
  if intensity <= 0 then
    return
  end
  local is_near = layer_band == "near"
  local count = math.floor((is_near and 16 or 52) * intensity + 0.5)
  local base_speed = is_near and 520 or 330
  local base_len = is_near and 34 or 22
  local base_w = is_near and 3.4 or 2.2
  local slant = 0.22 + 0.10 * intensity
  local alpha = is_near and 0.36 or 0.46
  local seed_off = is_near and 300 or 0

  gfx:save()
  gfx:alpha(alpha)
  for i = 1, count do
    local s = i + seed_off
    local speed = base_speed * (0.78 + 0.48 * hash(s, 1))
    local len = base_len * (0.75 + 0.55 * hash(s, 2))
    local span = size + len + 40
    local y = ((hash(s, 3) * span + now * speed) % span) - len - 20
    local x0 = (hash(s, 4) * (size + 140) - 70 + y * slant) % (size + 140) - 70
    local dx = len * slant
    local hw = base_w * 0.5

    quad[1], quad[2] = x0 - dx - hw, y - len
    quad[3], quad[4] = x0 - dx + hw, y - len
    quad[5], quad[6] = x0 + hw, y
    quad[7], quad[8] = x0 - hw, y
    gfx:warp_layer("solstice_rain", quad)
  end
  gfx:restore()
end

local function draw_snow(gfx, size, now, intensity, layer_band)
  if intensity <= 0 then
    return
  end
  local is_near = layer_band == "near"
  local count = math.floor((is_near and 18 or 48) * intensity + 0.5)
  local base_speed = is_near and 56 or 30
  local base_r = is_near and 7.5 or 4.5
  local alpha = is_near and 0.58 or 0.65
  local seed_off = is_near and 700 or 500

  gfx:save()
  gfx:alpha(alpha)
  for i = 1, count do
    local s = i + seed_off
    local speed = base_speed * (0.68 + 0.65 * hash(s, 1))
    local r = base_r * (0.65 + 0.70 * hash(s, 2))
    local span = size + 40
    local y = ((hash(s, 3) * span + now * speed) % span) - 20
    local sway_amp = (is_near and 24 or 14) * (0.6 + 0.8 * hash(s, 5))
    local sway_freq = 0.55 + 0.75 * hash(s, 6)
    local phase = hash(s, 7) * 6.283
    local x = (hash(s, 4) * (size + 40) - 20) + math.sin(now * sway_freq + phase) * sway_amp

    quad[1], quad[2] = x - r, y - r
    quad[3], quad[4] = x + r, y - r
    quad[5], quad[6] = x + r, y + r
    quad[7], quad[8] = x - r, y + r
    gfx:warp_layer("solstice_flake", quad)
  end
  gfx:restore()
end

local function draw_lightning(gfx, size, now, has_lightning)
  if not has_lightning then
    return
  end
  local cycle = 7.4
  local slot = math.floor(now / cycle)
  local t_in = now - slot * cycle
  local trigger = 1.2 + hash(slot, 9) * 3.8
  local dt = t_in - trigger
  if dt >= 0 and dt < 0.34 then
    local a = 0
    if dt < 0.08 then
      a = 0.24 * (1 - dt / 0.08)
    elseif dt > 0.13 and dt < 0.32 then
      a = 0.18 * (1 - (dt - 0.13) / 0.19)
    end
    if a > 0.01 then
      gfx:rect(0, 0, size, size, color.with_alpha(P.flash_color, a))
    end
  end
end

local function shadowed(gfx, text, x, y, style)
  local orig = style.color
  style.color = C.shadow
  gfx:text(text, x, y + 2, style)
  style.color = orig
  return gfx:text(text, x, y, style)
end

-- Stateful turn-interaction morph (0 at rest, 1 while turning the ring).
local function turn_morph(gfx, ui, dt)
  local turned = ui.changed.turned
  local since = turned >= 0 and (ui.now - turned) or 999
  local active = turned >= 0 and since >= 0 and since < M.turn_hold

  if active then
    if scale_p < 0.995 then
      local step = dt > 0 and (dt / M.turn_in) or 1
      scale_p = math.min(1, scale_p + step)
      return anim.ease_out(scale_p), true
    end
    scale_p = 1
    gfx:wake(math.max(0.05, M.turn_hold - since))
    return 1, false
  end

  if scale_p > 0.005 then
    local step = dt > 0 and (dt / M.turn_fade) or 1
    scale_p = math.max(0, scale_p - step)
    return anim.ease_in_out(scale_p), scale_p > 0.005
  end

  scale_p = 0
  return 0, false
end

-- Active HVAC backdrop animation: kick-on thermal sweep + shockwave ring,
-- followed by two gently drifting ambient glows breathing behind the dial.
local function draw_active_backdrop(gfx, size, c, t, now, ignite_p, active_p)
  if active_p <= 0.01 then
    return
  end
  local is_heat = t.hvac == "heating"
  local accent = is_heat and C.heat or C.cool
  local col_a = is_heat and C.heat_glow or C.cool_glow
  local col_b = is_heat and C.heat_ember or color.mix(C.cool, C.cool_frost, 0.35)

  if ignite_p > 0 and ignite_p < 1 then
    local ease = anim.ease_out(ignite_p)
    local sweep_fade = math.sin(ignite_p * math.pi)
    local sweep_y = is_heat and anim.mix(size + 90, c - 48, ease) or anim.mix(-90, c + 48, ease)
    gfx:save()
    gfx:translate(c - 220, sweep_y - 220)
    gfx:paint_layer("solstice_glow", color.with_alpha(col_b, 0.62 * sweep_fade))
    gfx:restore()

    local ring_fade = (1 - ignite_p) ^ 1.3
    local ring_r = 42 + ease * (size * 0.46)
    gfx:ring(c, c - 14, ring_r, 3.0 + 3.5 * ring_fade, color.with_alpha(accent, 0.52 * ring_fade))
    gfx:ring(c, c - 14, ring_r * 0.80, 1.5, color.with_alpha(WHITE, 0.28 * ring_fade))
  end

  local breathe1 = 0.34 + 0.16 * math.sin(now * 1.05)
  local ox1 = c + math.sin(now * 0.56) * 96
  local oy1 = c + math.cos(now * 0.44) * 66 + (is_heat and 24 or -24)
  gfx:save()
  gfx:translate(ox1 - 220, oy1 - 220)
  gfx:paint_layer("solstice_glow", color.with_alpha(col_a, breathe1 * active_p))
  gfx:restore()

  local breathe2 = 0.28 + 0.14 * math.cos(now * 0.84 + 1.2)
  local ox2 = c - math.cos(now * 0.48) * 102
  local oy2 = c - math.sin(now * 0.39) * 60 + (is_heat and -14 or 16)
  gfx:save()
  gfx:translate(ox2 - 220, oy2 - 220)
  gfx:paint_layer("solstice_glow", color.with_alpha(col_b, breathe2 * active_p))
  gfx:restore()
end

-- Active HVAC ring animation: kick-on surge + repeating wave from current -> target.
local function draw_active_ring_effect(gfx, c, cur_a, target_a, accent, now, ignite_p, active_p, rest_p)
  if active_p <= 0.01 or rest_p <= 0.05 then
    return
  end
  local span = target_a - cur_a
  if math.abs(span) < 1.0 then
    return
  end

  local p, strength
  if ignite_p > 0 and ignite_p < 0.85 then
    p = anim.ease_out(ignite_p / 0.85)
    strength = 1.0
  else
    local cycle = 2.6
    local frac = (now % cycle) / cycle
    if frac > 0.68 then
      return
    end
    p = anim.ease_in_out(frac / 0.68)
    strength = math.sin((frac / 0.68) * math.pi)
  end

  local head_a = cur_a + span * p
  local tail_a = cur_a + span * math.max(0, p - 0.34)
  local a0, a1 = math.min(tail_a, head_a), math.max(tail_a, head_a)
  local alpha = active_p * rest_p * strength
  if a1 - a0 > 0.4 then
    local start_c = tail_a <= head_a and color.with_alpha(accent, 0.0) or color.with_alpha(WHITE, 0.96 * alpha)
    local stop_c = tail_a <= head_a and color.with_alpha(WHITE, 0.96 * alpha) or color.with_alpha(accent, 0.0)
    gfx:gradient_arc(c, c, R.r, a0, a1, R.active_w + 3.2, start_c, stop_c)
  end
  local px, py = geom.polar(c, R.r, head_a)
  gfx:circle(px, py, 9.5, color.with_alpha(accent, 0.42 * alpha))
  gfx:circle(px, py, 3.8, color.with_alpha(WHITE, 0.96 * alpha))
end

local function draw_backdrop(gfx, size, c, t, stops, glow_color, turn_p, active_p, now, ignite_p)
  gfx:layer("solstice_glow", "v2", function(g)
    g:radial_glow(220, 220, 212, 110)
  end, 440, 440)

  local sky_key = table.concat({ stops[1], stops[2], stops[3], size }, ":")
  gfx:layer("solstice_sky", sky_key, function(g)
    local band = size / M.bands
    for i = 0, M.bands - 1 do
      local y = i * band
      local p = (y + band * 0.5) / size
      local col
      if p < 0.48 then
        col = color.mix(stops[1], stops[2], p / 0.48)
      elseif p < 0.78 then
        col = color.mix(stops[2], stops[3], (p - 0.48) / 0.30)
      else
        col = color.mix(stops[3], color.scale(stops[1], 0.85), (p - 0.78) / 0.22)
      end
      g:rect(0, y, size, band + 1.2, col)
    end
    g:ring(c, c, size * 0.494, 18, "#00000044")
  end, size, size)

  gfx:paint_layer("solstice_sky", WHITE)

  -- Subtle mode-armed background tint even while HVAC is idle.
  if t.mode == "heat-cool" and active_p < 0.99 then
    local idle_a = 0.16 * (1 - active_p)
    gfx:save()
    gfx:translate(c - 72 - 220, c - 12 - 220)
    gfx:paint_layer("solstice_glow", color.with_alpha(C.heat_glow, idle_a))
    gfx:restore()
    gfx:save()
    gfx:translate(c + 72 - 220, c - 12 - 220)
    gfx:paint_layer("solstice_glow", color.with_alpha(C.cool_glow, idle_a))
    gfx:restore()
  elseif (t.mode == "heat" or t.mode == "cool") and active_p < 0.99 then
    local mode_col = t.mode == "heat" and C.heat_glow or C.cool_glow
    gfx:save()
    gfx:translate(c - 220, c - 18 - 220)
    gfx:paint_layer("solstice_glow", color.with_alpha(mode_col, 0.19 * (1 - active_p)))
    gfx:restore()
  end

  -- Center HVAC / Eco glow.
  if glow_color then
    local is_eco = glow_color == C.eco_glow
    local base
    if is_eco then
      base = 0.38
    else
      local breathe = 0.08 * math.sin(now * 1.4)
      local surge = (ignite_p > 0 and ignite_p < 1) and (0.24 * (1 - ignite_p)) or 0
      base = anim.mix(0.18, 0.42 + breathe, active_p) + surge
    end
    local boost = base + 0.10 * turn_p
    gfx:save()
    gfx:translate(c - 220, c - 22 - 220)
    gfx:paint_layer("solstice_glow", color.with_alpha(glow_color, boost))
    gfx:restore()
  end

  if active_p > 0.01 and (t.hvac == "heating" or t.hvac == "cooling") then
    draw_active_backdrop(gfx, size, c, t, now, ignite_p, active_p)
  end
end

local function draw_resting_track(gfx, size, c, t, opacity)
  if opacity <= 0.01 then
    return
  end
  gfx:layer("solstice_track", tostring(size), function(g)
    local left_fade = R.from + R.fade
    local right_fade = R.to - R.fade
    g:gradient_arc(c, c, R.r, R.from, left_fade, R.track_w, WHITE .. "00", WHITE)
    g:arc(c, c, R.r, left_fade, right_fade, R.track_w, WHITE)
    g:gradient_arc(c, c, R.r, right_fade, R.to, R.track_w, WHITE, WHITE .. "00")
  end, size, size)

  local base_alpha = (t.mode == "off" and 0.10 or 0.20) * opacity
  gfx:paint_layer("solstice_track", color.with_alpha(WHITE, base_alpha))
end

local function draw_turn_scale(gfx, size, c, t, cur_a, target_a, low_a, high_a, accent, turn_p)
  if turn_p <= 0.01 then
    return
  end

  local function build_ticks(name, width)
    gfx:layer(name, table.concat({ size, R.tick_step, R.tick_inner, R.tick_outer, width }, ":"), function(g)
      local segs = {}
      local count = math.floor((R.to - R.from) / R.tick_step + 0.001)
      for i = 0, count do
        local a = R.from + i * R.tick_step
        local inner = (i % 5 == 0) and (R.tick_inner - 2.5) or R.tick_inner
        geom.push_spoke(segs, c, a, inner, R.tick_outer)
      end
      g:lines(segs, width, WHITE)
    end, size, size)
  end

  build_ticks("solstice_ticks_dim", R.tick_w)
  build_ticks("solstice_ticks_lit", R.tick_lit_w)

  local function nearest(a)
    return R.from + math.floor((a - R.from) / R.tick_step + 0.5) * R.tick_step
  end

  local lit_lo, lit_hi
  if t.mode == "heat-cool" then
    lit_lo = math.min(cur_a, low_a)
    lit_hi = math.max(cur_a, high_a)
  else
    lit_lo = math.min(cur_a, target_a)
    lit_hi = math.max(cur_a, target_a)
  end

  local first = R.from - R.tick_step / 2
  local last = R.to + R.tick_step / 2
  local lit_from = nearest(lit_lo) - R.tick_step / 2
  local lit_to = nearest(lit_hi) + R.tick_step / 2

  local function paint_band(layer_name, tint, a0, a1)
    a0, a1 = math.max(a0, first), math.min(a1, last)
    if a1 <= a0 then
      return
    end
    local clips = geom.ring_clips(c, R.tick_inner - TICK_PAD, R.tick_outer + TICK_PAD, a0, a1, CLIP_SPAN)
    for _, clip in ipairs(clips) do
      gfx:paint_layer(layer_name, tint, clip)
    end
  end

  paint_band("solstice_ticks_dim", color.with_alpha(WHITE, 0.24 * turn_p), first, lit_from)
  paint_band("solstice_ticks_lit", color.with_alpha(color.mix(accent, WHITE, 0.55), 0.92 * turn_p), lit_from, lit_to)
  paint_band("solstice_ticks_dim", color.with_alpha(WHITE, 0.24 * turn_p), lit_to, last)

  local rx1, ry1 = geom.polar(c, R.room_bar_inner, cur_a)
  local rx2, ry2 = geom.polar(c, R.room_bar_outer, cur_a)
  gfx:line(rx1, ry1, rx2, ry2, R.room_bar_w, color.with_alpha(WHITE, 0.78 * turn_p), true)

  local function target_bar(at, bar_col)
    local bx1, by1 = geom.polar(c, R.bar_inner, at)
    local bx2, by2 = geom.polar(c, R.bar_outer, at)
    gfx:line(bx1, by1, bx2, by2, R.bar_w + 9, color.with_alpha(bar_col, 0.22 * turn_p), true)
    gfx:line(bx1, by1, bx2, by2, R.bar_w + 4, color.with_alpha(bar_col, 0.42 * turn_p), true)
    gfx:line(bx1, by1, bx2, by2, R.bar_w, color.with_alpha(WHITE, turn_p), true)
  end

  if t.mode == "heat-cool" then
    target_bar(low_a, C.heat)
    target_bar(high_a, C.cool)
  elseif t.mode ~= "off" then
    target_bar(target_a, accent)
  end
end

local function draw_resting_dot(gfx, c, a, accent, opacity)
  if opacity <= 0.01 then
    return
  end
  local x, y = geom.polar(c, R.r, a)
  gfx:circle(x, y, R.dot_r + 5, color.with_alpha(accent, 0.24 * opacity))
  gfx:circle(x, y, R.dot_r + 1.5, color.with_alpha(accent, 0.55 * opacity))
  gfx:circle(x, y, R.dot_r * 0.72, color.with_alpha(WHITE, opacity))
end

local function draw_room_dot(gfx, c, a, opacity)
  if opacity <= 0.01 then
    return
  end
  local x1, y1 = geom.polar(c, R.r - 8.5, a)
  local x2, y2 = geom.polar(c, R.r + 8.5, a)
  gfx:line(x1, y1, x2, y2, 6.5, color.with_alpha("#060912", 0.78 * opacity))
  gfx:line(x1, y1, x2, y2, 3.2, color.with_alpha(WHITE, 0.98 * opacity))
end

local function draw_hero_temp(gfx, value, unit, cx, base_y, size, text_color)
  local whole, half = thermostat.digits(value, unit)
  local big = { font = "light", size = size, color = text_color }
  local small = { font = "light", size = size * 0.44, color = text_color }
  local w_whole = gfx:measure(whole, big)
  local w_half = half and (gfx:measure(half, small) + 2) or 0
  local total_w = w_whole + w_half
  local left = cx - total_w / 2

  shadowed(gfx, whole, left, base_y, big)
  if half then
    shadowed(gfx, half, left + w_whole + 2, base_y - (size - small.size) * 0.68, small)
  end

  local deg_r = math.max(4, size * 0.052)
  local deg_w = math.max(1.8, size * 0.013)
  local base_rgb = #text_color == 9 and text_color:sub(1, 7) or text_color
  local deg_a = (#text_color == 9 and (tonumber(text_color:sub(8, 9), 16) / 255) or 1) * 0.72
  gfx:ring(left + total_w + deg_r + 5, base_y - size * 0.62, deg_r, deg_w, color.with_alpha(base_rgb, deg_a))
end

local function draw_live_dot(gfx, x, y, accent, breathe)
  gfx:circle(x, y, 4.4 + 1.4 * breathe, color.with_alpha(accent, 0.14 + 0.16 * breathe))
  gfx:circle(x, y, 2.7, accent)
end

-- Convex botanical eco leaf tilted at 38 degrees, centred on (x, y).
local LEAF_TILT = math.rad(38)
local function draw_eco_leaf(gfx, x, y, s, fill)
  local cos_t, sin_t = math.cos(LEAF_TILT), math.sin(LEAF_TILT)
  local half = s * 0.52
  local pts = {}
  local steps = 14

  gfx:circle(x, y, s * 0.62, color.with_alpha(fill, 0.20))

  for side = 0, 1 do
    for i = 0, steps do
      local f = side == 0 and (i / steps) or (1 - i / steps)
      local along = -half + f * (2 * half)
      local across = math.sin(f * math.pi) * s * 0.34 * (side == 0 and 1 or -1)
      pts[#pts + 1] = x + across * cos_t - along * sin_t
      pts[#pts + 1] = y + across * sin_t + along * cos_t
    end
  end
  gfx:polygon(pts, fill)

  local function on_axis(along)
    return x - along * sin_t, y + along * cos_t
  end
  local sx, sy = on_axis(half * 1.18)
  local bx, by = on_axis(half * 0.85)
  local tx, ty = on_axis(-half * 0.42)
  gfx:line(sx, sy, bx, by, math.max(1.6, s * 0.09), fill, true)
  gfx:line(bx, by, tx, ty, math.max(1.4, s * 0.08), "#0a2e1dcc", true)
end

-- Crisp minimal padlock icon centred on (x, y) for temperature_lock.
local function draw_lock_icon(gfx, x, y, s, col)
  local bw = s * 0.82
  local bh = s * 0.62
  local by = y - bh * 0.12
  gfx:arc(x, by - bh * 0.05, bw * 0.30, -90, 90, math.max(1.5, s * 0.13), col)
  gfx:rect(x - bw * 0.5, by, bw, bh, col, s * 0.14)
  gfx:circle(x, by + bh * 0.48, s * 0.09, "#0c0f15cc")
end

-- Convex water-drop icon centred vertically on y, radius r.
local function draw_droplet(gfx, x, y, r, col)
  local cy = y + r * 0.30
  gfx:polygon({
    x,
    y - r * 1.25,
    x - r * 0.90,
    cy - r * 0.25,
    x + r * 0.90,
    cy - r * 0.25,
  }, col)
  gfx:circle(x, cy, r, col)
  gfx:circle(x - r * 0.30, cy + r * 0.15, r * 0.26, "#ffffff55")
end

-- Draws the below-hero readout: indoor temp, droplet + humidity %, and active/safety tags.
local function draw_info_line(gfx, cx, base_y, pct, indoor_str, extra_tag)
  local fs = L.info_size
  local scale = fs / 17.0
  local hum_str = pct and string.format("%d%%", math.floor(pct + 0.5)) or nil
  if not indoor_str and not hum_str and not extra_tag then
    return
  end

  local style_soft = { font = "regular", size = fs, spacing = 0.4, color = C.text_soft, align = "left" }
  local style_hi = { font = "medium", size = fs, spacing = 0.3, color = C.text, align = "left" }
  local sep_str = "  ·  "
  local sep_style = { font = "regular", size = fs, spacing = 0.2, color = C.text_faint, align = "left" }

  local r = 4.6 * scale
  local drop_gap = 6 * scale
  local sep_w = gfx:measure(sep_str, sep_style)

  local parts = {}
  local total_w = 0
  if indoor_str then
    local w = gfx:measure(indoor_str, style_hi)
    parts[#parts + 1] = { kind = "indoor", text = indoor_str, w = w }
    total_w = total_w + w
  end
  if hum_str then
    if #parts > 0 then
      parts[#parts + 1] = { kind = "sep", w = sep_w }
      total_w = total_w + sep_w
    end
    local w = r * 2 + drop_gap + gfx:measure(hum_str, style_soft)
    parts[#parts + 1] = { kind = "hum", text = hum_str, w = w }
    total_w = total_w + w
  end
  if extra_tag then
    if #parts > 0 then
      parts[#parts + 1] = { kind = "sep", w = sep_w }
      total_w = total_w + sep_w
    end
    local w = gfx:measure(extra_tag, style_soft)
    parts[#parts + 1] = { kind = "tag", text = extra_tag, w = w }
    total_w = total_w + w
  end

  local x = cx - total_w / 2
  for _, p in ipairs(parts) do
    if p.kind == "indoor" then
      shadowed(gfx, p.text, x, base_y, style_hi)
    elseif p.kind == "sep" then
      gfx:text(sep_str, x, base_y, sep_style)
    elseif p.kind == "hum" then
      draw_droplet(gfx, x + r, base_y - fs * 0.36, r, C.cool_tint)
      shadowed(gfx, p.text, x + r * 2 + drop_gap, base_y, style_soft)
    else
      shadowed(gfx, p.text, x, base_y, style_soft)
    end
    x = x + p.w
  end
end

local function draw_mini_cloud(gfx, cx, cy, w, col)
  local h = w * 0.42
  gfx:rect(cx - w * 0.46, cy - h * 0.08, w * 0.92, h * 0.62, col, h * 0.31)
  gfx:circle(cx - w * 0.16, cy - h * 0.12, w * 0.24, col)
  gfx:circle(cx + w * 0.14, cy - h * 0.22, w * 0.29, col)
end

local function draw_weather_icon(gfx, cx, cy, cond, is_day)
  local sun_col = "#ffd166"
  local moon_col = "#c7dcff"
  local cloud_col = "#eef4fc"
  local rain_col = "#7cc8ff"

  if cond == "clear-night" or (cond == "sunny" and not is_day) then
    gfx:circle(cx, cy, 8.0, color.with_alpha(moon_col, 0.16))
    gfx:arc(cx + 0.5, cy, 5.2, 20, 225, 2.5, moon_col)
    return
  end

  if cond == "sunny" then
    gfx:circle(cx, cy, 8.5, color.with_alpha(sun_col, 0.20))
    local rays = {}
    for i = 0, 7 do
      geom.push_spoke(rays, 0, i * 45, 5.6, 8.0)
    end
    for i = 1, #rays, 2 do
      rays[i] = rays[i] + cx
      rays[i + 1] = rays[i + 1] + cy
    end
    gfx:lines(rays, 1.3, color.with_alpha(sun_col, 0.85))
    gfx:circle(cx, cy, 4.0, sun_col)
    return
  end

  if cond == "partlycloudy" then
    if is_day then
      gfx:circle(cx + 4.2, cy - 3.6, 6.0, color.with_alpha(sun_col, 0.20))
      gfx:circle(cx + 4.2, cy - 3.6, 3.6, sun_col)
    else
      gfx:arc(cx + 4.6, cy - 3.4, 3.6, 20, 225, 2.0, moon_col)
    end
    draw_mini_cloud(gfx, cx - 1.2, cy + 1.8, 14.5, cloud_col)
    return
  end

  if cond == "rainy" or cond == "pouring" then
    draw_mini_cloud(gfx, cx, cy - 1.5, 14.5, cloud_col)
    local drops = {}
    for _, ox in ipairs({ -3.6, 0.2, 4.0 }) do
      geom.push_line(drops, cx + ox, cy + 3.8, cx + ox - 1.3, cy + 7.4)
    end
    gfx:lines(drops, 1.4, rain_col)
    return
  end

  if cond == "lightning" or cond == "lightning-rainy" then
    draw_mini_cloud(gfx, cx, cy - 2.0, 14.5, cloud_col)
    local bolt = {}
    geom.push_line(bolt, cx + 0.8, cy + 2.5, cx - 1.6, cy + 5.6)
    geom.push_line(bolt, cx - 1.6, cy + 5.6, cx + 1.2, cy + 5.6)
    geom.push_line(bolt, cx + 1.2, cy + 5.6, cx - 1.0, cy + 9.0)
    gfx:lines(bolt, 1.5, sun_col)
    return
  end

  if cond == "snowy" or cond == "snowy-rainy" or cond == "hail" then
    draw_mini_cloud(gfx, cx, cy - 1.8, 14.5, cloud_col)
    gfx:circle(cx - 3.6, cy + 5.4, 1.4, "#ffffffdd")
    gfx:circle(cx + 0.2, cy + 6.6, 1.5, "#ffffffdd")
    gfx:circle(cx + 4.0, cy + 5.0, 1.3, "#ffffffdd")
    return
  end

  if cond == "fog" then
    draw_mini_cloud(gfx, cx, cy - 2.2, 13.5, color.with_alpha(cloud_col, 0.82))
    local mist = {}
    geom.push_line(mist, cx - 6.0, cy + 3.8, cx + 5.5, cy + 3.8)
    geom.push_line(mist, cx - 4.0, cy + 6.6, cx + 6.5, cy + 6.6)
    gfx:lines(mist, 1.4, "#ffffff88")
    return
  end

  if cond == "windy" or cond == "windy-variant" then
    local wind = {}
    geom.push_line(wind, cx - 7.5, cy - 2.4, cx + 5.5, cy - 2.4)
    geom.push_line(wind, cx - 5.0, cy + 1.2, cx + 7.5, cy + 1.2)
    geom.push_line(wind, cx - 6.5, cy + 4.8, cx + 2.5, cy + 4.8)
    gfx:lines(wind, 1.5, color.with_alpha(cloud_col, 0.88))
    return
  end

  draw_mini_cloud(gfx, cx, cy + 0.4, 15.5, cloud_col)
end

local function thermal_color(temp_c)
  if temp_c <= 0 then
    return "#5dbbff"
  elseif temp_c <= 10 then
    return color.mix("#5dbbff", "#8ae0d8", temp_c / 10)
  elseif temp_c <= 21 then
    return color.mix("#8ae0d8", "#ffd078", (temp_c - 10) / 11)
  elseif temp_c <= 30 then
    return color.mix("#ffd078", "#ff7052", (temp_c - 21) / 9)
  end
  return "#ff5a43"
end

-- Draws the refined weather band: [icon] 52°   43° ━━●━━ 60°
local function draw_weather_band(gfx, cx, base_y, weather, unit, is_day)
  local has_temp = type(weather.temp_c) == "number"
  local cond = weather.condition
  local daily = weather.forecast and weather.forecast.daily
  local today = type(daily) == "table" and daily[1] or nil
  local hi_c = today and type(today.temp_high_c) == "number" and today.temp_high_c or nil
  local lo_c = today and type(today.temp_low_c) == "number" and today.temp_low_c or nil
  local has_range = hi_c and lo_c and hi_c >= lo_c

  if not has_temp and not has_range then
    return false
  end

  local fs = L.forecast_size
  local scale = fs / 16.0
  local cur_str = has_temp and (thermostat.text(thermostat.shown(weather.temp_c, unit), unit) .. "°") or nil
  local lo_str = has_range and (thermostat.text(thermostat.shown(lo_c, unit), unit) .. "°") or nil
  local hi_str = has_range and (thermostat.text(thermostat.shown(hi_c, unit), unit) .. "°") or nil

  local cur_style = { font = "medium", size = fs, spacing = 0.2, color = C.text, align = "left" }
  local lo_style = { font = "regular", size = 13.5 * scale, spacing = 0.2, color = C.text_dim, align = "left" }
  local hi_style = { font = "medium", size = 13.5 * scale, spacing = 0.2, color = C.text_soft, align = "left" }

  local icon_w = cond and (18 * scale) or 0
  local icon_gap = (cond and cur_str) and (6 * scale) or 0
  local cur_w = cur_str and gfx:measure(cur_str, cur_style) or 0
  local left_w = icon_w + icon_gap + cur_w

  local group_gap = (left_w > 0 and has_range) and (15 * scale) or 0
  local lo_w = lo_str and gfx:measure(lo_str, lo_style) or 0
  local hi_w = hi_str and gfx:measure(hi_str, hi_style) or 0
  local bar_w = has_range and L.range_bar_w or 0
  local bar_pad = has_range and (7 * scale) or 0
  local right_w = has_range and (lo_w + bar_pad + bar_w + bar_pad + hi_w) or 0

  local total_w = left_w + group_gap + right_w
  local x = cx - total_w / 2
  local mid_y = base_y - fs * 0.34

  if cond then
    gfx:save()
    gfx:translate(x + icon_w / 2, mid_y)
    if scale ~= 1 then
      gfx:scale(scale, scale)
    end
    draw_weather_icon(gfx, 0, 0, cond, is_day)
    gfx:restore()
    x = x + icon_w + icon_gap
  end
  if cur_str then
    shadowed(gfx, cur_str, x, base_y, cur_style)
    x = x + cur_w
  end

  if has_range then
    x = x + group_gap
    gfx:text(lo_str, x, base_y - 0.5, lo_style)
    x = x + lo_w + bar_pad

    local bh = L.range_bar_h
    local by = mid_y - bh / 2
    local c_lo = thermal_color(lo_c)
    local c_hi = thermal_color(hi_c)

    gfx:rect(x, by, bar_w, bh, "#ffffff1a", bh / 2)
    local segs = 12
    local seg_w = bar_w / segs
    for i = 0, segs - 1 do
      local p = (i + 0.5) / segs
      local col = color.mix(c_lo, c_hi, p)
      local rad = (i == 0 or i == segs - 1) and (bh / 2) or 0
      gfx:rect(x + i * seg_w, by, seg_w + 0.6, bh, color.with_alpha(col, 0.90), rad)
    end

    if has_temp then
      local span = math.max(0.5, hi_c - lo_c)
      local f = anim.clamp((weather.temp_c - lo_c) / span, 0, 1)
      local dot_x = x + f * bar_w
      gfx:circle(dot_x, mid_y, 4.5 * scale, "#070a12c0")
      gfx:circle(dot_x, mid_y, 2.8 * scale, WHITE)
    end

    x = x + bar_w + bar_pad
    gfx:text(hi_str, x, base_y - 0.5, hi_style)
  end

  return true
end

function home.draw(gfx, ui)
  local size = ui.dial.size
  local c = size / 2
  local t = ui.thermostat
  local clock = ui.clock
  local weather = ui.nest and ui.nest.weather or {}

  local raw_dt = last_now and (ui.now - last_now) or 0
  local dt = (raw_dt > 0 and raw_dt <= 0.25) and raw_dt or (raw_dt > 0.25 and 0.016 or 0)
  last_now = ui.now

  local day_flag = is_daytime(clock, weather)
  local stops = resolve_backdrop(t)
  local accent, glow_color, status_text, is_running = resolve_status(t)

  -- Detect HVAC kick-on to trigger the 1.35s ignition sweep & ring surge.
  local active_hvac = is_running and t.hvac or "idle"
  if active_hvac ~= "idle" and prev_hvac ~= active_hvac then
    ignite_at = ui.now
    if prev_hvac == nil then
      run_p = 1
    end
  end
  prev_hvac = active_hvac

  local desired_run = is_running and 1 or 0
  if dt > 0 then
    local rate = is_running and 2.6 or 1.8
    local next_run = run_p + (desired_run - run_p) * (1 - math.exp(-rate * dt))
    if math.abs(next_run - desired_run) < 0.008 then
      run_p = desired_run
    else
      run_p = next_run
    end
  else
    run_p = desired_run
  end

  local ignite_dur = 1.35
  local ignite_elapsed = ui.now - ignite_at
  local ignite_p = (is_running and ignite_elapsed >= 0 and ignite_elapsed < ignite_dur)
      and (ignite_elapsed / ignite_dur)
    or 0

  local rain_amt, snow_amt, has_lightning = precip_profile(weather.condition)
  local turn_p, turn_anim = turn_morph(gfx, ui, dt)
  local rest_p = 1 - turn_p
  local hvac_anim = is_running or (run_p > 0.01 and run_p < 0.99) or ignite_p > 0
  local animating = turn_anim or hvac_anim or rain_amt > 0 or snow_amt > 0 or has_lightning

  -- 1. Obsidian backdrop + subtle mode-armed tint + active animations + far precipitation.
  draw_backdrop(gfx, size, c, t, stops, glow_color, turn_p, run_p, ui.now, ignite_p)
  if rain_amt > 0 or snow_amt > 0 or has_lightning then
    ensure_precip_sprites(gfx)
    draw_rain(gfx, size, ui.now, rain_amt, "far")
    draw_snow(gfx, size, ui.now, snow_amt, "far")
    draw_lightning(gfx, size, ui.now, has_lightning)
  end

  -- 2. Dynamic outer ring: serene single line at rest -> lit precision ticks on turn.
  draw_resting_track(gfx, size, c, t, rest_p)

  local cur_a = temp_to_angle(t, t.current)
  local eco_low, eco_high, safety_low, safety_high = resolve_limits(ui, t)
  local is_eco_mode = t.mode ~= "off" and not t.range and (t.eco or t.mode == "eco")
  local eco_lo = is_eco_mode and (eco_low or ((not eco_low and not eco_high) and safety_low or nil)) or nil
  local eco_hi = is_eco_mode and (eco_high or ((not eco_low and not eco_high) and safety_high or nil)) or nil
  local eco_uses_safety = is_eco_mode and not eco_low and not eco_high and (safety_low ~= nil or safety_high ~= nil)

  if t.mode == "heat-cool" then
    local low_a = temp_to_angle(t, t.low + (t.range == "low" and t.nudge or 0))
    local high_a = temp_to_angle(t, t.high + (t.range == "high" and t.nudge or 0))
    if rest_p > 0.01 then
      if high_a > low_a then
        gfx:gradient_arc(
          c,
          c,
          R.r,
          low_a,
          high_a,
          R.active_w,
          color.with_alpha(C.heat, rest_p),
          color.with_alpha(C.cool, rest_p)
        )
      end
      draw_room_dot(gfx, c, cur_a, rest_p)
      draw_resting_dot(gfx, c, low_a, C.heat, rest_p)
      draw_resting_dot(gfx, c, high_a, C.cool, rest_p)
      if is_running then
        local anim_target = t.hvac == "heating" and low_a or high_a
        draw_active_ring_effect(gfx, c, cur_a, anim_target, accent, ui.now, ignite_p, run_p, rest_p)
      end
    end
    draw_turn_scale(gfx, size, c, t, cur_a, low_a, low_a, high_a, accent, turn_p)
  elseif is_eco_mode then
    pointer_angle = nil
    local low_a = eco_lo and temp_to_angle(t, eco_lo) or nil
    local high_a = eco_hi and temp_to_angle(t, eco_hi) or nil
    if rest_p > 0.01 then
      if low_a and high_a and high_a > low_a then
        gfx:gradient_arc(
          c,
          c,
          R.r,
          low_a,
          high_a,
          R.active_w,
          color.with_alpha(color.mix(C.heat, C.eco, 0.35), rest_p * 0.85),
          color.with_alpha(color.mix(C.cool, C.eco, 0.35), rest_p * 0.85)
        )
      elseif is_running and ((t.hvac == "heating" and low_a) or (t.hvac == "cooling" and high_a)) then
        local target_a = t.hvac == "heating" and low_a or high_a
        local a0, a1 = math.min(cur_a, target_a), math.max(cur_a, target_a)
        if a1 - a0 > 0.6 then
          gfx:gradient_arc(
            c,
            c,
            R.r,
            a0,
            a1,
            R.active_w,
            color.with_alpha(accent, (cur_a <= target_a and 0.25 or 1.0) * rest_p),
            color.with_alpha(accent, (cur_a <= target_a and 1.0 or 0.25) * rest_p)
          )
        end
      end
      draw_room_dot(gfx, c, cur_a, rest_p)
      if low_a then
        draw_resting_dot(gfx, c, low_a, C.heat, rest_p)
      end
      if high_a then
        draw_resting_dot(gfx, c, high_a, C.cool, rest_p)
      end
      if is_running then
        local anim_target = (t.hvac == "heating" and low_a) or (t.hvac == "cooling" and high_a) or nil
        if anim_target then
          draw_active_ring_effect(gfx, c, cur_a, anim_target, accent, ui.now, ignite_p, run_p, rest_p)
        end
      end
    end
  elseif t.mode ~= "off" then
    local desired_a = temp_to_angle(t, t.target + t.nudge)
    if pointer_angle == nil or ui.now - ui.changed.turned < 0.15 then
      pointer_angle = desired_a
    else
      local next_a = pointer_angle + (desired_a - pointer_angle) * (1 - math.exp(-M.glide * dt))
      if math.abs(next_a - desired_a) < 0.08 then
        pointer_angle = desired_a
      else
        pointer_angle = next_a
        animating = true
      end
    end

    local a0 = math.min(cur_a, pointer_angle)
    local a1 = math.max(cur_a, pointer_angle)
    if rest_p > 0.01 then
      if a1 - a0 > 0.6 then
        local start_col = cur_a <= pointer_angle and color.with_alpha(accent, 0.25 * rest_p)
          or color.with_alpha(accent, rest_p)
        local stop_col = cur_a <= pointer_angle and color.with_alpha(accent, rest_p)
          or color.with_alpha(accent, 0.25 * rest_p)
        gfx:gradient_arc(c, c, R.r, a0, a1, R.active_w, start_col, stop_col)
      end
      draw_room_dot(gfx, c, cur_a, rest_p)
      draw_resting_dot(gfx, c, pointer_angle, accent, rest_p)
      if is_running then
        draw_active_ring_effect(gfx, c, cur_a, pointer_angle, accent, ui.now, ignite_p, run_p, rest_p)
      end
    end
    draw_turn_scale(gfx, size, c, t, cur_a, pointer_angle, a0, a1, accent, turn_p)
  else
    pointer_angle = nil
    draw_room_dot(gfx, c, cur_a, rest_p * 0.7)
  end

  -- 3. Top crown: clean status eyebrow with Eco leaf or synced pulsing live dot.
  local status_style = {
    font = "medium",
    size = L.status_size,
    spacing = 1.8,
    color = color.mix(accent, C.text, 0.25),
    align = "center",
  }
  local status_w = gfx:measure(status_text, status_style)
  local show_leaf = is_eco_mode or (t.leaf_on and t.mode ~= "off")
  local is_locked = type(ui.nest) == "table"
    and type(ui.nest.device) == "table"
    and ui.nest.device.temperature_lock == true
  local icon_y = L.status_y - L.status_size * 0.34
  local right_x = c + status_w / 2 + 14

  if is_running then
    local dot_breathe = 0.5 + 0.5 * math.sin(ui.now * (2 * math.pi / 2.8))
    draw_live_dot(gfx, c - status_w / 2 - 13, L.status_y - L.status_size * 0.32, accent, dot_breathe)
    animating = true
    if show_leaf then
      draw_eco_leaf(gfx, right_x + 2, icon_y, 13 * 1.12, C.eco)
      right_x = right_x + 20
    end
  elseif show_leaf then
    draw_eco_leaf(
      gfx,
      c - status_w / 2 - 16,
      icon_y,
      (is_eco_mode and 15 or 13) * 1.15,
      C.eco
    )
  end
  if is_locked then
    draw_lock_icon(gfx, right_x + 2, icon_y + 1, 13, C.text_soft)
  end
  shadowed(gfx, status_text, c, L.status_y, status_style)

  -- 4. Commanding floating hero temperature (constant font size avoids FreeType stutter).
  if t.mode == "off" then
    shadowed(gfx, tr("Off"), c, L.target_y - 14, {
      font = "light",
      size = L.off_size,
      color = C.text_soft,
      align = "center",
    })
  elseif is_eco_mode then
    local min_lbl = eco_uses_safety and tr("SAFETY MIN") or tr("MIN")
    local max_lbl = eco_uses_safety and tr("SAFETY MAX") or tr("MAX")
    local cap_style_lo = {
      font = "medium",
      size = 13.5,
      spacing = 1.4,
      color = color.mix(C.heat, C.text_dim, 0.45),
      align = "center",
    }
    local cap_style_hi = {
      font = "medium",
      size = 13.5,
      spacing = 1.4,
      color = color.mix(C.cool, C.text_dim, 0.45),
      align = "center",
    }
    if eco_lo and eco_hi then
      draw_hero_temp(gfx, eco_lo, t.unit, c - L.range_gap, L.range_y, L.range_size, C.text)
      shadowed(gfx, "·", c, L.range_y - 24, {
        font = "light",
        size = 48,
        color = C.text_dim,
        align = "center",
      })
      draw_hero_temp(gfx, eco_hi, t.unit, c + L.range_gap, L.range_y, L.range_size, C.text)
      gfx:text(min_lbl, c - L.range_gap, L.range_y + 23, cap_style_lo)
      gfx:text(max_lbl, c + L.range_gap, L.range_y + 23, cap_style_hi)
    elseif eco_lo then
      draw_hero_temp(gfx, eco_lo, t.unit, c, L.range_y + 4, 126, C.text)
      gfx:text(eco_uses_safety and tr("SAFETY MIN") or tr("ECO MIN"), c, L.range_y + 27, cap_style_lo)
    elseif eco_hi then
      draw_hero_temp(gfx, eco_hi, t.unit, c, L.range_y + 4, 126, C.text)
      gfx:text(eco_uses_safety and tr("SAFETY MAX") or tr("ECO MAX"), c, L.range_y + 27, cap_style_hi)
    else
      shadowed(gfx, tr("Eco"), c, L.target_y - 14, {
        font = "light",
        size = L.off_size,
        color = C.text_soft,
        align = "center",
      })
    end
  elseif t.mode == "heat-cool" then
    local low_col = (t.range == "high") and C.text_faint or C.text
    local high_col = (t.range == "low") and C.text_faint or C.text
    draw_hero_temp(gfx, t.low, t.unit, c - L.range_gap, L.range_y, L.range_size, low_col)
    shadowed(gfx, "·", c, L.range_y - 24, {
      font = "light",
      size = 48,
      color = C.text_dim,
      align = "center",
    })
    draw_hero_temp(gfx, t.high, t.unit, c + L.range_gap, L.range_y, L.range_size, high_col)
  else
    draw_hero_temp(gfx, t.target, t.unit, c, L.target_y, L.target_size, C.text)
  end

  -- 5. Indoor temp + droplet humidity % + active/safety flags directly below hero.
  local indoor_str = tr("Indoor") .. " " .. thermostat.text(t.current, t.unit) .. "°"
  local tag_parts = {}
  if t.safety then
    tag_parts[#tag_parts + 1] = tr("Safety")
  elseif t.mode == "off" and (safety_low or safety_high) then
    if safety_low and safety_high then
      tag_parts[#tag_parts + 1] = tr("Safety")
        .. " "
        .. thermostat.text(safety_low, t.unit)
        .. "°–"
        .. thermostat.text(safety_high, t.unit)
        .. "°"
    elseif safety_low then
      tag_parts[#tag_parts + 1] = tr("Safety") .. " " .. thermostat.text(safety_low, t.unit) .. "°"
    else
      tag_parts[#tag_parts + 1] = tr("Safety") .. " " .. thermostat.text(safety_high, t.unit) .. "°"
    end
  end
  if ui.fan_on then
    tag_parts[#tag_parts + 1] = tr("Fan")
  end
  if t.sunblock then
    tag_parts[#tag_parts + 1] = tr("Sunblock")
  elseif t.preconditioning then
    tag_parts[#tag_parts + 1] = tr("Early-On")
  end
  local extra_tag = #tag_parts > 0 and table.concat(tag_parts, " · ") or nil
  draw_info_line(gfx, c, L.info_y, t.humidity, indoor_str, extra_tag)

  -- 6. Bottom chin: refined weather icon + thermal range bar + live time.
  local drew_weather = draw_weather_band(gfx, c, L.forecast_y, weather, t.unit, day_flag)
  shadowed(gfx, clock_label(clock), c, drew_weather and L.clock_y or (L.clock_y - 16), {
    font = "medium",
    size = L.clock_size,
    spacing = 0.8,
    color = C.text_soft,
    align = "center",
  })

  -- 7. Subtle foreground parallax layer for rain / snow.
  if rain_amt > 0 or snow_amt > 0 then
    draw_rain(gfx, size, ui.now, rain_amt, "near")
    draw_snow(gfx, size, ui.now, snow_amt, "near")
  end

  gfx:wake(thermostat.next_minute(clock))
  return animating
end

return home
