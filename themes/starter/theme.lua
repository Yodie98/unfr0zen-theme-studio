-- Starter: minimal self-contained template for building new unfr0zen themes.
local home = require("home")

return {
  name = "Starter",
  api = 1,
  design = 480,
  fonts = {
    light = "fonts/Figtree-Light.ttf",
    medium = "fonts/Figtree-Medium.ttf",
  },
  draw = home.draw,
}
