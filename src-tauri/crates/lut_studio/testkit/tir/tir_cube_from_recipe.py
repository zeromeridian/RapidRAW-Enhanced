#!/usr/bin/env python3
"""Builds a ThisIsRAW finishing LUT (.cube, 3D) from a look recipe JSON.

    python3 tir_cube_from_recipe.py look.json            -> writes <name>.cube next to it
    python3 tir_cube_from_recipe.py look.json out.cube

No dependencies. The LUT acts on the finished photo (Effects > LUT), in display sRGB 0..1,
after every slider. Steps run in this order; leave a step at its default to skip it:

  1. gain       per-channel multiply in linear light (white balance-like)
  2. exposure   stops, in linear light: x * 2^ev
  3. contrast   S-curve around mid grey 0.5 (display): -100..100
  4. lift/gamma/gain wheels, per channel (display): out = gain*(x + lift*(1-x))^(1/gamma)
  5. saturation -100..100 around Rec.709 luma (-100 = grey)
  6. split tone shadows/highlights: hue 0..360, strength 0..100, balance -100..100
  7. monochrome optional B&W channel mix (weights are normalised)
  8. curves     luma + red/green/blue points 0..255 (monotone cubic, like a tone curve)
  9. amount     0..100 mix of the result with the input
"""
import colorsys, json, math, os, sys

DEFAULT = {
    "name": "My Look", "size": 33,
    "gain": [1.0, 1.0, 1.0], "exposure": 0.0, "contrast": 0,
    "lift": [0.0, 0.0, 0.0], "gamma": [1.0, 1.0, 1.0], "wheelGain": [1.0, 1.0, 1.0],
    "saturation": 0,
    "splitTone": {"shadowHue": 220, "shadowStrength": 0, "highlightHue": 40,
                  "highlightStrength": 0, "balance": 0},
    "monochrome": {"enabled": False, "mix": [0.30, 0.59, 0.11]},
    "curves": {c: [[0, 0], [255, 255]] for c in ("luma", "red", "green", "blue")},
    "amount": 100,
}

def merge(base, over):
    out = dict(base)
    for k, v in over.items():
        if k.startswith("_"):
            continue
        if k not in base:
            raise SystemExit(f"Unknown key '{k}'")
        out[k] = merge(base[k], v) if isinstance(base[k], dict) and k != "curves" else v
    if "curves" in over:
        out["curves"] = {**base["curves"], **over["curves"]}
    return out

def to_lin(v): return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
def to_srgb(v):
    v = max(v, 0.0)
    return 12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055
def clamp(v): return min(max(v, 0.0), 1.0)
def luma(r, g, b): return 0.2126 * r + 0.7152 * g + 0.0722 * b

def monotone(points):
    """Fritsch-Carlson monotone cubic through 0..255 points, returned as f(0..1)->0..1."""
    pts = sorted((x / 255.0, y / 255.0) for x, y in points)
    if len(pts) < 2 or pts[0][0] != 0 or pts[-1][0] != 1:
        raise SystemExit("A curve needs points at x=0 and x=255")
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    n = len(xs)
    d = [(ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]) for i in range(n - 1)]
    m = [d[0]] + [0 if d[i - 1] * d[i] <= 0 else (d[i - 1] + d[i]) / 2 for i in range(1, n - 1)] + [d[-1]]
    for i in range(n - 1):
        if d[i] == 0:
            m[i] = m[i + 1] = 0
        else:
            a, b = m[i] / d[i], m[i + 1] / d[i]
            s = a * a + b * b
            if s > 9:
                t = 3 / math.sqrt(s)
                m[i], m[i + 1] = t * a * d[i], t * b * d[i]
    def f(x):
        x = clamp(x)
        i = min(max(next((j for j in range(n - 1) if x <= xs[j + 1]), n - 2), 0), n - 2)
        h = xs[i + 1] - xs[i]; t = (x - xs[i]) / h
        h00, h10 = 2*t**3 - 3*t**2 + 1, t**3 - 2*t**2 + t
        h01, h11 = -2*t**3 + 3*t**2, t**3 - t**2
        return clamp(h00 * ys[i] + h10 * h * m[i] + h01 * ys[i + 1] + h11 * h * m[i + 1])
    return f

