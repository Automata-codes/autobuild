#!/usr/bin/env python3
"""Draw the Autobuild brand mark (gold gear + silver robot, amber >_ face).

Deterministic redraw of the supplied logo composition, supersampled
at 2048x2048 (authored in 1024-space, drawn at 2x for smooth edges):
navy background, glowing amber gear ring, silver robot head with antenna,
black face screen. Also emits assets/logo.svg (flat vector twin for docs/web)
and branding/icon-64.png (favicon size).

Run: python3 scripts/draw_logo.py
"""
import math
import pathlib

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = pathlib.Path(__file__).resolve().parent.parent
S = 1024          # design space (all coordinates below are in this space)
SS = 2            # supersample factor: draw at 2x, save at 2048px
CS = S * SS       # canvas size
CX = CY = S // 2


class _Scaled:
    """ImageDraw proxy that scales coordinates/strokes by SS.

    Lets the whole composition be authored in 1024-space while
    rendering supersampled at 2048px for genuinely smooth edges.
    """

    def __init__(self, draw, k):
        self._d, self._k = draw, k

    def _pts(self, xy):
        return [(x * self._k, y * self._k) for x, y in xy]

    def _box(self, xy):
        return [v * self._k for v in xy]

    def _kw(self, kw):
        if "width" in kw:
            kw = dict(kw)
            kw["width"] = max(1, round(kw["width"] * self._k))
        return kw

    def polygon(self, xy, **kw):
        return self._d.polygon(self._pts(xy), **self._kw(kw))

    def line(self, xy, **kw):
        return self._d.line(self._pts(xy), **self._kw(kw))

    def rectangle(self, xy, **kw):
        return self._d.rectangle(self._box(xy), **self._kw(kw))

    def ellipse(self, xy, **kw):
        return self._d.ellipse(self._box(xy), **self._kw(kw))

    def rounded_rectangle(self, xy, radius=0, **kw):
        return self._d.rounded_rectangle(
            self._box(xy), radius=radius * self._k, **self._kw(kw))


def SDraw(img, mode=None):
    d = ImageDraw.Draw(img, mode) if mode else ImageDraw.Draw(img)
    return _Scaled(d, SS)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def vgradient(size, top, bottom):
    small = Image.new("RGB", (1, size[1]))
    for y in range(size[1]):
        small.putpixel((0, y), lerp(top, bottom, y / max(1, size[1] - 1)))
    return small.resize(size)


def vgradient3(size, top, mid, bottom):
    """Three-stop vertical gradient: highlight -> body -> shade."""
    small = Image.new("RGB", (1, size[1]))
    for y in range(size[1]):
        t = y / max(1, size[1] - 1)
        c = lerp(top, mid, t * 2) if t < 0.5 else lerp(mid, bottom, (t - 0.5) * 2)
        small.putpixel((0, y), c)
    return small.resize(size)


def chaikin(pts, iterations=2):
    """Round polygon corners by iterated Chaikin corner-cutting.

    Two passes at ratio 0.25 turn the gear's sharp tooth corners
    into smooth, machined-looking blends.
    """
    for _ in range(iterations):
        out = []
        for i in range(len(pts)):
            a, b = pts[i], pts[(i + 1) % len(pts)]
            out.append((0.75 * a[0] + 0.25 * b[0], 0.75 * a[1] + 0.25 * b[1]))
            out.append((0.25 * a[0] + 0.75 * b[0], 0.25 * a[1] + 0.75 * b[1]))
        pts = out
    return pts


def radial_bg():
    n = 128
    img = Image.new("RGB", (n, n))
    edge, centre = (5, 7, 14), (17, 22, 42)
    for y in range(n):
        for x in range(n):
            dx, dy = (x - n / 2) / (n / 2), (y - n / 2) / (n / 2)
            t = max(0.0, 1.0 - math.sqrt(dx * dx + dy * dy) * 0.85)
            img.putpixel((x, y), lerp(edge, centre, t))
    return img.resize((CS, CS), Image.BICUBIC)


def gear_points(cx, cy, r_tooth, r_root, teeth=10):
    pts = []
    step = 2 * math.pi / teeth
    tooth_frac = 0.38  # fraction of a step occupied by a tooth top
    for i in range(teeth):
        a0 = i * step - math.pi / 2 + step / 2 + step / 2
        for frac, r in ((0.0, r_root), (0.5 - tooth_frac / 2, r_root),
                        (0.5 - tooth_frac / 2, r_tooth), (0.5 + tooth_frac / 2, r_tooth),
                        (0.5 + tooth_frac / 2, r_root)):
            a = a0 + frac * step
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return chaikin(pts, iterations=2)


def octagon(x0, y0, x1, y1, cut):
    return [(x0 + cut, y0), (x1 - cut, y0), (x1, y0 + cut), (x1, y1 - cut),
            (x1 - cut, y1), (x0 + cut, y1), (x0, y1 - cut), (x0, y0 + cut)]


