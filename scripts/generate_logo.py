#!/usr/bin/env python3
"""Generate the MITAOE Mate logo: docs/logo-preview.{png,svg} + Android vectors.

One geometry drives both outputs so the README preview and the launcher
icon are the same mark:

  * 9-lobe scalloped "cookie" badge, r = R(1 + 0.04*cos(9(t+pi/2)))/1.04
    (the design language's cookie badge, see docs/BRANDING.md). The pi/2
    phase centres a lobe at the top, so the badge is mirror-symmetric
    about the vertical axis (the unshifted cos(9t) put a lobe due east
    and a valley due west, so left and right lobes never matched).
  * geometric M: twin pillars + deep vertex (open book / campus gate),
    indigo diamond set into the vertex, its edges parallel to the M's
    diagonals and its tips flush with the two vertices (no sliver)
  * thin inner scallop ring echoing the badge edge, unbroken
  * ringed accent chip on the north-east diagonal, clear of the inner
    ring (the splash pulse target)
  * whole mark upright (no tilt): cookie and M are left/right symmetric

Palette (design/src/.../Colors.kt): graphite #3F3F46, indigo #4F46E5,
indigo-400 #818CF8 for accents on graphite, white.
Original artwork; no MITAOE/MasterSoft logo, crest or wordmark is used.

Usage: python3 scripts/generate_logo.py   (needs Pillow)
"""
import math
import os
import sys
import tempfile

# realpath, not abspath: invoked through a symlink elsewhere, abspath
# would write the icons into the symlink's tree instead of this repo.
ROOT = os.path.join(os.path.dirname(os.path.realpath(__file__)), "..")

GRAPHITE = "#3F3F46"
INDIGO = "#4F46E5"
INDIGO_LIGHT = "#818CF8"
WHITE = "#FFFFFF"

# --- shared geometry, in the 108x108 adaptive-icon viewport -----------------
CX = CY = 54.0
BADGE_R = 23.0
LOBES = 9
AMP = 0.04
TILT = 0.0
# M polygon (x right, y down): stems 41.5..46.7 and 61.3..66.5, top 42.75,
# baseline 65.25, outer vertex (54, 52.05), inner vertex (54, 58.55).
# Bbox centre is exactly (54, 54), the badge centre.
M_POINTS = [
    (41.5, 65.25), (41.5, 42.75), (46.7, 42.75), (54.0, 52.05),
    (61.3, 42.75), (66.5, 42.75), (66.5, 65.25), (61.3, 65.25),
    (61.3, 50.65), (54.0, 58.55), (46.7, 50.65), (46.7, 65.25),
]
# Diamond: tips flush with the outer/inner vertices; half-width chosen so
# the upper edges are parallel to the outer diagonals (slope 9.3/7.3) and
# the lower edges lie on the inner diagonals (slope 7.9/7.3):
# w = 6.5 / (9.3/7.3 + 7.9/7.3) = 2.758, waist y = 52.05 + w*9.3/7.3.
DIAMOND = [(54.0, 52.05), (56.758, 55.564), (54.0, 58.55), (51.242, 55.564)]
# Chip centre on the exact NE diagonal, 25.5 units from the badge centre:
# its halo (r 4.5) clears the inner ring (r ~20.0 + 0.45 stroke) instead
# of cutting it, still overlaps the badge rim (r ~22.7 there), and its
# outer edge (30.0 from centre) stays inside the 33-unit safe radius.
# Bbox of badge+chip is then centred at (54, 53.48): the chip stays
# inside the badge bbox, whose lobe-top/valley-bottom asymmetry is
# the 0.52 (preview_png shifts down by ~that much).
CHIP = (54.0 + 25.5 / math.sqrt(2), 54.0 - 25.5 / math.sqrt(2))
CHIP_R_OUT, CHIP_R_IN = 4.5, 3.4
RING_SCALE = 0.87           # inner scallop ring, fraction of badge radius


def cookie_points(cx, cy, r, n=180):
    pts = []
    for i in range(n):
        t = 2 * math.pi * i / n
        rr = r * (1 + AMP * math.cos(LOBES * (t + math.pi / 2))) / (1 + AMP)
        pts.append((cx + rr * math.cos(t), cy + rr * math.sin(t)))
    return pts


def path_data(pts):
    return "M" + "L".join(f"{x:.3f},{y:.3f}" for x, y in pts) + "Z"


def circle_path(cx, cy, r):
    return f"M{cx},{cy - r}a{r},{r} 0 1,0 0.01,0Z"


BADGE = path_data(cookie_points(CX, CY, BADGE_R, n=180))
RING = path_data(cookie_points(CX, CY, BADGE_R * RING_SCALE, n=180))
M_PATH = path_data(M_POINTS)
DIAMOND_PATH = path_data(DIAMOND)


