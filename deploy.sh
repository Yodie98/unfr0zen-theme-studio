#!/bin/sh
# Deploy a theme folder from themes/<name> to an unfr0zen Nest thermostat over SSH.
# Usage: ./deploy.sh <theme-name> [root@thermostat-ip]
# Optional env vars: NEST_HOST, NEST_SSH_PASS (defaults to unfr0zen)
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
theme=${1:-}
host=${2:-${NEST_HOST:-}}
pass=${NEST_SSH_PASS:-unfr0zen}

if [ -z "$theme" ] || [ -z "$host" ]; then
    echo "Usage: $0 <theme-name> <root@thermostat-ip>" >&2
    echo "   or: NEST_HOST=root@<ip> $0 <theme-name>" >&2
    exit 1
fi

src="$root/themes/$theme"
if [ ! -f "$src/theme.lua" ]; then
    echo "Theme not found: $src/theme.lua" >&2
    exit 1
fi

case "$theme" in
    *[!A-Za-z0-9_-]* | "")
        echo "Invalid theme id: $theme (letters, digits, - and _ only)" >&2
        exit 1
        ;;
esac

askpass=$(mktemp)
trap 'rm -f "$askpass"' EXIT
printf '#!/bin/sh\necho %s\n' "$pass" >"$askpass"
chmod 700 "$askpass"

remote_dir="/media/scratch/.unfr0zen/themes/$theme"
tmp_dir="/media/scratch/.unfr0zen/themes/.$theme.new"

COPYFILE_DISABLE=1 tar -C "$src" -cf - . | \
    SSH_ASKPASS="$askpass" SSH_ASKPASS_REQUIRE=force DISPLAY=:0 \
    ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5 "$host" \
    "set -e; rm -rf '$tmp_dir'; mkdir -p '$tmp_dir'; tar -C '$tmp_dir' -xf -; rm -rf '$remote_dir'; mv '$tmp_dir' '$remote_dir'; sync; if [ -d /var/run/unfr0zen ]; then printf '%s\n' '$theme' > /var/run/unfr0zen/theme.request; fi"

echo "Deployed and requested reload of '$theme' on $host:$remote_dir"