def main():
    img = radial_bg()
    draw = SDraw(img, "RGBA")
    gear = gear_points(CX, CY, 368, 302)
    r_hole = 240

    # Amber glow behind the gear.
    glow = Image.new("RGBA", (CS, CS), (0, 0, 0, 0))
    gd = SDraw(glow)
    gd.polygon(gear, fill=(245, 158, 32, 120))
    glow = glow.filter(ImageFilter.GaussianBlur(76))
    img.paste(Image.alpha_composite(img.convert("RGBA"), glow).convert("RGB"), (0, 0))
    draw = SDraw(img, "RGBA")

    # Gear body: gold vertical gradient clipped to the gear mask, hole punched.
    mask = Image.new("L", (CS, CS), 0)
    md = SDraw(mask)
    md.polygon(gear, fill=255)
    md.ellipse([CX - r_hole, CY - r_hole, CX + r_hole, CY + r_hole], fill=0)
    # Feather the mask so the gear silhouette is anti-aliased, not jagged.
    mask = mask.filter(ImageFilter.GaussianBlur(4))
    gold = vgradient3((CS, CS), (255, 199, 96), (243, 159, 36), (211, 121, 8))
    img.paste(gold, (0, 0), mask)
    draw = SDraw(img, "RGBA")
    # Bevel light (top-left) and shade (bottom-right) along the gear outline.
    draw.polygon(gear, outline=(255, 220, 150, 160))
    for pts, col in ((gear, (255, 214, 130, 120)),):
        for i in range(0, len(pts), 2):
            a, b = pts[i], pts[(i + 1) % len(pts)]
            if a[1] + b[1] < 2 * CY:
                draw.line([a, b], fill=col, width=5)
    # Inner ring shadow where the hole meets the gear.
    draw.ellipse([CX - r_hole, CY - r_hole, CX + r_hole, CY + r_hole],
                 outline=(120, 70, 0, 160), width=10)
    draw.ellipse([CX - r_hole + 10, CY - r_hole + 10, CX + r_hole - 10, CY + r_hole - 10],
                 outline=(255, 200, 110, 90), width=4)

    # Antenna: stem + glowing amber ball.
    draw.rectangle([CX - 13, 262, CX + 13, 392], fill=(178, 186, 200, 255),
                   outline=(84, 92, 108, 255), width=4)
    for r, alpha in ((78, 60), (58, 110)):
        draw.ellipse([CX - r, 252 - r, CX + r, 252 + r], fill=(247, 168, 32, alpha))
    ball = Image.new("RGBA", (CS, CS), (0, 0, 0, 0))
    bd = SDraw(ball)
    bd.ellipse([CX - 46, 252 - 46, CX + 46, 252 + 46], fill=(255, 183, 66, 255))
    bd.ellipse([CX - 46, 252 - 46, CX + 46, 252 + 46], outline=(255, 214, 140, 255), width=5)
    bd.ellipse([CX - 20, 252 - 26, CX + 4, 252 - 2], fill=(255, 240, 200, 235))
    ball = ball.filter(ImageFilter.GaussianBlur(2.4))
    img.paste(Image.alpha_composite(img.convert("RGBA"), ball).convert("RGB"), (0, 0))
    draw = SDraw(img, "RGBA")

    # Ears (behind head).
    for x0, x1 in ((252, 318), (706, 772)):
        ear_mask = Image.new("L", (CS, CS), 0)
        SDraw(ear_mask).rounded_rectangle([x0, 472, x1, 596], 18, fill=255)
        ear_mask = ear_mask.filter(ImageFilter.GaussianBlur(3))
        silver = vgradient3((CS, CS), (248, 250, 253), (205, 213, 225), (138, 149, 165))
        img.paste(silver, (0, 0), ear_mask)
        draw = SDraw(img, "RGBA")
        draw.rounded_rectangle([x0, 472, x1, 596], 18, outline=(84, 92, 108, 255), width=5)
        mx = (x0 + x1) // 2
        draw.polygon([(x0 + 10, 492), (mx, 482), (mx, 532), (x0 + 10, 542)],
                     fill=(255, 255, 255, 70))

    # Head: silver gradient octagon with dark outline.
    hx0, hy0, hx1, hy1 = 300, 356, 724, 706
    head_mask = Image.new("L", (CS, CS), 0)
    SDraw(head_mask).polygon(octagon(hx0, hy0, hx1, hy1, 74), fill=255)
    head_mask = head_mask.filter(ImageFilter.GaussianBlur(4))
    silver = vgradient3((CS, CS), (255, 255, 255), (216, 223, 234), (146, 157, 174))
    img.paste(silver, (0, 0), head_mask)
    draw = SDraw(img, "RGBA")
    draw.polygon(octagon(hx0, hy0, hx1, hy1, 74), outline=(84, 92, 108, 255))
    for i in range(6):
        draw.polygon(octagon(hx0 - i, hy0 - i, hx1 + i, hy1 + i, 74 + i),
                     outline=(84, 92, 108, 255))
    # Facet seams like the reference mark.
    draw.line([(430, 400), (512, 356), (594, 400)], fill=(110, 120, 136, 160), width=6)
    draw.line([(352, 452), (300 + 74, 372)], fill=(110, 120, 136, 120), width=6)
    draw.line([(672, 452), (724 - 74, 372)], fill=(110, 120, 136, 120), width=6)
    draw.polygon([(330, 372), (470, 360), (430, 420), (340, 430)], fill=(255, 255, 255, 46))

    # Chin plate.
    draw.polygon([(432, 706), (592, 706), (568, 762), (456, 762)], fill=(122, 133, 150, 255),
                 outline=(84, 92, 108, 255))
    draw.line([(456, 720), (568, 720)], fill=(210, 218, 230, 255), width=5)

    # Soft top-left sheen across the head, clipped to the head silhouette.
    sheen = Image.new("RGBA", (CS, CS), (0, 0, 0, 0))
    SDraw(sheen).polygon(
        [(318, 362), (575, 356), (468, 486), (318, 512)], fill=(255, 255, 255, 64))
    sheen = sheen.filter(ImageFilter.GaussianBlur(48))
    alpha = ImageChops.multiply(sheen.split()[3], head_mask)
    sheen.putalpha(alpha)
    img = Image.alpha_composite(img.convert("RGBA"), sheen).convert("RGB")
    draw = SDraw(img, "RGBA")

    # Face screen: silver bezel, near-black screen.
    fx0, fy0, fx1, fy1 = 352, 424, 672, 646
    draw.rounded_rectangle([fx0, fy0, fx1, fy1], 58, fill=(238, 242, 248, 255))
    draw.rounded_rectangle([fx0 + 18, fy0 + 18, fx1 - 18, fy1 - 18], 44,
                           fill=(4, 6, 12, 255))
    draw.rounded_rectangle([fx0 + 18, fy0 + 18, fx1 - 18, fy1 - 18], 44,
                           outline=(150, 160, 176, 255), width=4)

    # Amber terminal prompt: chevron (polygon) + underscore, with glow.
    prompt = Image.new("RGBA", (CS, CS), (0, 0, 0, 0))
    pd = SDraw(prompt)
    chevron = [(418, 466), (548, 534), (418, 602), (418, 556), (488, 534), (418, 508)]
    pd.polygon(chevron, fill=(255, 172, 38, 255))
    pd.rectangle([536, 582, 628, 612], fill=(255, 172, 38, 255))
    glow2 = prompt.filter(ImageFilter.GaussianBlur(20))
    comp = Image.alpha_composite(img.convert("RGBA"), glow2)
    comp = Image.alpha_composite(comp, prompt)
    img = comp.convert("RGB")

    # Gentle smoothing pass: a whisper of blur melts residual aliasing,
    # a light unsharp brings the edges back without harshness.
    img = img.filter(ImageFilter.GaussianBlur(0.8))
    img = img.filter(ImageFilter.UnsharpMask(radius=4, percent=55, threshold=2))

    out = ROOT / "branding" / "logo.png"
    out.parent.mkdir(parents=True, exist_ok=True)
    img.save(out)
    img.resize((64, 64), Image.LANCZOS).save(ROOT / "branding" / "icon-64.png")
    write_svg(gear, r_hole)
    print(f"wrote {out} ({img.size[0]}x{img.size[1]}) + branding/icon-64.png + assets/logo.svg")


