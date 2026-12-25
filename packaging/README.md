# Release packaging

`icons/splashcraft.png` (1024×1024) is the master icon. Everything else is made
from it by `python3 tools/make_icons.py` (needs Pillow), and the results are
committed, so builds don't need Python.

| File | Used for |
|---|---|
| `crates/splashcraft/assets/icon.png` (256 px) | Window and taskbar icon, embedded in the binary (`main.rs` `window_icon`); on macOS it is also the Dock icon when the binary runs outside a bundle. Web build: copy it next to `index.html` as `icon.png` (favicon). |
| `windows/splashcraft.ico` (16–256 px) | The `.exe` icon. `crates/splashcraft/build.rs` turns it into a `.res` file and links it in on `*-windows-msvc` targets (link.exe or lld-link, so it also works with cargo-xwin) and on `windows-gnu` with cargo-zigbuild (`windows/build.sh`). Other `windows-gnu` builds get no file icon. |
| `macos/SplashCraft.icns` + `macos/Info.plist` | The app bundle (artwork inset to Apple's 824/1024 grid). |
| `linux/icons/hicolor/` + `linux/splashcraft.desktop` | freedesktop icon theme and launcher. |
| `linux/splashcraft-mime.xml` | The file types of `.fla` and `.xfl`, so that a double-click opens them (in every Linux package but the snap). |

## macOS bundle

On a Mac (Xcode command line tools and rustup; nothing else):

```sh
packaging/macos/build-app.sh               # target/release/SplashCraft.app
packaging/macos/build-app.sh --install     # and copy it to ~/Applications
packaging/macos/build-app.sh --universal   # arm64 + x86_64 (lipo), ~2x size and build time
```

`--universal` adds the `x86_64-apple-darwin` / `aarch64-apple-darwin` rustup targets if
needed. On Apple Silicon the Intel half can be tried under Rosetta:
`arch -x86_64 SplashCraft.app/Contents/MacOS/splashcraft`.

From the Linux development machine, `tools/mac/macbook-build.sh [--wait]` copies the
working tree to a Mac over ssh and runs `build-app.sh --universal
--install` there; see the script's header for options.

It builds the release binary for the host architecture, assembles the bundle (binary,
`Info.plist` with the workspace version, `SplashCraft.icns`, `PkgInfo`) and signs it ad hoc.
That is enough to run it on the Mac it was built on; other Macs need the quarantine
attribute removed (`xattr -dr com.apple.quarantine SplashCraft.app`).

For others' Macs it needs a Developer ID signature and Apple's notarization, which take an
Apple Developer Program membership, a "Developer ID Application" certificate in the Mac's
keychain, and an App Store Connect API key (its `.p8` file, kept outside this folder):

```sh
export MACOS_SIGN_IDENTITY="Developer ID Application: NAME (TEAMID)"
export MACOS_NOTARY_KEY=~/keys/AuthKey_XXXX.p8 MACOS_NOTARY_KEY_ID=XXXX MACOS_NOTARY_ISSUER=…
packaging/macos/build-app.sh --universal --notarize --dmg   # target/packages/splashcraft-<version>-macos.dmg
```

`--sign` only signs, and `--dmg` works without either. Run it in Terminal on the Mac: over ssh
the keychain is locked (`security unlock-keychain` first). `MACOS_SIGN_IDENTITY=-` with `--sign`
tries out the hardened runtime without a certificate. Signing with a real certificate and
notarization haven't been tried yet.

## Linux

Install to a prefix (`/usr` or `~/.local`):

```sh
install -Dm755 target/release/splashcraft "$PREFIX/bin/splashcraft"
install -Dm644 packaging/linux/splashcraft.desktop "$PREFIX/share/applications/splashcraft.desktop"
install -Dm644 packaging/linux/splashcraft-mime.xml "$PREFIX/share/mime/packages/splashcraft.xml"
cp -r packaging/linux/icons/hicolor "$PREFIX/share/icons/"
update-mime-database "$PREFIX/share/mime"; update-desktop-database "$PREFIX/share/applications"
```

Nothing else is needed: as2c's intrinsic classes are built into the binary (it uses
`compilers/as2c` only when run from the workspace). The app sets its app id to `splashcraft` (`main.rs`), which is how Wayland
compositors and X11 docks (WM_CLASS) match the window to `splashcraft.desktop`.