def badge_paths(badge, m_fill, accent, ring, chip_ring, chip_core, indent="    "):
    """Vector <path> lines for one colourway (chip optionally grouped)."""
    return [
        f'{indent}<path android:fillColor="#FF{badge[1:]}" android:pathData="{BADGE}" />',
        f'{indent}<path android:strokeColor="{ring}" android:strokeWidth="0.9"'
        f' android:fillColor="#00000000" android:pathData="{RING}" />',
        f'{indent}<path android:fillColor="#FF{m_fill[1:]}" android:pathData="{M_PATH}" />',
        f'{indent}<path android:fillColor="#FF{accent[1:]}" android:pathData="{DIAMOND_PATH}" />',
    ], [
        f'{indent}<path android:fillColor="#FF{chip_ring[1:]}"'
        f' android:pathData="{circle_path(*CHIP, CHIP_R_OUT)}" />',
        f'{indent}<path android:fillColor="#FF{chip_core[1:]}"'
        f' android:pathData="{circle_path(*CHIP, CHIP_R_IN)}" />',
    ]


# Colourways: (badge, M, diamond, ring stroke ARGB, chip ring, chip core)
DARK = (GRAPHITE, WHITE, INDIGO_LIGHT, "#66818CF8", WHITE, INDIGO)
LIGHT = (WHITE, GRAPHITE, INDIGO, "#664F46E5", WHITE, INDIGO)  # white chip ring = sticker halo on coloured bgs


def foreground_xml(colourway, comment):
    body, chip = badge_paths(*colourway)
    lines = [
        '<?xml version="1.0" encoding="utf-8"?>',
        f"<!-- {comment} -->",
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="108dp" android:height="108dp"',
        '    android:viewportWidth="108" android:viewportHeight="108">',
        f'  <group android:pivotX="54" android:pivotY="54" android:rotation="{TILT:g}">',
        *body, *chip,
        "  </group>",
        "</vector>",
        "",
    ]
    return "\n".join(lines)


def splash_xml(colourway, comment):
    body, chip = badge_paths(*colourway, indent="      ")
    lines = [
        '<?xml version="1.0" encoding="utf-8"?>',
        f"<!-- {comment} -->",
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="108dp" android:height="108dp"',
        '    android:viewportWidth="108" android:viewportHeight="108">',
        '  <group android:name="badge" android:pivotX="54" android:pivotY="54"'
        ' android:scaleX="1" android:scaleY="1">',
        f'    <group android:pivotX="54" android:pivotY="54" android:rotation="{TILT:g}">',
        *body,
        f'      <group android:name="chip" android:pivotX="{CHIP[0]:g}"'
        f' android:pivotY="{CHIP[1]:g}">',
        *[c.replace("      <", "        <", 1) for c in chip],
        "      </group>",
        "    </group>",
        "  </group>",
        "</vector>",
        "",
    ]
    return "\n".join(lines)


def monochrome_xml():
    return "\n".join([
        '<?xml version="1.0" encoding="utf-8"?>',
        "<!-- MITAOE Mate themed icon: cookie badge in one colour, M cut out (evenOdd). -->",
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="108dp" android:height="108dp"',
        '    android:viewportWidth="108" android:viewportHeight="108">',
        f'  <group android:pivotX="54" android:pivotY="54" android:rotation="{TILT:g}">',
        f'    <path android:fillColor="#FFFFFFFF" android:fillType="evenOdd"'
        f' android:pathData="{BADGE} {M_PATH}" />',
        "  </group>",
        "</vector>",
        "",
    ])


def notification_xml():
    # Same badge+M, scaled from the 108 viewport into 24dp (R 23 -> 10.5).
    s = 10.5 / BADGE_R
    badge = path_data(cookie_points(12, 12, 10.5, n=180))
    m = path_data([(12 + (x - CX) * s, 12 + (y - CY) * s) for x, y in M_POINTS])
    return "\n".join([
        '<?xml version="1.0" encoding="utf-8"?>',
        "<!-- Status bar icon: MITAOE Mate cookie badge, M cut out, one colour. -->",
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"',
        '    android:width="24dp" android:height="24dp"',
        '    android:viewportWidth="24" android:viewportHeight="24">',
        f'  <group android:pivotX="12" android:pivotY="12" android:rotation="{TILT:g}">',
        f'    <path android:fillColor="#FFFFFFFF" android:fillType="evenOdd"'
        f' android:pathData="{badge} {m}" />',
        "  </group>",
        "</vector>",
        "",
    ])


