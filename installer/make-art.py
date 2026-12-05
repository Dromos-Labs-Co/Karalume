"""Renders the installer's wizard images from the Karalume logo (run once; output is committed)."""
import sys
from PIL import Image, ImageDraw, ImageFilter

ROOT = sys.argv[1]
ICON = Image.open(ROOT + "/assets/icon-512.png").convert("RGBA")
TOP, BOT = (0x2E, 0x1D, 0x15), (0x14, 0x0D, 0x0B)
GLOW = (0xE0, 0x48, 0x3B)


def panel(w, h):
    im = Image.new("RGB", (w, h), TOP)
    d = ImageDraw.Draw(im)
    for y in range(h):
        t = y / (h - 1)
        d.line([(0, y), (w, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(TOP, BOT)))
    glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    r = w * 0.55
    ImageDraw.Draw(glow).ellipse([w / 2 - r, h * 0.34 - r, w / 2 + r, h * 0.34 + r], fill=GLOW + (40,))
    im = im.convert("RGBA")
    im.alpha_composite(glow.filter(ImageFilter.GaussianBlur(r * 0.5)))
    s = int(w * 0.62)
    im.alpha_composite(ICON.resize((s, s), Image.LANCZOS), ((w - s) // 2, int(h * 0.34 - s / 2)))
    return im.convert("RGB")


def small(n):
    im = Image.new("RGB", (n, n), (255, 255, 255))
    im.paste(ICON.resize((n, n), Image.LANCZOS), (0, 0), ICON.resize((n, n), Image.LANCZOS))
    return im


for k in (1, 2):
    panel(164 * k, 314 * k).save(f"{ROOT}/installer/wizard-{k}x.bmp")
    small(55 * k).save(f"{ROOT}/installer/wizard-small-{k}x.bmp")
print("ok")