### Release binaries, x86_64 and arm64

```sh
packaging/linux/build-binaries.sh            # both; or name one: x86_64 / aarch64
```

builds `target/<arch>-unknown-linux-gnu/release/splashcraft` for both architectures on this
machine with [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild), for **glibc
2.31** (Ubuntu 20.04+, Debian 11+, Fedora 32+, RHEL 9+), stripped. Once per machine:

```sh
sudo snap install zig --classic --beta
cargo install --locked cargo-zigbuild cargo-deb cargo-generate-rpm
rustup target add aarch64-unknown-linux-gnu
```

The binary links only libc and libasound (ALSA, for sound); Vulkan/GL and X11/Wayland are
opened at run time. libasound is linked against Ubuntu 20.04's `libasound2` for each
architecture, which the script downloads once into `target/sysroot/` and checks against
pinned hashes (the host's own libasound needs a newer glibc).

### .deb and .rpm

```sh
packaging/linux/build-packages.sh            # target/packages/*.deb, *.rpm, both architectures
```

`cargo-deb` and `cargo-generate-rpm` (pure Rust: no dpkg-dev or rpmbuild) pack the binaries
from `build-binaries.sh`; the contents are in `crates/splashcraft/Cargo.toml`
(`[package.metadata.deb]`, `[package.metadata.generate-rpm]`): the binary, the desktop file,
the file types and the icons, depending on glibc ≥ 2.31 and libasound.

### Flatpak

```sh
sudo apt install flatpak flatpak-builder qemu-user-static   # once; qemu for the other arch
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
packaging/flatpak/build.sh                   # target/packages/splashcraft-<version>-<arch>.flatpak
flatpak install --user target/packages/splashcraft-0.1.0-x86_64.flatpak
```

App id `com.blueocty.SplashCraft`, on the `org.freedesktop.Platform` runtime; the manifest
(`packaging/flatpak/com.blueocty.SplashCraft.yml`) packs the binary from `build-binaries.sh`
plus `packaging/linux/` (desktop file and icons renamed to the app id, AppStream metainfo).
It can read and write the home folder and removable drives (SplashCraft's file dialog is its
own, not the portal's), plays sound through PulseAudio / PipeWire, has the network (what a
tested movie loads; the script server) and finds the host's fonts under `/run/host`. Files open
in the computer's own programs through the portal; a program named in Preferences can't be
started. The settings folder is `~/.var/app/com.blueocty.SplashCraft/config/splashcraft`;
the MCP server is `flatpak run com.blueocty.SplashCraft mcp`.

### AppImage

```sh
sudo apt install squashfs-tools              # once
packaging/appimage/build.sh                  # target/packages/splashcraft-<version>-<arch>.AppImage
chmod +x splashcraft-0.1.0-x86_64.AppImage && ./splashcraft-0.1.0-x86_64.AppImage
```

One file that runs without being installed: the binary from `build-binaries.sh` with its
desktop file, icons, file types and AppStream metainfo in a squashfs, behind the AppImage
project's static runtime (a pinned release, checked against its hash; both architectures are
made on either). It isn't confined: the settings folder, the fonts and the computer's programs
are those of the .deb. As there, libasound is the computer's own, and sound needs
`pipewire-alsa` or `libasound2-plugins`. The runtime mounts the file with FUSE; where there is
none (a container), `--appimage-extract-and-run` as the first argument runs it all the same.
The MCP server is `splashcraft-<version>-<arch>.AppImage mcp`.

### Snap

`packaging/snap/` packs a strict-confinement snap (`core24`, GNOME extension) for amd64 and
arm64:

```sh
sudo snap install snapcraft --classic    # once; it builds in LXD (`sudo snap install lxd && lxd init --auto`)
packaging/snap/build.sh                  # or --destructive-mode: on this host (Ubuntu 24.04), snapcraft under sudo
sudo snap install --dangerous packaging/snap/splashcraft_0.1.0_amd64.snap
```

