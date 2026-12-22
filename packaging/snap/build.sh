#!/bin/sh
# Builds splashcraft_<version>_<arch>.snap here from a release binary built on this machine,
# the launcher, the desktop file and icons (assembled in payload/), packed by snapcraft
# (`sudo snap install snapcraft --classic`):
#
#   packaging/snap/build.sh [--arch=amd64|arm64] [--remote=SSH_HOST] [snapcraft options]
#
# amd64 (the default), and arm64 on an arm64 machine, use `cargo build --release`, so this host
# must be Ubuntu 24.04 or older (the binary runs on core24's glibc). arm64 on another machine
# uses packaging/linux/build-binaries.sh
# (glibc 2.31), and snapcraft can't cross-build, so it is packed on an arm64 machine:
# --remote=HOST copies snapcraft.yaml and payload/ to ~/splashcraft-snap on HOST over ssh,
# runs `snapcraft pack` there (in LXD; HOST's user in the lxd group) and copies the snap
# back here.
#
# snapcraft builds in an LXD container; with --destructive-mode it builds on this host
# instead (it must be Ubuntu 24.04), which needs root (the GNOME extension installs into
# /snap): only that step runs under sudo, and the snap is handed back to you.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
arch=amd64 remote=
for a in "$@"; do
  case "$a" in
  --arch=*) arch=${a#--arch=} ;;
  --remote=*) remote=${a#--remote=} ;;
  *) set -- "$@" "$a" ;;
  esac
  shift
done
cd "$root"
host=$(dpkg --print-architecture 2>/dev/null || uname -m)
case "$arch" in
# On a machine of the snap's own architecture (an arm64 CI runner too): a native build.
amd64 | "$host")
  cargo build --release -p splashcraft
  binary=target/release/splashcraft
  ;;
arm64)
  packaging/linux/build-binaries.sh aarch64
  binary=target/aarch64-unknown-linux-gnu/release/splashcraft
  ;;
*) echo "unknown architecture: $arch (amd64 or arm64)" >&2; exit 2 ;;
esac
payload="$here/payload"
rm -rf "$payload"
install -Dm755 "$binary" "$payload/bin/splashcraft"
install -Dm755 "$here/launcher" "$payload/bin/launcher"
mkdir -p "$payload/usr/share"
cp -r packaging/linux/icons "$payload/usr/share/"
# The launcher's icon by path inside the snap.
mkdir -p "$payload/usr/share/applications"
sed 's|^Icon=.*|Icon=${SNAP}/usr/share/icons/hicolor/256x256/apps/splashcraft.png|' \
  packaging/linux/splashcraft.desktop > "$payload/usr/share/applications/splashcraft.desktop"
sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1 > "$payload/VERSION"
cd "$here"
if [ -n "$remote" ]; then
  # Emptied first, so nothing from an older payload is left behind.
  ssh "$remote" 'rm -rf ~/splashcraft-snap && mkdir -p ~/splashcraft-snap'
  tar -cf - snapcraft.yaml payload | ssh "$remote" 'tar -xf - -C ~/splashcraft-snap'
  # A login shell for /snap/bin; sg for a lxd group membership newer than the login.
  ssh "$remote" "bash -lc 'cd ~/splashcraft-snap && sg lxd -c \"snapcraft pack $*\"'"
  snap=splashcraft_$(cat payload/VERSION)_$arch.snap
  scp "$remote:splashcraft-snap/$snap" .
  echo "$here/$snap"
  exit 0
fi
case " $* " in
*" --destructive-mode "*)
  sudo snapcraft pack "$@"
  sudo chown "$(id -u):$(id -g)" ./*.snap
  ;;
*)
  snapcraft pack "$@"
  ;;
esac
