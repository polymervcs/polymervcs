#!/bin/sh
# Removes the PolymerVCS server. Its repositories, config and logs, and the _polymervcs user that owns them, stay
# unless --delete-data is given.
# Usage: sudo /usr/local/lib/polymervcs-server/uninstall.sh [--delete-data]
set -eu
if [ "$(id -u)" != 0 ]; then
    echo "Run it with sudo." >&2
    exit 1
fi

launchctl bootout system/com.polymervcs.server 2>/dev/null || :
/usr/libexec/ApplicationFirewall/socketfilterfw --remove /usr/local/lib/polymervcs-server/pvcsserver >/dev/null 2>&1 || :
rm -f /Library/LaunchDaemons/com.polymervcs.server.plist
rm -rf /usr/local/lib/polymervcs-server
pkgutil --forget com.polymervcs.server >/dev/null 2>&1 || :

if [ "${1:-}" = --delete-data ]; then
    rm -rf "/Library/Application Support/PolymerVCS Server" "/Library/Logs/PolymerVCS Server"
    dscl . -delete /Users/_polymervcs 2>/dev/null || :
    dscl . -delete /Groups/_polymervcs 2>/dev/null || :
fi
echo "PolymerVCS Server is uninstalled."
