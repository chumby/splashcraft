#!/bin/sh
# AppImages of SplashCraft for x86_64 and arm64 (aarch64), into target/packages/:
#
#   packaging/appimage/build.sh [x86_64] [aarch64]     (both when none is given)
#
# Builds the binaries (packaging/linux/build-binaries.sh: glibc 2.31), then puts each in a
# squashfs behind the AppImage project's runtime, which is all an AppImage is: neither
# appimagetool nor a machine of the other architecture is needed. Once per machine:
#
#   sudo apt install squashfs-tools
#
# The runtime is a static program (it needs no libfuse on the user's computer); it is fetched
# once into target/appimage/ and checked against the hashes below. libasound is not packed:
# its plugins for PulseAudio / PipeWire are the computer's own, and have to match it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cd "$root"
runtime_tag=20251108
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/$runtime_tag

runtime_sum() {
  case "$1" in
  x86_64) echo 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64) echo 00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  *) echo "unknown architecture: $1 (x86_64 or aarch64)" >&2; exit 2 ;;
  esac
}

[ $# -eq 0 ] && set -- x86_64 aarch64
"$root/packaging/linux/build-binaries.sh" "$@"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
linux="$root/packaging/linux"
work="$root/target/appimage"
out="$root/target/packages"
mkdir -p "$work" "$out"
for arch in "$@"; do
  echo "== AppImage for $arch"
  sum=$(runtime_sum "$arch")
  runtime="$work/runtime-$runtime_tag-$arch"
  if [ ! -f "$runtime" ]; then
    curl -sSfL -o "$runtime.part" "$runtime_url/runtime-$arch"
    mv "$runtime.part" "$runtime"
  fi
  echo "$sum  $runtime" | sha256sum -c --quiet -

  dir="$work/SplashCraft-$arch.AppDir"
  rm -rf "$dir"
  install -Dm755 "target/$arch-unknown-linux-gnu/release/splashcraft" "$dir/usr/bin/splashcraft"
  install -Dm644 "$linux/splashcraft.desktop" "$dir/usr/share/applications/splashcraft.desktop"
  echo "X-AppImage-Version=$version" >> "$dir/usr/share/applications/splashcraft.desktop"
  install -Dm644 "$linux/splashcraft-mime.xml" "$dir/usr/share/mime/packages/splashcraft.xml"
  mkdir -p "$dir/usr/share/icons" "$dir/usr/share/metainfo"
  cp -r "$linux/icons/hicolor" "$dir/usr/share/icons/"
  # The desktop file has its plain name here, not the app id's as in the Flatpak.
  sed 's|com\.blueocty\.SplashCraft\.desktop|splashcraft.desktop|' \
    "$linux/com.blueocty.SplashCraft.metainfo.xml" \
    > "$dir/usr/share/metainfo/com.blueocty.SplashCraft.metainfo.xml"
  # What the runtime starts, and what file managers and AppImage launchers look for.
  ln -s usr/bin/splashcraft "$dir/AppRun"
  ln -s usr/share/applications/splashcraft.desktop "$dir/splashcraft.desktop"
  cp "$linux/icons/hicolor/256x256/apps/splashcraft.png" "$dir/splashcraft.png"
  ln -s splashcraft.png "$dir/.DirIcon"
  chmod -R u=rwX,go=rX "$dir"

  squashfs="$work/$arch.squashfs"
  rm -f "$squashfs"
  # The runtime reads gzip and zstd.
  mksquashfs "$dir" "$squashfs" -root-owned -noappend -no-xattrs -no-progress -quiet \
    -comp zstd -Xcompression-level 22 -b 1M
  image="$out/splashcraft-$version-$arch.AppImage"
  cat "$runtime" "$squashfs" > "$image.part"
  chmod 755 "$image.part"
  mv "$image.part" "$image"
done
ls -l "$out"/*.AppImage
