#!/bin/sh
# Signs a macOS app that build.sh put in dist/, then builds its .pkg installer into dist/installer, and signs and
# notarizes that. Run it from the workspace root on a Mac with Xcode.
# Usage: package.sh server|client
set -eu
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml)
revision=${REVISION:-1}
min_macos=${MACOSX_DEPLOYMENT_TARGET:?}
work=$PWD/dist/pkg
components=$work/components
rm -rf "$work"
mkdir -p "$components"

kbytes() {
    du -sk "$1" | cut -f1
}

# Usage: component <name> <identifier> <install location> <root> [<scripts folder>]
# Builds a component package for the installer.
component() {
    name=$1
    root=$4
    scripts=${5:-}
    plist=$work/$name-component.plist
    expanded=$work/$name-expanded
    chmod -R u=rwX,go=rX "$root"
    if [ -n "$scripts" ]; then
        chmod 755 "$scripts"/*
    fi
    # Installer would otherwise look for a copy of an app that's been moved, and update that instead.
    pkgbuild --analyze --root "$root" "$plist"
    i=0
    while plutil -extract "$i" xml1 -o /dev/null "$plist" 2> /dev/null; do
        plutil -replace "$i.BundleIsRelocatable" -bool NO "$plist"
        i=$((i + 1))
    done
    set -- --root "$root" --component-plist "$plist" --identifier "$2" --version "$version" --install-location "$3" \
        --ownership recommended ${scripts:+--scripts} ${scripts:+"$scripts"}
    pkgbuild "$@" "$work/$name.pkg"
    # Installer keeps the permissions of folders that already exist, such as /usr/local, only when the package says
    # so, and pkgbuild has no option for it.
    pkgutil --expand "$work/$name.pkg" "$expanded"
    sed -E -i '' -e 's/ overwrite-permissions="[^"]*"//' -e 's/<pkg-info /<pkg-info overwrite-permissions="false" /' \
        "$expanded/PackageInfo"
    pkgutil --flatten "$expanded" "$components/$name.pkg"
}

# Usage: product <server|client> <file name> [<sed expression>...]
# Joins the component packages into the installer with that folder's Distribution and conclusion, then signs and
# notarizes it.
product() {
    pkg=$PWD/dist/installer/$2
    mkdir -p "$work/resources/en.lproj" dist/installer
    cp "packaging/macos/$1/conclusion.html" "$work/resources/en.lproj/"
    dist=packaging/macos/$1/Distribution
    shift 2
    sed -e "s/@VERSION@/$version/" -e "s/@MIN_MACOS@/$min_macos/" "$@" "$dist" > "$work/Distribution"
    rm -f "$pkg"
    productbuild --distribution "$work/Distribution" --resources "$work/resources" --package-path "$components" "$pkg"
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
    packaging/macos/sign.sh code "$lib/pvcsserver" --identifier com.polymervcs.server
    component server com.polymervcs.server / "$root" "$work/server-scripts"
    product server "polymervcs-server-$version-$revision-universal.pkg" -e "s/@SERVER_KBYTES@/$(kbytes "$root")/"
    ;;
client)
    app=$work/gui-root/PolymerVCS.app
    iconset=$work/polymervcs.iconset
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/gui-scripts" "$work/cmd-root" "$iconset"
    cp dist/client/pvcsgui "$app/Contents/MacOS/"
    # Dioxus looks for assets in the bundle's Resources.
    cp -a dist/client/assets "$app/Contents/Resources/"
    # Bundle versions are numbers only, so they leave out any semver pre-release.
    sed -e "s/@SHORT_VERSION@/${version%%[-+]*}/" -e "s/@REVISION@/$revision/" -e "s/@MIN_MACOS@/$min_macos/" \
        packaging/macos/client/Info.plist > "$app/Contents/Info.plist"
    # The app icon is scaled down from the 256x256 image that comes first in the Windows icon.
    for size in 16 32 128 256; do
        sips -s format png -z "$size" "$size" gui/assets/favicon.ico --out "$iconset/icon_${size}x${size}.png" > /dev/null
    done
    for size in 16 128; do
        cp "$iconset/icon_$((size * 2))x$((size * 2)).png" "$iconset/icon_${size}x${size}@2x.png"
    done
    sips -s format png -z 64 64 gui/assets/favicon.ico --out "$iconset/icon_32x32@2x.png" > /dev/null
    iconutil -c icns -o "$app/Contents/Resources/polymervcs.icns" "$iconset"
    cp dist/client/pvcs "$work/cmd-root/"
    cp packaging/macos/client/preinstall "$work/gui-scripts/"
    packaging/macos/sign.sh code "$app"
    packaging/macos/sign.sh code "$work/cmd-root/pvcs" --identifier com.polymervcs.cmd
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
