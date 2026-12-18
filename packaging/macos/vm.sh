#!/bin/bash
# Builds, signs and notarizes the macOS installers it's given in one new Tart VM made from TART_IMAGE, puts them in
# dist/macos, and deletes the VM. Given test, it runs every test in the workspace in the VM instead (see
# packaging/test.sh). Run it from the workspace root on the Mac that hosts the VMs.
# Usage: vm.sh server client (or just one of them), vm.sh test, or vm.sh clean to delete VMs that earlier runs left
# behind.
# Once the VM is ready, the signing secrets, APPLE_APPLICATION_P12, APPLE_INSTALLER_P12, their _PASSWORD secrets and
# APPLE_NOTARY_API_KEY, are written into it as files for sign.sh and notarize.sh. REVISION, REQUIRE_SIGNING and
# RELEASE_TESTS are passed on to ci.sh, along with the name of the cache disk's volume.
# The host has room for only one VM, so any VM an earlier run left behind is deleted before a new one is made.
set -euo pipefail
prefix=polymervcs-ci-

# Usage: remove <VM name>
remove() {
    tart stop "$1" 2> /dev/null || true
    tart delete "$1" 2> /dev/null || true
}

clean() {
    tart list --source local --quiet | while read -r name; do
        case "$name" in
        "$prefix"*) remove "$name" ;;
        esac
    done
}

if [ "${1:-}" = clean ]; then
    clean
    exit 0
fi
# With no arguments, this checks a single empty one, so the usage is shown.
for product in "${@:-}"; do
    case "$product" in
    server | client | test) ;;
    *)
        echo "usage: $0 server|client|test... or $0 clean" >&2
        exit 2
        ;;
    esac
done

clean
vm=${prefix}build
# The Rust toolchain, the cargo registry and the target folder are kept on this disk image, which every VM gets as a
# second disk. A shared folder can't hold them: the host keeps a file open for each file the VM reads through one, and
# runs out of files partway through the cargo registry.
cache=$HOME/.cache/polymervcs-macos.asif
cache_volume=polymervcs-cache
out=$PWD/dist/macos
log=${RUNNER_TEMP:-/tmp}/$vm.log
rm -rf "$out"
mkdir -p "$out" "${cache%/*}"
if [ ! -e "$cache" ]; then
    # ASIF images are sparse, so the image only grows as the VMs fill it.
    diskutil image create blank --format ASIF --size 100G --volumeName "$cache_volume" "$cache"
fi

# tart clone only pulls an image it doesn't have yet, so this fetches the newest one behind TART_IMAGE's tag.
tart pull "${TART_IMAGE:?}"
tart clone "$TART_IMAGE" "$vm"
cleanup() {
    # tart stop may cut the VM off before it has written everything to the cache disk.
    tart exec "$vm" /bin/sync 2> /dev/null || true
    tart stop "$vm" 2> /dev/null || true
    # tart run exits once the VM has stopped, which frees its memory before the next VM starts.
    wait || true
    tart delete "$vm" 2> /dev/null || true
    # The cache disk image is sparse, so it can't grow once the host's disk is full, whatever the VM sees as free on it.
    df -h "${cache%/*}"
}
trap cleanup EXIT
tart set "$vm" --cpu "$(sysctl -n hw.ncpu)" --memory "$(( $(sysctl -n hw.memsize) / 1048576 * 3 / 4 ))"
tart run "$vm" --no-graphics --no-audio --no-clipboard \
    --dir="src:$PWD:ro" \
    --disk="$cache" \
    --dir="out:$out" \
    > "$log" 2>&1 &
ready=0
for _ in $(seq 150); do
    if tart exec "$vm" true 2> /dev/null; then
        ready=1
        break
    fi
    sleep 2
done
if [ "$ready" = 0 ]; then
    echo "vm.sh: the VM's guest agent didn't answer" >&2
    cat "$log" >&2
    exit 1
fi

# The signing files go in a folder that only the VM's user can read. They're written from tart exec's standard input,
# so the secrets never reach the host's disk or a command line.
signing=$(tart exec "$vm" /usr/bin/mktemp -d)
# Usage: inject <file name>
inject() {
    # shellcheck disable=SC2016 # the VM's sh expands $1, the path after "sh".
    tart exec -i "$vm" /bin/sh -c 'cat > "$1"' sh "$signing/$1"
}
if [ -n "${APPLE_APPLICATION_P12:-}" ]; then
    printf '%s' "$APPLE_APPLICATION_P12" | base64 --decode | inject application.p12
    printf '%s' "${APPLE_APPLICATION_P12_PASSWORD:-}" | inject application.password
fi
if [ -n "${APPLE_INSTALLER_P12:-}" ]; then
    printf '%s' "$APPLE_INSTALLER_P12" | base64 --decode | inject installer.p12
    printf '%s' "${APPLE_INSTALLER_P12_PASSWORD:-}" | inject installer.password
fi
if [ -n "${APPLE_NOTARY_API_KEY:-}" ]; then
    printf '%s' "$APPLE_NOTARY_API_KEY" | inject notary-api-key.json
fi

tart exec "$vm" /usr/bin/env CACHE_VOLUME="$cache_volume" APPLE_SIGNING_DIR="$signing" REVISION="${REVISION:-1}" \
    REQUIRE_SIGNING="${REQUIRE_SIGNING:-0}" RELEASE_TESTS="${RELEASE_TESTS:-}" \
    /bin/bash "/Volumes/My Shared Files/src/packaging/macos/ci.sh" "$@"
