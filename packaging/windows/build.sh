#!/bin/sh
# SplashCraft for Windows x86_64 (Windows 10+), built on the Linux machine with cargo-zigbuild:
#
#   packaging/windows/build.sh
#   packaging/windows/build.sh --sign      # signed with jsign, see below
#
# Output: target/x86_64-pc-windows-gnu/release/splashcraft.exe, and
# target/packages/splashcraft-<version>-windows-x86_64.zip with it inside, and .msi, its installer
# (splashcraft.wxs; needs wixl: `sudo apt install wixl`, left out without it). Needs zig (`sudo
# snap install zig --classic --beta`), `cargo install --locked cargo-zigbuild`, `rustup target
# add x86_64-pc-windows-gnu`, zip and python3. zig has MinGW-w64's import libraries, so
# Microsoft's SDK isn't needed.
#
# --sign signs the program and then the installer with jsign (needs Java). From the environment:
#   JSIGN_STORETYPE   where the key is: TRUSTEDSIGNING (Azure), ESIGNER, DIGICERTONE, YUBIKEY,
#                     PKCS11, PKCS12…
#   JSIGN_KEYSTORE    the service's address, or the keystore file
#   JSIGN_STOREPASS   its password or access token (handed on by the variable's name, so that it
#                     isn't in the list of running programs)
#   JSIGN_ALIAS       the certificate's name there (Azure: ACCOUNT/PROFILE)
#   JSIGN_CERTFILE    the certificate chain, for services that don't give it (optional)
#   JSIGN_TSAURL      the timestamp server (optional)
#   JSIGN             the jsign command, or its .jar (default: jsign)
set -eu
sign=0
for a in "$@"; do
  case "$a" in
    --sign) sign=1 ;;
    *) echo "usage: $0 [--sign]" >&2; exit 2 ;;
  esac
done
JSIGN=${JSIGN:-jsign}
if [ $sign = 1 ]; then
  for v in JSIGN_STORETYPE JSIGN_KEYSTORE JSIGN_STOREPASS; do
    eval "[ -n \"\${$v:-}\" ]" || { echo "--sign needs $v (see the top of $0)" >&2; exit 2; }
  done
  export JSIGN_STOREPASS
  case "$JSIGN" in
    *.jar) [ -f "$JSIGN" ] && command -v java >/dev/null || { echo "--sign needs java and $JSIGN" >&2; exit 2; } ;;
    *) command -v "$JSIGN" >/dev/null || { echo "--sign needs jsign (https://ebourg.github.io/jsign/; JSIGN can name its .jar)" >&2; exit 2; } ;;
  esac
  case "$JSIGN_STORETYPE" in
    TRUSTEDSIGNING) tsa=http://timestamp.acs.microsoft.com ;;
    *) tsa=http://timestamp.digicert.com ;;
  esac
  tsa=${JSIGN_TSAURL:-$tsa}
fi

# Signs a file in place, and checks that it has a signature then.
sign_file() {
  set -- --storetype "$JSIGN_STORETYPE" --keystore "$JSIGN_KEYSTORE" --storepass env:JSIGN_STOREPASS \
    --tsaurl "$tsa" --tsmode RFC3161 --alg SHA-256 --name SplashCraft --replace \
    ${JSIGN_ALIAS:+--alias "$JSIGN_ALIAS"} ${JSIGN_CERTFILE:+--certfile "$JSIGN_CERTFILE"} "$1"
  case "$JSIGN" in
    *.jar) java -jar "$JSIGN" "$@" ;;
    *) "$JSIGN" "$@" ;;
  esac
  for f in "$@"; do :; done
  python3 -I - "$f" <<'PY'
import struct, sys

b = open(sys.argv[1], "rb").read()
if b[:2] == b"MZ":
    pe = struct.unpack_from("<I", b, 60)[0]
    signed = struct.unpack_from("<I", b, pe + 24 + 112 + 32)[0] != 0
else:
    signed = "\x05DigitalSignature".encode("utf-16-le") in b
if not signed:
    sys.exit(sys.argv[1] + " isn't signed")
PY
}

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
target=x86_64-pc-windows-gnu
CARGO_PROFILE_RELEASE_STRIP=symbols cargo zigbuild --release -p splashcraft --target "$target"
exe="$root/target/$target/release/splashcraft.exe"

# A GUI program with an icon that needs no DLL we'd have to ship.
python3 -I - "$exe" <<'PY'
import struct, sys

b = open(sys.argv[1], "rb").read()
u16 = lambda at: struct.unpack_from("<H", b, at)[0]
u32 = lambda at: struct.unpack_from("<I", b, at)[0]
pe = u32(60)
opt = pe + 24
sections = opt + u16(pe + 20)

def offset(rva):
    for i in range(u16(pe + 6)):
        s = sections + 40 * i
        if u32(s + 12) <= rva < u32(s + 12) + u32(s + 16):
            return rva - u32(s + 12) + u32(s + 20)
    sys.exit(f"bad address {rva:#x}")

if u16(opt + 68) != 2:
    sys.exit("splashcraft.exe would open a console window")
if not u32(opt + 112 + 16):
    sys.exit("splashcraft.exe has no icon")
at, dlls = offset(u32(opt + 112 + 8)), set()
while u32(at + 12):
    n = offset(u32(at + 12))
    dlls.add(b[n : b.index(b"\0", n)].decode().lower())
    at += 20
# In every Windows 10 and later.
system = set(
    """advapi32 bcryptprimitives combase dwmapi dxgi gdi32 imm32 kernel32 ntdll ole32 oleaut32
    opengl32 propsys rpcrt4 setupapi shell32 shlwapi uiautomationcore user32 userenv uxtheme ws2_32""".split()
)
other = [d for d in sorted(dlls) if d.removesuffix(".dll") not in system and not d.startswith("api-ms-win-")]
if other:
    sys.exit("splashcraft.exe needs DLLs not known to be part of Windows: " + ", ".join(other))
PY

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
out="$root/target/packages"
mkdir -p "$out"
zip="$out/splashcraft-$version-windows-x86_64.zip"
rm -f "$zip"
if [ $sign = 1 ]; then
  # A copy, so that cargo's own file stays as it was built.
  mkdir -p "$out/windows-signed"
  cp "$exe" "$out/windows-signed/splashcraft.exe"
  exe="$out/windows-signed/splashcraft.exe"
  sign_file "$exe"
fi
zip -j -q "$zip" "$exe"
msi="$out/splashcraft-$version-windows-x86_64.msi"
rm -f "$msi"
if command -v wixl >/dev/null; then
  wixl -a x64 -D "Version=$version" -D "Exe=$exe" \
    -D "Icon=$root/packaging/windows/splashcraft.ico" \
    -o "$msi" "$root/packaging/windows/splashcraft.wxs"
  if [ $sign = 1 ]; then
    # A failed signing mustn't leave an installer that looks finished.
    sign_file "$msi" || { rm -f "$msi"; exit 1; }
  fi
else
  echo "No installer: wixl is missing (sudo apt install wixl)" >&2
fi
ls -l "$exe" "$out"/splashcraft-"$version"-windows-x86_64.*
