#!/usr/bin/env bash
# Sets up the LaunchAgent that runs `make cron` every 5 days (a free-team build stops launching after 7).
# Skips when the agent is already loaded; FORCE=1 rewrites the plist and reloads it.
# Note: RunAtLoad makes the first run start right away (a full rebuild, quits a running Oxkey).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LABEL=local.reinstall-oxkey
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
LOGS="$HOME/Library/Logs/oxkey"
DOMAIN="gui/$(id -u)"

if launchctl print "$DOMAIN/$LABEL" >/dev/null 2>&1; then
  if [ "${FORCE:-0}" != 1 ]; then
    echo "$LABEL is already loaded ($PLIST). FORCE=1 make cron-setup reinstalls it."
    exit 0
  fi
  launchctl bootout "$DOMAIN/$LABEL"
fi

mkdir -p "$LOGS" "$(dirname "$PLIST")"
cat > "$PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
    <dict>
        <key>Label</key>
        <string>$LABEL</string>
        <key>ProgramArguments</key>
        <array>
            <string>/bin/zsh</string>
            <string>-c</string>
            <string>export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:\$PATH"; cd "$ROOT" &amp;&amp; make cron</string>
        </array>
        <key>StartInterval</key>
        <integer>432000</integer>
        <key>RunAtLoad</key>
        <true/>
        <key>StandardOutPath</key>
        <string>$LOGS/reinstall-oxkey-cron.out.log</string>
        <key>StandardErrorPath</key>
        <string>$LOGS/reinstall-oxkey-cron.err.log</string>
    </dict>
</plist>
PLIST
plutil -lint "$PLIST" >/dev/null
launchctl bootstrap "$DOMAIN" "$PLIST"
echo "Loaded $LABEL: runs now, then every 5 days. Logs: $LOGS"
