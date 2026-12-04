#!/usr/bin/env python3
"""Draw the tray icons of Lumina.

The tray icon has to say at a glance whether the tunnel is up, so there are
two of them: the mark of the app in full colour while something is running,
and the same mark turned grey while nothing is.

The mark is the ring of the app icon, without the dark plate behind it, so
the tray shows it on whatever the panel looks like.

Usage: python3 scripts/make-tray-icons.py
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw

REPO = Path(__file__).resolve().parent.parent
OUT_DIR = REPO / "src-tauri" / "icons"

# The mark, drawn on a 512 canvas like the app icon.
CANVAS = 512
SCALE = 4  # drawn big, then shrunk, so the edges stay smooth

RING_CENTER = (256, 256)
RING_RADIUS = 135.5
RING_WIDTH = 33

# The cut in the ring, the same one the app icon has.
CUT_CENTER = (288, 231)
CUT_RADIUS = 93.4

# The bead that rides on the ring.
DOT_CENTER = (352, 160)
DOT_RADIUS = 17

# The ring runs from blue at the top left to cyan at the bottom right.
GRADIENT_START = (95, 165, 244)
GRADIENT_END = (68, 185, 242)
DOT_COLOR = (34, 211, 238)

# The grey of the idle icon: the mark, but without the light in it.
IDLE_COLOR = (124, 133, 152)

SIZES = (32, 64)


def gradient(size: int) -> Image.Image:
    """A diagonal wash from the start colour to the end colour."""
    img = Image.new("RGBA", (size, size))
    px = img.load()
    span = max(1, 2 * (size - 1))
    for y in range(size):
        for x in range(size):
            t = (x + y) / span
            px[x, y] = (
                round(GRADIENT_START[0] + (GRADIENT_END[0] - GRADIENT_START[0]) * t),
                round(GRADIENT_START[1] + (GRADIENT_END[1] - GRADIENT_START[1]) * t),
                round(GRADIENT_START[2] + (GRADIENT_END[2] - GRADIENT_START[2]) * t),
                255,
            )
    return img


def mark() -> Image.Image:
    """The mark on its own: a ring with a cut, and a bead on the ring."""
    big = CANVAS * SCALE
    ring = Image.new("L", (big, big), 0)
    draw = ImageDraw.Draw(ring)
    draw.ellipse(
        [
            (RING_CENTER[0] * SCALE - RING_RADIUS * SCALE, RING_CENTER[1] * SCALE - RING_RADIUS * SCALE),
            (RING_CENTER[0] * SCALE + RING_RADIUS * SCALE, RING_CENTER[1] * SCALE + RING_RADIUS * SCALE),
        ],
        outline=255,
        width=int(RING_WIDTH * SCALE),
    )
    # The cut: the ring does not close there.
    draw.ellipse(
        [
            (CUT_CENTER[0] * SCALE - CUT_RADIUS * SCALE, CUT_CENTER[1] * SCALE - CUT_RADIUS * SCALE),
            (CUT_CENTER[0] * SCALE + CUT_RADIUS * SCALE, CUT_CENTER[1] * SCALE + CUT_RADIUS * SCALE),
        ],
        fill=0,
    )
    # The bead rides on the ring and covers it there.
    draw.ellipse(
        [
            (DOT_CENTER[0] * SCALE - DOT_RADIUS * SCALE, DOT_CENTER[1] * SCALE - DOT_RADIUS * SCALE),
            (DOT_CENTER[0] * SCALE + DOT_RADIUS * SCALE, DOT_CENTER[1] * SCALE + DOT_RADIUS * SCALE),
        ],
        fill=255,
    )

    color = gradient(big)
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    img.paste(color, (0, 0), ring)
    # The bead keeps its own colour, so it is pasted over the ring.
    bead = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    bead_draw = ImageDraw.Draw(bead)
    bead_draw.ellipse(
        [
            (DOT_CENTER[0] * SCALE - DOT_RADIUS * SCALE, DOT_CENTER[1] * SCALE - DOT_RADIUS * SCALE),
            (DOT_CENTER[0] * SCALE + DOT_RADIUS * SCALE, DOT_CENTER[1] * SCALE + DOT_RADIUS * SCALE),
        ],
        fill=DOT_COLOR + (255,),
    )
    img.alpha_composite(bead)
    return img


def idle(mark_img: Image.Image) -> Image.Image:
    """The same mark, without the colour."""
    alpha = mark_img.getchannel("A")
    grey = Image.new("RGBA", mark_img.size, IDLE_COLOR + (0,))
    grey.putalpha(alpha)
    return grey


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    full = mark()
    for size in SIZES:
        active = full.resize((size, size), Image.LANCZOS)
        active.save(OUT_DIR / f"tray-active-{size}.png")
        idle(active).save(OUT_DIR / f"tray-inactive-{size}.png")
        print(f"wrote tray-active-{size}.png and tray-inactive-{size}.png")


if __name__ == "__main__":
    main()