`build.sh` builds the release binary on the host and assembles `packaging/snap/payload/`
(binary, launcher, desktop file, icons, version), which the snap's `dump` part takes as it
is. For amd64 the host must be Ubuntu 24.04 or older (the binary has to run on
`core24`'s glibc).

snapcraft can't cross-build, so the arm64 snap is packed on an arm64 machine reached over
ssh (any distribution with snapd; snapcraft and LXD installed as above, its user in the
`lxd` group), from the glibc 2.31 binary of `packaging/linux/build-binaries.sh`:

```sh
packaging/snap/build.sh --arch=arm64 --remote=rpi5   # packaging/snap/splashcraft_0.1.0_arm64.snap
```

The snap has two apps:

- `splashcraft`: the editor, with `home`, `removable-media`, `audio-playback`, `network` and
  `network-bind` (what a tested movie loads; the script server). Its
  launcher (`packaging/snap/launcher`) points ALSA at PulseAudio / PipeWire, the snap's way
  to sound.
- `splashcraft.mcp`: the MCP server (`splashcraft mcp`), without the desktop launcher so
  nothing else writes to stdout.

A snap can't add file types, so `.fla` files get no SplashCraft entry from it: choose it once with
the file manager's Open With. Programs named in Preferences can't be started from it either.

In the snap the settings folder is `~/snap/splashcraft/current/.config/splashcraft` (a
snap can't read `~/.config`); the user's fonts are read from the real home
(`SNAP_REAL_HOME`), and as2c's intrinsic classes come from the binary.

## Windows

```sh
rustup target add x86_64-pc-windows-gnu      # once; zig and cargo-zigbuild as for Linux above
sudo apt install wixl                        # once; for the installer
packaging/windows/build.sh                   # target/packages/splashcraft-<version>-windows-x86_64.zip and .msi
```

builds `target/x86_64-pc-windows-gnu/release/splashcraft.exe` on the Linux machine, stripped
and with its icon, and packs it into a zip. zig brings the MinGW-w64 import libraries, so
neither Visual Studio nor Microsoft's SDK (and its licence) is needed. The `.exe` is the whole
program: it uses only DLLs that Windows has (the script checks), and keeps its settings in
`%APPDATA%\SplashCraft`. Rust's Windows targets need Windows 10 or later.

The `.msi` (`windows/splashcraft.wxs`) installs it for all users, so it asks for an
administrator: the program in `Program Files\SplashCraft`, a Start menu shortcut, an entry in
Installed apps, and SplashCraft offered for `.fla` and `.xfl` files without taking them from a
program that has them. It shows Windows' own progress window and no pages. A newer version, or the
same one made again, replaces the one installed; an older one is refused. Windows compares the first
three numbers of the version, so raise one for each release, and never change the file's
`UpgradeCode`. `msiexec /i FILE.msi /qn` installs it without a window, as administrator.

Without `--sign` neither file is signed, and Windows warns about an unknown publisher.
`build.sh --sign` signs the program, then the installer made from it, here on Linux with
[jsign](https://ebourg.github.io/jsign/) (Java). It takes a code-signing certificate, whose key
is in a cloud service or on a USB token. With Azure, for example:

```sh
export JSIGN_STORETYPE=TRUSTEDSIGNING JSIGN_KEYSTORE=REGION.codesigning.azure.net
export JSIGN_ALIAS=ACCOUNT/PROFILE
export JSIGN_STOREPASS=$(az account get-access-token --resource https://codesigning.azure.net \
  --query accessToken -o tsv)
packaging/windows/build.sh --sign
```

The other settings are at the top of the script. Signing with a real certificate hasn't been
tried yet.

On a Windows PC with the Visual Studio Build Tools, `cargo build --release -p splashcraft
--target x86_64-pc-windows-msvc` should do too (not tried).

Release builds open no console window. `splashcraft mcp` is unaffected, as its client gives it
pipes; `run-jsfl` and `--check` show their output only when it is redirected or piped
(`splashcraft run-jsfl x.jsfl > out.txt`).

SmartScreen warns about a downloaded copy that isn't signed ("More info", then "Run anyway"), and
for a while about a signed one that few people have downloaded. Not done: an arm64 build.

## Credits (Help ▸ About SplashCraft)

The About box lists every third-party crate SplashCraft ships, from
`crates/splashcraft/src/credits.tsv`. After changing dependencies, regenerate it with
`cargo run -p ide-cli -- credits` (a test fails while it is out of date). The licence notes
above the list are in `crates/splashcraft/src/about.rs` (`NOTES`).
