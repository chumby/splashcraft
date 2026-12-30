#!/usr/bin/env python3
"""Makes crates/splashcraft/assets/wordmark.png, the name on the Welcome Screen's bar.

    python3 tools/make_wordmark.py Agenda-Bold.ttf

Dev tool only (needs Pillow and the font); the output is committed, so builds need neither.
The image is the letters' coverage as grey, far larger than it is shown: the program scales it
to the display's own pixels (welcome.rs).
"""

import pathlib
import sys

from PIL import Image, ImageDraw, ImageFont

OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/splashcraft/assets/wordmark.png"

font = ImageFont.truetype(sys.argv[1], 240)
box = font.getbbox("SplashCraft")
img = Image.new("L", (box[2] - box[0], box[3] - box[1]))
ImageDraw.Draw(img).text((-box[0], -box[1]), "SplashCraft", fill=255, font=font)
img.save(OUT, optimize=True)
# Where the letters stand: the middle of the capitals is centred on the bar.
cap = font.getbbox("C")
print(OUT, img.size, "capitals' middle", (cap[1] + cap[3]) / 2 - box[1])