# --- 1024x1024 preview (Pillow, 4x supersampled) ----------------------------
def hex_rgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def preview_png(path):
    from PIL import Image, ImageDraw, ImageFilter

    S = 4                       # supersample factor
    W = 1024 * S
    # Diagonal indigo -> graphite field, rendered small and upscaled so
    # the gradient is smooth (no stepped banding).
    top, mid, bot = hex_rgb("#312E81"), hex_rgb("#4338CA"), hex_rgb("#27272A")
    G = 512
    bg = Image.new("RGB", (G, G))
    px = bg.load()
    for y in range(G):
        for x in range(G):
            t = (x + y) / (2 * (G - 1))
            if t < 0.55:
                a, b, u = top, mid, t / 0.55
            else:
                a, b, u = mid, bot, (t - 0.55) / 0.45
            px[x, y] = tuple(round(a[i] + (b[i] - a[i]) * u) for i in range(3))
    img = bg.resize((W, W), Image.BICUBIC).convert("RGBA")


    # Soft shadow under the badge.
    scale = (W * 0.62) / (2 * BADGE_R)      # badge diameter = 62% of canvas
    # Optical centring: a lobe is centred at the top and a valley at the
    # bottom, so the mark's bbox sits ~0.54 units above its geometric
    # centre; shift the preview down by that much (icon geometry stays
    # centred in its viewport for adaptive masking).
    def tx(x, y):
        return (W / 2 + (x - CX) * scale, W / 2 + (y - CY + 0.54) * scale)

    shadow = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    sd.polygon([tx(x, y + 1.6) for x, y in cookie_points(CX, CY, BADGE_R, n=720)],
               fill=(15, 12, 60, 130))
    scx, scy = tx(CHIP[0], CHIP[1] + 1.6)
    srr = CHIP_R_OUT * scale
    sd.ellipse([scx - srr, scy - srr, scx + srr, scy + srr],
               fill=(15, 12, 60, 130))
    img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(28 * S)))

    # The mark itself (light colourway), upright and mirror-symmetric.
    mark = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    d = ImageDraw.Draw(mark)
    d.polygon([tx(x, y) for x, y in cookie_points(CX, CY, BADGE_R, n=720)],
              fill=hex_rgb(WHITE) + (255,))
    # Inner ring as a filled band (outer scallop minus inner scallop) in the
    # solid blend of the vector's #664F46E5 stroke over the white badge.
    blend = tuple(round(0.4 * a + 0.6 * 255) for a in hex_rgb(INDIGO))
    r_mid = BADGE_R * RING_SCALE
    d.polygon([tx(x, y) for x, y in cookie_points(CX, CY, r_mid + 0.45, n=720)],
              fill=blend + (255,))
    d.polygon([tx(x, y) for x, y in cookie_points(CX, CY, r_mid - 0.45, n=720)],
              fill=hex_rgb(WHITE) + (255,))
    d.polygon([tx(x, y) for x, y in M_POINTS], fill=hex_rgb(GRAPHITE) + (255,))
    d.polygon([tx(x, y) for x, y in DIAMOND], fill=hex_rgb(INDIGO) + (255,))
    for r, col in [(CHIP_R_OUT, WHITE), (CHIP_R_IN, INDIGO)]:
        cx, cy = tx(*CHIP)
        rr = r * scale
        d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], fill=hex_rgb(col) + (255,))
    # No rotation/resampling: edges stay crisp through the 4x downscale.
    img.alpha_composite(mark)

    img.convert("RGB").resize((1024, 1024), Image.LANCZOS).save(path, optimize=True)


