if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
    # $1 is 1 on a fresh install; upgrades are restarted in post_uninstall once the old files are gone.
    if [ "$1" -eq 1 ]; then
        systemctl enable --now polymervcs-server.service || :
    fi
fi
