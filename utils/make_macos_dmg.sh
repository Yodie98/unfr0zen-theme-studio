#!/bin/sh
# Package a compiled macOS unfr0zen-theme-studio binary into an .app bundle and .dmg.
# Usage: sh utils/make_macos_dmg.sh <binary-path> <output-dmg-path>
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
bin=${1:?missing binary path}
out_dmg=${2:?missing output dmg path}

app_name="unfr0zen Theme Studio"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

app_dir="$stage/$app_name.app"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"

cp "$bin" "$app_dir/Contents/MacOS/unfr0zen-theme-studio"
chmod +x "$app_dir/Contents/MacOS/unfr0zen-theme-studio"

# Build AppIcon.icns from assets/icon.png when sips + iconutil are available.
if [ -f "$root/assets/icon.png" ] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
    iconset="$stage/AppIcon.iconset"
    mkdir -p "$iconset"
    for sz in 16 32 128 256 512; do
        sips -z "$sz" "$sz" "$root/assets/icon.png" --out "$iconset/icon_${sz}x${sz}.png" >/dev/null
        sz2=$((sz * 2))
        sips -z "$sz2" "$sz2" "$root/assets/icon.png" --out "$iconset/icon_${sz}x${sz}@2x.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o "$app_dir/Contents/Resources/AppIcon.icns"
    rm -rf "$iconset"
fi

version=$(awk -F'"' '/^version *= *"/ {print $2; exit}' "$root/studio/Cargo.toml")
version=${version:-0.2.3}

printf 'APPL????' >"$app_dir/Contents/PkgInfo"

cat >"$app_dir/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDisplayName</key>
    <string>unfr0zen Theme Studio</string>
    <key>CFBundleExecutable</key>
    <string>unfr0zen-theme-studio</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>com.yodie.unfr0zen-theme-studio</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>unfr0zen Theme Studio</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${version}</string>
    <key>CFBundleVersion</key>
    <string>${version}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
EOF

# Ad-hoc sign the .app bundle so Apple Silicon Gatekeeper recognizes a valid sealed bundle.
if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$app_dir"
    codesign --verify --deep --strict "$app_dir"
fi

dmg_root="$stage/dmg"
mkdir -p "$dmg_root"
mv "$app_dir" "$dmg_root/"
ln -s /Applications "$dmg_root/Applications"

mkdir -p "$(dirname "$out_dmg")"
rm -f "$out_dmg"
hdiutil create -volname "$app_name" -srcfolder "$dmg_root" -ov -format UDZO "$out_dmg" >/dev/null
echo "Packaged $out_dmg"