def preview_svg():
    """Text-SVG twin of preview_png (README uses it: the push helper
    excludes PNG/binary files, see docs/BRANDING.md). Same geometry and
    field as the PNG: badge diameter 62% of the 1024 canvas, shifted
    down 0.54 units for optical centring (see preview_png). Emitted
    here so the SVG cannot drift from the PNG/vectors."""
    scale = (1024 * 0.62) / (2 * BADGE_R)
    ty = 512 + 0.54 * scale
    return "\n".join([
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"'
        ' role="img" aria-label="MITAOE Mate logo">',
        "  <!-- Generated by scripts/generate_logo.py; do not edit by hand.",
        "       Text-SVG twin of docs/logo-preview.png (same geometry:",
        "       9-lobe cookie badge r=23 in a 108 viewport, geometric M,",
        "       indigo diamond/chip). The README uses this file because the",
        "       push helper excludes PNG/binary files; see docs/BRANDING.md. -->",
        "  <defs>",
        '    <linearGradient id="field" x1="0" y1="0" x2="1" y2="1">',
        '      <stop offset="0" stop-color="#312E81"/>',
        '      <stop offset="0.55" stop-color="#4338CA"/>',
        '      <stop offset="1" stop-color="#27272A"/>',
        "    </linearGradient>",
        "  </defs>",
        '  <rect width="1024" height="1024" fill="url(#field)"/>',
        f'  <g transform="translate(512 {ty:.2f}) scale({scale:.4f})'
        ' translate(-54 -54)">',
        f'    <path fill="{WHITE}" d="{BADGE}"/>',
        f'    <path fill="none" stroke="{INDIGO}" stroke-opacity="0.4"'
        f' stroke-width="0.9" d="{RING}"/>',
        f'    <path fill="{GRAPHITE}" d="{M_PATH}"/>',
        f'    <path fill="{INDIGO}" d="{DIAMOND_PATH}"/>',
        f'    <circle cx="{CHIP[0]:.3f}" cy="{CHIP[1]:.3f}"'
        f' r="{CHIP_R_OUT:g}" fill="{WHITE}"/>',
        f'    <circle cx="{CHIP[0]:.3f}" cy="{CHIP[1]:.3f}"'
        f' r="{CHIP_R_IN:g}" fill="{INDIGO}"/>',
        "  </g>",
        "</svg>",
        "",
    ])


def main():
    if len(sys.argv) > 1:
        sys.exit("usage: python3 scripts/generate_logo.py  (no arguments)")
    res = os.path.join(ROOT, "app", "res", "drawable")
    files = {
        "ic_launcher_foreground.xml": foreground_xml(
            DARK, "MITAOE Mate icon (dark badge for yellow/white launcher icons): "
                  "graphite (#3F3F46) cookie badge, white M, indigo-400 vertex diamond "
                  "and rim chip; upright, mirror-symmetric. "
                  "Generated by scripts/generate_logo.py; see docs/BRANDING.md."),
        "ic_launcher_foreground_light.xml": foreground_xml(
            LIGHT, "MITAOE Mate icon (light badge for orange/green/blue launcher icons): "
                   "white cookie badge, graphite M, indigo (#4F46E5) vertex diamond "
                   "and rim chip. Generated by scripts/generate_logo.py."),
        "ic_launcher_monochrome.xml": monochrome_xml(),
        "ic_notification.xml": notification_xml(),
        "splash_badge.xml": splash_xml(
            DARK, "MITAOE Mate splash badge (ic_launcher_foreground artwork); "
                  "chip named so splash_icon.xml can pulse it. "
                  "Generated by scripts/generate_logo.py."),
        "splash_badge_light.xml": splash_xml(
            LIGHT, "splash_badge.xml with the light badge, for the coloured app "
                   "icons (splash_icon_light.xml). Generated by scripts/generate_logo.py."),
    }
    # Render everything to temp files beside their targets first, then
    # replace: the PNG is the only output needing Pillow, so a missing
    # Pillow (or a failed write) fails before any file is touched instead
    # of leaving fresh vectors next to a stale preview, or a truncated
    # preview where the good one was.
    out = os.path.join(ROOT, "docs", "logo-preview.png")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    os.makedirs(res, exist_ok=True)
    pending = []  # (temp path, final path, label)
    try:
        fd, tmp = tempfile.mkstemp(dir=os.path.dirname(out), suffix=".png")
        os.close(fd)
        # chmod before any replace (here and below): chmod inside the
        # replace loop could fail after some files were already swapped,
        # leaving the mixed set this staging exists to avoid.
        os.chmod(tmp, 0o644)  # mkstemp makes 0600; these are repo files
        pending.append((tmp, out, "docs/logo-preview.png"))
        try:
            preview_png(tmp)
        except ImportError:
            sys.exit(
                "generate_logo: Pillow is required (pip install Pillow); "
                "no files written"
            )
        svg_out = os.path.join(ROOT, "docs", "logo-preview.svg")
        fd, tmp = tempfile.mkstemp(dir=os.path.dirname(svg_out), suffix=".svg")
        pending.append((tmp, svg_out, "docs/logo-preview.svg"))
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as f:
            f.write(preview_svg())
        os.chmod(tmp, 0o644)
        for name, text in files.items():
            fd, tmp = tempfile.mkstemp(dir=res, suffix=".xml")
            # Pending before the write: a failed write used to orphan
            # the temp file in res/ (the finally only cleans pending).
            pending.append((tmp, os.path.join(res, name),
                            os.path.join("app/res/drawable", name)))
            with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
            os.chmod(tmp, 0o644)
        for tmp, final, label in pending:
            os.replace(tmp, final)
            print("wrote", label)
    finally:
        for tmp, _, _ in pending:
            if os.path.exists(tmp):
                os.unlink(tmp)


if __name__ == "__main__":
    main()
