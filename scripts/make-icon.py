# Draws PixelPier's icon: a sea-blue glass tile with the dock's three pieces
# along its bottom, a short one, a long one and a short one. Writes
# res/pixelperch.ico (every size Windows asks for, each drawn on its own so
# small ones stay crisp) and the Store package's logos. The logos in
# package/content are left alone: that package is signed, and its key is gone.
#
#   python scripts/make-icon.py
import os

from PIL import Image, ImageChops, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
SS = 8  # supersampling

TOP = (34, 211, 238)     # cyan, the app's own accent
BOTTOM = (30, 58, 138)   # deep sea blue
WHITE = (255, 255, 255)


def gradient(n):
    """From the top left corner to the bottom right one."""
    ramp = Image.linear_gradient("L").resize((n, n))
    # Down plus rightwards: dark in the top left corner, light in the other.
    diagonal = ImageChops.add(ramp, ramp.rotate(90), scale=2)
    top = Image.new("RGBA", (n, n), TOP + (255,))
    bottom = Image.new("RGBA", (n, n), BOTTOM + (255,))
    return Image.composite(bottom, top, diagonal)


def draw(size):
    n = size * SS
    u = n / 64  # the drawing is made on a grid of 64
    pad = 3 * u if size >= 24 else 1 * u
    tile = (pad, pad, n - pad, n - pad)
    w = tile[2] - tile[0]
    radius = w * 0.24

    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle(tile, radius, fill=255)
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    img.paste(gradient(n), (0, 0), mask)

    # Glass: a light over the top, fading out by the middle.
    sheen = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    y0, y1 = int(tile[1]), int(tile[1] + w * 0.4)
    for y in range(y0, y1):
        a = round(40 * (1 - (y - y0) / (y1 - y0)))
        sd.line([(tile[0], y), (tile[2], y)], fill=WHITE + (a,))
    clipped = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    clipped.paste(sheen, (0, 0), mask)
    img = Image.alpha_composite(img, clipped)

    # The three pieces, on the tile's own grid of 58. Small icons get
    # thicker pieces, or they vanish.
    s = w / 58
    thick = 9 if size >= 32 else 12
    top = 38 - (thick - 9)
    d = ImageDraw.Draw(img)
    for x0, x1, alpha in [(6, 15, 215), (18, 40, 255), (43, 52, 215)]:
        box = (tile[0] + x0 * s, tile[1] + top * s, tile[0] + x1 * s, tile[1] + (top + thick) * s)
        d.rounded_rectangle(box, thick * s / 2, fill=WHITE + (alpha,))
    return img.resize((size, size), Image.LANCZOS)


def main():
    frames = [draw(s) for s in ICO_SIZES]
    big = frames[-1]
    big.save(os.path.join(ROOT, "res", "pixelperch.ico"), sizes=[(s, s) for s in ICO_SIZES], append_images=frames[:-1])
    store()
    print("icon written:", ICO_SIZES)


def store():
    """The Microsoft Store package's logos, each at the sizes Windows asks for."""
    to = os.path.join(ROOT, "package", "store", "Assets")
    os.makedirs(to, exist_ok=True)
    for name, size in [("StoreLogo", 50), ("Square44x44Logo", 44), ("Square150x150Logo", 150)]:
        for scale in (100, 200):
            draw(size * scale // 100).save(os.path.join(to, f"{name}.scale-{scale}.png"))
    for size in (16, 20, 24, 32, 40, 48, 64, 256):
        for kind in ("", "_altform-unplated", "_altform-lightunplated"):
            draw(size).save(os.path.join(to, f"Square44x44Logo.targetsize-{size}{kind}.png"))


if __name__ == "__main__":
    main()
