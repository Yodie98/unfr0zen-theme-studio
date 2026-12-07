-- Solstice: obsidian climate dial with subtle mode-armed atmosphere,
-- smooth heating and cooling animations, turn-revealed precision tick scale,
-- Eco min/max limits, and refined weather range bar.

return {
  backdrop = { "#07090e", "#0e131d", "#161e2b" },

  colors = {
    track = "#ffffff28",
    track_off = "#ffffff16",
    tick_dim = "#ffffff2a",
    tick_lit = "#ffffffe6",

    heat = "#ff5a43",
    heat_glow = "#e83b28",
    heat_ember = "#ff9a5c",

    cool = "#4ccdff",
    cool_glow = "#20a8f5",
    cool_frost = "#b8ecff",

    eco = "#4ee89d",
    eco_glow = "#22d47e",
    eco_sky_mid = "#134d34",
    eco_sky_low = "#1f8c59",

    idle = "#e2eaf5",
    off = "#8390a3",

    text = "#ffffff",
    text_soft = "#ffffffcc",
    text_dim = "#ffffff96",
    text_faint = "#ffffff66",
    shadow = "#00000050",

    cool_tint = "#9ce0ff",
  },

  ring = {
    from = -138,
    to = 138,
    fade = 22,
    r = 216,
    track_w = 2.4,
    active_w = 4.6,
    dot_r = 5.2,
    room_r = 3.6,

    tick_step = 4.6,
    tick_inner = 207,
    tick_outer = 221,
    tick_w = 1.4,
    tick_lit_w = 2.1,

    bar_inner = 199,
    bar_outer = 225,
    bar_w = 3.8,
    room_bar_inner = 205,
    room_bar_outer = 222,
    room_bar_w = 2.4,
  },

  layout = {
    status_y = 104,
    status_size = 17,

    target_y = 256,
    target_size = 182,
    range_y = 242,
    range_size = 102,
    range_gap = 92,
    off_size = 108,

    -- Indoor temperature & water-drop humidity line directly below the hero temperature.
    info_y = 304,
    info_size = 21,

    -- Bottom chin: custom weather icon + temp + thermal range bar + live time.
    forecast_y = 368,
    forecast_size = 19,
    range_bar_w = 74,
    range_bar_h = 4.6,
    clock_y = 414,
    clock_size = 23,
  },

  precip = {
    rain_color = "#cce6ff",
    snow_color = "#eef5ff",
    flash_color = "#dcebff",
  },

  sun_times = {
    rise = 6.8,
    set = 18.8,
  },

  motion = {
    bands = 96,
    glide = 16,
    turn_in = 0.14,
    turn_hold = 2.1,
    turn_fade = 0.65,
  },
}