def build(r):
    size = int(r["size"])
    if not 2 <= size <= 65:
        raise SystemExit("size must be 2..65 (33 recommended; over 65 is not embedded in edits)")
    curve = {c: monotone(r["curves"][c]) for c in ("luma", "red", "green", "blue")}
    ev = 2.0 ** r["exposure"]
    k = r["contrast"] / 100.0
    sat = 1 + r["saturation"] / 100.0
    st = r["splitTone"]
    def tint(hue, strength):
        cr, cg, cb = colorsys.hsv_to_rgb((hue % 360) / 360.0, 1, 1)
        s = strength / 100.0 * 0.25
        return [(c - 0.5) * 2 * s for c in (cr, cg, cb)]  # zero-mean-ish offsets
    sh, hi = tint(st["shadowHue"], st["shadowStrength"]), tint(st["highlightHue"], st["highlightStrength"])
    pivot = 0.5 + st["balance"] / 200.0
    mono = r["monochrome"]
    mix = mono["mix"]; total = sum(mix) or 1.0; mix = [w / total for w in mix]
    amt = r["amount"] / 100.0

    def look(rgb):
        lin = [to_lin(v) * g * ev for v, g in zip(rgb, r["gain"])]
        c = [clamp(to_srgb(v)) for v in lin]
        if k:
            # Smooth S-curve: blend with smoothstep-like sigmoid around 0.5.
            c = [clamp(v + k * (v - 0.5) * (1 - abs(2 * v - 1)) * 1.0) for v in c]
        c = [clamp(gn * clamp(v + l * (1 - v)) ** (1 / max(gm, 0.01)))
             for v, l, gm, gn in zip(c, r["lift"], r["gamma"], r["wheelGain"])]
        y = luma(*c)
        c = [clamp(y + (v - y) * sat) for v in c]
        if st["shadowStrength"] or st["highlightStrength"]:
            ws = clamp((pivot - y) / max(pivot, 1e-6)); wh = clamp((y - pivot) / max(1 - pivot, 1e-6))
            c = [clamp(v + ws * a + wh * b) for v, a, b in zip(c, sh, hi)]
        if mono["enabled"]:
            g = clamp(sum(v * w for v, w in zip(c, mix))); c = [g, g, g]
        c = [curve["luma"](v) for v in c]
        c = [curve["red"](c[0]), curve["green"](c[1]), curve["blue"](c[2])]
        return [clamp(i + (o - i) * amt) for i, o in zip(rgb, c)]

    lines = [f'TITLE "{r["name"]}"', "# Made with tir_cube_from_recipe.py for ThisIsRAW (Effects > LUT)",
             f"LUT_3D_SIZE {size}", "DOMAIN_MIN 0.0 0.0 0.0", "DOMAIN_MAX 1.0 1.0 1.0"]
    n = size - 1
    for b in range(size):          # red changes fastest, as ThisIsRAW reads it
        for g in range(size):
            for rr in range(size):
                o = look([rr / n, g / n, b / n])
                lines.append(f"{o[0]:.6f} {o[1]:.6f} {o[2]:.6f}")
    return "\n".join(lines) + "\n"

def main():
    if len(sys.argv) < 2:
        raise SystemExit(__doc__)
    src = sys.argv[1]
    with open(src) as f:
        recipe = merge(DEFAULT, json.load(f))
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.join(
        os.path.dirname(os.path.abspath(src)), "".join(ch for ch in recipe["name"] if ch not in '/\\:*?"<>|') + ".cube")
    with open(out, "w") as f:
        f.write(build(recipe))
    print("Wrote", out)

if __name__ == "__main__":
    main()
