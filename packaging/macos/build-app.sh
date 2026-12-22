#!/bin/sh
# Builds target/release/SplashCraft.app on a Mac: release binary, Info.plist (version from
# the workspace Cargo.toml), icon, code signature (ad-hoc without --sign).
#   packaging/macos/build-app.sh                  # host architecture
#   packaging/macos/build-app.sh --universal      # arm64 + x86_64 in one binary (lipo)
#   packaging/macos/build-app.sh --install        # also copy it to ~/Applications
#   packaging/macos/build-app.sh --sign           # with a Developer ID certificate, for others' Macs
#   packaging/macos/build-app.sh --notarize       # --sign, and approved by Apple
#   packaging/macos/build-app.sh --dmg            # also target/packages/splashcraft-<version>-macos.dmg
# Options combine: a release is `--universal --notarize --dmg`. --universal adds the missing
# rustup target itself. From the environment:
#   MACOS_SIGN_IDENTITY   the certificate in the keychain, "Developer ID Application: NAME (TEAM)"
#                         (`-`: ad-hoc, to try out the hardened runtime)
#   MACOS_NOTARY_KEY      the App Store Connect API key's .p8 file, with
#   MACOS_NOTARY_KEY_ID   its ID and
#   MACOS_NOTARY_ISSUER   its issuer (not for an individual's key); or, in place of these three,
#   MACOS_NOTARY_PROFILE  what `xcrun notarytool store-credentials` saved them as
set -eu
cd "$(dirname "$0")/../.."

universal=0 install=0 sign=0 notarize=0 dmg=0
for a in "$@"; do
    case "$a" in
        --universal) universal=1 ;;
        --install) install=1 ;;
        --sign) sign=1 ;;
        --notarize) sign=1 notarize=1 ;;
        --dmg) dmg=1 ;;
        *) echo "usage: $0 [--universal] [--install] [--sign] [--notarize] [--dmg]" >&2; exit 2 ;;
    esac
done
# What is missing is said before the long build.
identity=${MACOS_SIGN_IDENTITY:-}
if [ $sign = 1 ]; then
    if [ -z "$identity" ]; then
        echo "--sign needs MACOS_SIGN_IDENTITY; this keychain has:" >&2
        security find-identity -v -p codesigning >&2
        exit 2
    fi
    if [ "$identity" != - ] && ! security find-identity -v -p codesigning | grep -qF -- "$identity"; then
        echo "no certificate \"$identity\" in the keychain (security find-identity -v -p codesigning)" >&2
        exit 2
    fi
fi
if [ $notarize = 1 ]; then
    if [ "$identity" = - ]; then
        echo "--notarize needs a Developer ID certificate" >&2
        exit 2
    fi
    if [ -z "${MACOS_NOTARY_PROFILE:-}" ] && { [ ! -f "${MACOS_NOTARY_KEY:-}" ] || [ -z "${MACOS_NOTARY_KEY_ID:-}" ]; }; then
        echo "--notarize needs MACOS_NOTARY_KEY (a file) and MACOS_NOTARY_KEY_ID, or MACOS_NOTARY_PROFILE" >&2
        exit 2
    fi
fi

# Signs $1: the certificate, the hardened runtime and a timestamp are what notarization needs.
sign_it() {
    stamp=--timestamp
    [ "$identity" = - ] && stamp=--timestamp=none
    codesign --force --sign "$identity" --options runtime "$stamp" "$1"
}

# Sends $1 (a .zip or .dmg) to Apple and waits; prints Apple's reasons if it's refused.
notarize_it() {
    if [ -n "${MACOS_NOTARY_PROFILE:-}" ]; then
        set -- "$1" --keychain-profile "$MACOS_NOTARY_PROFILE"
    else
        set -- "$1" --key "$MACOS_NOTARY_KEY" --key-id "$MACOS_NOTARY_KEY_ID" ${MACOS_NOTARY_ISSUER:+--issuer "$MACOS_NOTARY_ISSUER"}
    fi
    result=$(xcrun notarytool submit "$@" --wait --output-format plist) || { echo "$result" >&2; return 1; }
    status=$(printf '%s' "$result" | plutil -extract status raw -o - -)
    if [ "$status" != Accepted ]; then
        id=$(printf '%s' "$result" | plutil -extract id raw -o - -)
        shift
        echo "notarization: $status" >&2
        xcrun notarytool log "$id" "$@" >&2
        return 1
    fi
}

if [ $universal = 1 ]; then
    triples="aarch64-apple-darwin x86_64-apple-darwin"
    rustup target add $triples
    bins=""
    for t in $triples; do
        cargo build --release -p splashcraft --target "$t"
        bins="$bins target/$t/release/splashcraft"
    done
    bin=target/release/splashcraft-universal
    mkdir -p target/release
    lipo -create -output "$bin" $bins
else
    cargo build --release -p splashcraft
    bin=target/release/splashcraft
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/release/SplashCraft.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/splashcraft"
cp packaging/macos/Info.plist "$app/Contents/"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$version" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null
cp packaging/macos/SplashCraft.icns "$app/Contents/Resources/"
printf 'APPL????' > "$app/Contents/PkgInfo"

if [ $sign = 1 ]; then
    sign_it "$app"
else
    # Ad-hoc: enough to run on this Mac (and on others after removing the quarantine attribute).
    codesign --force --sign - --timestamp=none "$app"
fi
codesign --verify --strict "$app"
if [ $notarize = 1 ]; then
    zip=target/release/SplashCraft-notarize.zip
    ditto -c -k --keepParent "$app" "$zip"
    notarize_it "$zip"
    rm -f "$zip"
    # Apple's ticket in the app, for a Mac without a connection.
    xcrun stapler staple "$app"
    spctl --assess --type execute --verbose "$app"
fi
echo "built $app ($version, $(lipo -archs "$app/Contents/MacOS/splashcraft"))"

if [ $dmg = 1 ]; then
    # The app beside a link to Applications, to drag it to.
    image=target/packages/splashcraft-$version-macos.dmg
    stage=target/release/dmg
    rm -rf "$stage" "$image"
    mkdir -p "$stage" target/packages
    ditto "$app" "$stage/SplashCraft.app"
    ln -s /Applications "$stage/Applications"
    hdiutil create -quiet -volname SplashCraft -srcfolder "$stage" -fs HFS+ -format UDZO "$image"
    rm -rf "$stage"
    if [ $sign = 1 ]; then
        sign_it "$image"
    fi
    if [ $notarize = 1 ]; then
        notarize_it "$image" || { rm -f "$image"; exit 1; }
        xcrun stapler staple "$image"
    fi
    echo "built $image"
fi

if [ $install = 1 ]; then
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/SplashCraft.app"
    cp -R "$app" "$HOME/Applications/"
    # Make Launch Services pick up the (possibly changed) icon and document types.
    /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
        -f "$HOME/Applications/SplashCraft.app" || true
    echo "installed $HOME/Applications/SplashCraft.app"
fi