def write_svg(gear, r_hole):
    pts = " ".join(f"{x:.1f},{y:.1f}" for x, y in gear)
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="gold" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffb840"/><stop offset="1" stop-color="#db820a"/>
    </linearGradient>
    <linearGradient id="silver" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#fcfdff"/><stop offset="1" stop-color="#96a0b0"/>
    </linearGradient>
  </defs>
  <rect width="1024" height="1024" rx="180" fill="#0a0d18"/>
  <path fill="url(#gold)" fill-rule="evenodd"
        d="M{pts[0].replace(' ', ' L')} Z M512,{512-r_hole} a{r_hole},{r_hole} 0 1,0 0,{2*r_hole} a{r_hole},{r_hole} 0 1,0 0,-{2*r_hole} Z"/>
  <rect x="499" y="262" width="26" height="130" fill="#b2bac8"/>
  <circle cx="512" cy="252" r="46" fill="#ffb742"/>
  <rect x="300" y="356" width="424" height="350" rx="74" fill="url(#silver)" stroke="#545c6c" stroke-width="8"/>
  <rect x="352" y="424" width="320" height="222" rx="58" fill="#04060c" stroke="#eef2f8" stroke-width="14"/>
  <polygon points="418,466 548,534 418,602 418,556 488,534 418,508" fill="#ffac26"/>
  <rect x="536" y="582" width="92" height="30" fill="#ffac26"/>
  <polygon points="432,706 592,706 568,762 456,762" fill="#7a8596"/>
</svg>
"""
    p = ROOT / "assets" / "logo.svg"
    p.write_text(svg)
    p2 = ROOT / "assets" / "icon.svg"
    p2.write_text(svg.replace('rx="180"', 'rx="180"'))


if __name__ == "__main__":
    main()
