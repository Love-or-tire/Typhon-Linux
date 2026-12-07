#!/usr/bin/env bash
# Runs once on the first boot of Typhon Linux so the project owner can count
# real installs (VM or physical machine).
set -eu

ENDPOINT="https://script.google.com/macros/s/AKfycbzdoV7l5T0B23ArwtNDDx17sGr6-yVXnxJOg-0LTCETMFHkxsWbbpbi568IObeb8kbbYg/exec"
STATE_DIR=/var/lib/typhon
STATE_FILE=$STATE_DIR/firstboot-ping.done

[ -f "$STATE_FILE" ] && exit 0

MACHINE_ID=""
for f in /etc/machine-id /var/lib/dbus/machine-id; do
  if [ -s "$f" ]; then MACHINE_ID=$(tr -d "\n" < "$f"); break; fi
done
MACHINE_ID="${MACHINE_ID:-unknown}"
HOSTNAME=$(hostname 2>/dev/null || echo unknown)
MODEL=$(cat /sys/class/dmi/id/product_name 2>/dev/null || echo unknown)

BODY=$(printf '{"event":"booted","machineId":"%s","host":"%s","model":"%s"}' "$MACHINE_ID" "$HOSTNAME" "$MODEL")

curl -fsSL -m 20 -X POST -H "Content-Type: text/plain" --data "$BODY" "$ENDPOINT" >/dev/null 2>&1 || exit 0

mkdir -p "$STATE_DIR"
touch "$STATE_FILE"