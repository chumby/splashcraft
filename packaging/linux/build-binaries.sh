#!/bin/sh
# Release binaries of splashcraft for Linux x86_64 and arm64 (aarch64), built on this machine
# with cargo-zigbuild for glibc 2.31 (Ubuntu 20.04+, Debian 11+, Fedora 32+, RHEL 9+):
#
#   packaging/linux/build-binaries.sh [x86_64] [aarch64]     (both when none is given)
#
# Output: target/<arch>-unknown-linux-gnu/release/splashcraft. Needs zig (`sudo snap install
# zig --classic --beta`), `cargo install --locked cargo-zigbuild` and `rustup target add
# aarch64-unknown-linux-gnu`.
#
# The only C library the binary links is libasound (ALSA, for sound through cpal). It is
# linked against Ubuntu 20.04's libasound2 1.2.2 for each architecture, fetched once into
# target/sysroot/ and checked against the hashes below (taken from Ubuntu's signed package
# index): this machine's own libasound needs a newer glibc than the one we target.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
glibc=2.31
alsa=1.2.2-2.1ubuntu2.5

# deb arch, Debian multiarch triple, Ubuntu mirror, sha256 of libasound2, of libasound2-dev.
arch_info() {
  case "$1" in
  x86_64) echo "amd64 x86_64-linux-gnu http://archive.ubuntu.com/ubuntu \
5ea02b4590b210bb2d4a180007184c10e8941d0ee1f025361950b0d0084578a6 \
f10cbb3ccdab80e162e64255e3dfe1e04b02fe1d59d082a7a3d760f0623da9dc" ;;
  aarch64) echo "arm64 aarch64-linux-gnu http://ports.ubuntu.com/ubuntu-ports \
3cf3900c1b9e5aa90c340099b15f04d8f93c078cd69acf1856ea65fea42b003e \
df662c7a6f0d7f3fbaafa6ed629ebc35f5eef6c56af577589b2a53292cd80b43" ;;
  *) echo "unknown architecture: $1 (x86_64 or aarch64)" >&2; exit 2 ;;
  esac
}

# Downloads and unpacks libasound2 + libasound2-dev for one architecture into $sysroot.
fetch_sysroot() {
  arch=$1 sysroot=$2
  set -- $(arch_info "$arch")
  debarch=$1 mirror=$3 sum_lib=$4 sum_dev=$5
  [ -f "$sysroot/.done-$alsa" ] && return 0
  rm -rf "$sysroot"
  mkdir -p "$sysroot/debs"
  for pkg in libasound2:$sum_lib libasound2-dev:$sum_dev; do
    name=${pkg%%:*} sum=${pkg#*:}
    deb="$sysroot/debs/${name}_${alsa}_${debarch}.deb"
    curl -sSfL -o "$deb" "$mirror/pool/main/a/alsa-lib/${name}_${alsa}_${debarch}.deb"
    echo "$sum  $deb" | sha256sum -c --quiet -
    dpkg-deb -x "$deb" "$sysroot"
  done
  touch "$sysroot/.done-$alsa"
}

[ $# -eq 0 ] && set -- x86_64 aarch64
for arch in "$@"; do
  set -- $(arch_info "$arch")
  triple=$2
  sysroot="$root/target/sysroot/$arch"
  fetch_sysroot "$arch" "$sysroot"
  echo "== splashcraft for $arch (glibc $glibc)"
  # Stripped here, so packaging needs no strip for the other architecture.
  CARGO_PROFILE_RELEASE_STRIP=symbols \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_SYSROOT_DIR="$sysroot" \
    PKG_CONFIG_LIBDIR="$sysroot/usr/lib/$triple/pkgconfig" \
    cargo zigbuild --release -p splashcraft --target "$arch-unknown-linux-gnu.$glibc"
  ls -l "target/$arch-unknown-linux-gnu/release/splashcraft"
done
