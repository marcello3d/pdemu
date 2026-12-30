#!/usr/bin/env python3
"""Makes the pictures for the drawing test, and takes fonts from the SDK (they are Panic's, CC BY 4.0)."""
import random, shutil, sys
from pathlib import Path
from PIL import Image
here = Path(__file__).resolve().parent / "Source"; sdk = Path(sys.argv[1]); random.seed(7)
def save(name, w, h, f):
    i = Image.new("RGBA", (w, h)); i.putdata([f(x, y) for y in range(h) for x in range(w)]); i.save(here / "images" / name)
W, B, N = (255, 255, 255, 255), (0, 0, 0, 255), (0, 0, 0, 0)
def face(x, y):  # a disc with a hole, not symmetric, with empty room around it
    d = (x - 18) ** 2 + (y - 15) ** 2
    return N if d > 130 or (x - 14) ** 2 + (y - 12) ** 2 < 9 else B if d > 90 or y > 18 and x < 20 else W
save("face.png", 37, 33, face)
save("solid.png", 43, 21, lambda x, y: B if (x * y // 7 + x) % 5 < 2 else W)
save("wide.png", 64, 16, lambda x, y: W if (x // 4 + y // 4) % 2 else B)
save("tiles-table-16-16.png", 64, 32, lambda x, y: N if (x % 16 - 8) ** 2 + (y % 16 - 8) ** 2 > 20 + 6 * (x // 16 + 4 * (y // 16)) else B if x % 3 else W)
fonts = sdk / "Resources" / "Fonts"
for name in ["Asheville-Sans-14-Bold", "Asheville-Sans-14-Light", "Nontendo-Light", "Newsleak-Serif", "Sasser-Slab"]:
    for f in list(fonts.rglob(name + ".fnt")) + list(fonts.rglob(name + "-table-*.png")): shutil.copy(f, here / "fonts" / f.name)
