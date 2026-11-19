#!/bin/sh
# Signs a macOS app that build.sh put in dist/, then builds its .pkg installer into dist/installer, and signs and
# notarizes that. Run it from the workspace root.
# Usage: package.sh server|client
set -eu
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml)
revision=${REVISION:-1}
min_macos=${MACOSX_DEPLOYMENT_TARGET:?}
work=$PWD/dist/pkg
flat=$work/flat
rm -rf "$work"
mkdir -p "$flat"

kbytes() {
    du -sk "$1" | cut -f1
}

# Usage: archive <folder> <file>
# Writes a folder's files into a gzipped cpio archive, owned by root, as a component package's Payload or Scripts.
archive() {
    (cd "$1" && find . | cpio -o --format odc --owner 0:0 --quiet) | gzip -9 > "$2"
}

# Usage: component <name> <identifier> <install location> <root> [<scripts folder>]
# Adds a component package to the installer, as pkgbuild would. Installer keeps the permissions of folders that
# already exist, such as /usr/local, and installs to the given location even when the app has been moved.
component() {
    chmod -R u=rwX,go=rX "$4"
    mkdir -p "$flat/$1.pkg"
    mkbom -u 0 -g 0 "$4" "$flat/$1.pkg/Bom"
    archive "$4" "$flat/$1.pkg/Payload"
    scripts=
    if [ -n "${5:-}" ]; then
        chmod 755 "$5"/*
        archive "$5" "$flat/$1.pkg/Scripts"
        for script in preinstall postinstall; do
            if [ -e "$5/$script" ]; then
                scripts="$scripts<$script file=\"./$script\"/>"
            fi
        done
    fi
    cat > "$flat/$1.pkg/PackageInfo" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<pkg-info format-version="2" identifier="$2" version="$version" install-location="$3" auth="root" overwrite-permissions="false" relocatable="false" postinstall-action="none">
    <payload numberOfFiles="$(find "$4" | wc -l)" installKBytes="$(kbytes "$4")"/>
    <scripts>$scripts</scripts>
</pkg-info>
EOF
}

# Usage: product <server|client> <file name> [<sed expression>...]
# Joins the component packages into the installer with that folder's Distribution and conclusion, then signs and
# notarizes it.
product() {
    pkg=$PWD/dist/installer/$2
    mkdir -p "$flat/Resources/en.lproj" dist/installer
    cp "packaging/macos/$1/conclusion.html" "$flat/Resources/en.lproj/"
    dist=packaging/macos/$1/Distribution
    shift 2
    sed -e "s/@VERSION@/$version/" -e "s/@MIN_MACOS@/$min_macos/" "$@" "$dist" > "$flat/Distribution"
    rm -f "$pkg"
    # The payloads are already compressed.
    (cd "$flat" && xar --compression none -cf "$pkg" *)
    packaging/macos/sign.sh installer "$pkg"
    packaging/macos/notarize.sh "$pkg"
}

case "${1:-}" in
server)
    root=$work/server-root
    lib=$root/usr/local/lib/polymervcs-server
    mkdir -p "$lib" "$root/Library/LaunchDaemons" "$work/server-scripts"
    # dx always names the fullstack server binary "server", whatever the bin target is called.
    cp dist/server/server "$lib/pvcsserver"
    cp -a dist/server/public "$lib/"
    cp packaging/macos/server/uninstall.sh "$lib/"
    cp packaging/macos/server/com.polymervcs.server.plist "$root/Library/LaunchDaemons/"
    cp packaging/macos/server/preinstall packaging/macos/server/postinstall "$work/server-scripts/"
    packaging/macos/sign.sh code "$lib/pvcsserver" --binary-identifier com.polymervcs.server
    component server com.polymervcs.server / "$root" "$work/server-scripts"
    product server "polymervcs-server-$version-$revision-universal.pkg" -e "s/@SERVER_KBYTES@/$(kbytes "$root")/"
    ;;
client)
    app=$work/gui-root/PolymerVCS.app
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/gui-scripts" "$work/cmd-root" "$work/icon"
    cp dist/client/pvcsgui "$app/Contents/MacOS/"
    # Dioxus looks for assets in the bundle's Resources.
    cp -a dist/client/assets "$app/Contents/Resources/"
    # Bundle versions are numbers only, so they leave out any semver pre-release.
    sed -e "s/@SHORT_VERSION@/${version%%[-+]*}/" -e "s/@REVISION@/$revision/" -e "s/@MIN_MACOS@/$min_macos/" \
        packaging/macos/client/Info.plist > "$app/Contents/Info.plist"
    # The app icon takes the sizes in the Windows icon that an .icns file can hold.
    icotool -x -o "$work/icon" gui/assets/favicon.ico
    png2icns "$app/Contents/Resources/polymervcs.icns" \
        "$work"/icon/*_16x16x32.png "$work"/icon/*_32x32x32.png "$work"/icon/*_48x48x32.png \
        "$work"/icon/*_128x128x32.png "$work"/icon/*_256x256x32.png
    cp dist/client/pvcs "$work/cmd-root/"
    cp packaging/macos/client/preinstall "$work/gui-scripts/"
    packaging/macos/sign.sh code "$app"
    packaging/macos/sign.sh code "$work/cmd-root/pvcs" --binary-identifier com.polymervcs.cmd
    component gui com.polymervcs.gui /Applications "$work/gui-root" "$work/gui-scripts"
    component cmd com.polymervcs.cmd /usr/local/bin "$work/cmd-root"
    product client "polymervcs-$version-$revision-universal.pkg" \
        -e "s/@GUI_KBYTES@/$(kbytes "$work/gui-root")/" -e "s/@CMD_KBYTES@/$(kbytes "$work/cmd-root")/"
    ;;
*)
    echo "usage: $0 server|client" >&2
    exit 2
    ;;
esac
