# $1 is 0 when the package is being removed rather than upgraded.
if [ "$1" -eq 0 ] && [ -d /run/systemd/system ]; then
    systemctl disable --now polymervcs-server.service || :
fi
