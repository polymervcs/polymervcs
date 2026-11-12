# Server data in /var/lib/polymervcs-server is left in place.
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
    # $1 is 1 or more on an upgrade.
    if [ "$1" -ge 1 ]; then
        systemctl try-restart polymervcs-server.service || :
    fi
fi

# The package doesn't own its directories (cargo-generate-rpm's `dir` assets don't work), so rpm leaves them behind.
# Only empty ones are removed, as rpm would for owned directories.
if [ "$1" -eq 0 ]; then
    rmdir /usr/lib/polymervcs-server/public/assets /usr/lib/polymervcs-server/public /usr/lib/polymervcs-server \
        /etc/polymervcs-server 2>/dev/null || :
fi
