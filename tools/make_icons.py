#!/usr/bin/env python3
"""Regenerate SplashCraft's icons from packaging/icons/splashcraft.png (1024x1024).

Dev tool only (needs Pillow); the outputs are committed, so builds don't run it.

Writes:
  crates/splashcraft/assets/icon.png     256 px window icon embedded in the binary
  packaging/linux/icons/hicolor/NxN/apps/splashcraft.png
  packaging/windows/splashcraft.ico      16..256 px
  packaging/macos/SplashCraft.icns       artwork on Apple's 824/1024 grid
"""

import pathlib
import sys

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "packaging/icons/splashcraft.png"


def resized(img, size):
    return img.resize((size, size), Image.LANCZOS)


def main():
    img = Image.open(SRC).convert("RGBA")
    if img.size != (1024, 1024):
        sys.exit(f"{SRC}: expected 1024x1024, got {img.size}")

    window = ROOT / "crates/splashcraft/assets/icon.png"
    window.parent.mkdir(parents=True, exist_ok=True)
    resized(img, 256).save(window, optimize=True)

    for size in (16, 24, 32, 48, 64, 128, 256, 512):
        out = ROOT / f"packaging/linux/icons/hicolor/{size}x{size}/apps/splashcraft.png"
        out.parent.mkdir(parents=True, exist_ok=True)
        resized(img, size).save(out, optimize=True)

    ico = ROOT / "packaging/windows/splashcraft.ico"
    ico.parent.mkdir(parents=True, exist_ok=True)
    img.save(ico, sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])

    # macOS icons leave a transparent margin: the artwork is 824 px of 1024.
    mac = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    mac.paste(resized(img, 824), (100, 100))
    icns = ROOT / "packaging/macos/SplashCraft.icns"
    icns.parent.mkdir(parents=True, exist_ok=True)
    mac.save(icns)


if __name__ == "__main__":
    main()
