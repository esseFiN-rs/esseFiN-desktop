#!/usr/bin/env python3
"""Icon trial (throwaway): draws "FiN" mockups whose i has a Jellyfin-style dot.

Run `python3 make.py`. It writes mockups/NNN-name.svg and gallery.html next to
itself. Letter outlines come from fonts installed on this machine.
"""
import html
import math
import os
import re

from fontTools.misc.transform import Transform
from fontTools.pens.basePen import BasePen
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.recordingPen import DecomposingRecordingPen, RecordingPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "mockups")
SIZE = 512
ID = Transform()


# ── Outline helpers ──────────────────────────────────────────────────────────
def play(ops, pen, *transforms):
    for t in reversed(transforms):
        pen = TransformPen(pen, t)
    for op, args in ops:
        getattr(pen, op)(*args)


def record_svg(d):
    rec = RecordingPen()
    parse_path(d, rec)
    return rec.value


def xf(ops, t):
    rec = RecordingPen()
    play(ops, rec, t)
    return rec.value


def bounds(ops, *transforms):
    bp = BoundsPen(None)
    play(ops, bp, *transforms)
    return bp.bounds


def union(boxes):
    return (min(b[0] for b in boxes), min(b[1] for b in boxes),
            max(b[2] for b in boxes), max(b[3] for b in boxes))


class Flat(BasePen):
    """Outline as straight segments."""

    def __init__(self):
        super().__init__(None)
        self.segs, self.start, self.last = [], None, None

    def _moveTo(self, p):
        self.start = self.last = p

    def _lineTo(self, p):
        self.segs.append((self.last, p))
        self.last = p

    def _curveToOne(self, a, b, c):
        p0 = self.last
        for i in range(1, 13):
            t = i / 12.0
            u = 1 - t
            self._lineTo(tuple(u ** 3 * p0[j] + 3 * u * u * t * a[j] + 3 * u * t * t * b[j] + t ** 3 * c[j]
                               for j in (0, 1)))

    def _closePath(self):
        if self.last != self.start:
            self._lineTo(self.start)


def segments(shapes):
    fp = Flat()
    for ops, t in shapes:
        play(ops, fp, t)
    return fp.segs


def extents(segs, ys):
    """Leftmost and rightmost x of an outline on each scanline."""
    lo, hi = [None] * len(ys), [None] * len(ys)
    for (x0, y0), (x1, y1) in segs:
        if y0 == y1:
            continue
        a, b = sorted((y0, y1))
        for i, y in enumerate(ys):
            if a <= y <= b:
                x = x0 + (x1 - x0) * (y - y0) / (y1 - y0)
                lo[i] = x if lo[i] is None else min(lo[i], x)
                hi[i] = x if hi[i] is None else max(hi[i], x)
    return lo, hi


def push(left, right, gap):
    """How far `right` has to move right so the two are at least `gap` apart."""
    a, b = segments(left), segments(right)
    ya, yb = [p[1] for s in a for p in s], [p[1] for s in b for p in s]
    y0, y1 = max(min(ya), min(yb)) - gap, min(max(ya), max(yb)) + gap
    if y1 <= y0:
        return 0
    step = (y1 - y0) / 160.0
    ys = [y0 + i * step for i in range(161)]
    hi, lo = extents(a, ys)[1], extents(b, ys)[0]
    w = int(round(gap * 0.8 / step))            # look a little up and down as well
    need = 0
    for i in range(len(ys)):
        hs = [v for v in hi[max(0, i - w):i + w + 1] if v is not None]
        ls = [v for v in lo[max(0, i - w):i + w + 1] if v is not None]
        if hs and ls:
            need = max(need, gap - (min(ls) - max(hs)))
    return need


def smooth(pts):
    """A closed curve through points."""
    n = len(pts)
    p = RecordingPen()
    p.moveTo(pts[0])
    for i in range(n):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]
        p.curveTo((p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6),
                  (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6), p2)
    p.closePath()
    return p.value


def circle(cx, cy, r):
    return smooth([(cx + r * math.cos(math.pi * i / 16), cy + r * math.sin(math.pi * i / 16)) for i in range(32)])


def rect(x0, y0, x1, y1, r=0):
    p = RecordingPen()
    r = min(r, (x1 - x0) / 2, (y1 - y0) / 2)
    c = r * 0.5523
    p.moveTo((x0 + r, y0)); p.lineTo((x1 - r, y0))
    if r: p.curveTo((x1 - r + c, y0), (x1, y0 + r - c), (x1, y0 + r))
    p.lineTo((x1, y1 - r))
    if r: p.curveTo((x1, y1 - r + c), (x1 - r + c, y1), (x1 - r, y1))
    p.lineTo((x0 + r, y1))
    if r: p.curveTo((x0 + r - c, y1), (x0, y1 - r + c), (x0, y1 - r))
    p.lineTo((x0, y0 + r))
    if r: p.curveTo((x0, y0 + r - c), (x0 + r - c, y0), (x0 + r, y0))
    p.closePath()
    return p.value


def poly(*pts):
    p = RecordingPen()
    p.moveTo(pts[0])
    for q in pts[1:]:
        p.lineTo(q)
    p.closePath()
    return p.value


# ── Dots in Jellyfin's manner (512 × 512 space, y down) ──────────────────────
MARK_SOLID = ("M256,23.3c-61.6,0-259.8,359.4-229.6,420.1 30.2,60.7 429.3,60 459.2,0"
              "C515.5,383.4 317.6,23.3 256,23.3Z")
MARK_HOLE = ("M406.5,390.8c-19.6,39.3-281.1,39.8-300.9,0C85.8,351 215.7,115.5 256,115.5"
             "c40.3,0 170.1,235.9 150.5,275.3z")
MARK_INNER = ("M256,201.6c-20.4,0-86.2,119.3-76.2,139.4 10,20.1 142.5,19.9 152.4,0 "
              "9.9-19.9-55.7-139.4-76.2-139.4z")
MARK_GRAD = ((110.25, 213.3), (496.14, 436.09))
JF_PURPLE, JF_BLUE = "#AA5CC3", "#00A4DC"
SIL = record_svg(MARK_SOLID)
PX, PY = 256.0, 290.5        # the point the mark's own nested shapes shrink towards


def about(s, dy=0):
    return xf(SIL, Transform(s, 0, 0, s, PX * (1 - s), PY * (1 - s) + dy))


def blend(a, n=48):
    """Between a circle (a = 0) and the mark's outline (a = 1)."""
    segs, rs = segments([(SIL, ID)]), []
    for i in range(n):
        dx, dy = math.cos(2 * math.pi * i / n), math.sin(2 * math.pi * i / n)
        best = 0
        for (x0, y0), (x1, y1) in segs:
            ex, ey = x1 - x0, y1 - y0
            den = dx * ey - dy * ex
            if abs(den) > 1e-9:
                t = ((x0 - PX) * ey - (y0 - PY) * ex) / den
                u = ((x0 - PX) * dy - (y0 - PY) * dx) / den
                if t > 0 and -1e-9 <= u <= 1 + 1e-9:
                    best = max(best, t)
        rs.append(best)
    R = math.sqrt(sum(r * r for r in rs) / n)
    return smooth([(PX + ((1 - a) * R + a * r) * math.cos(2 * math.pi * i / n),
                    PY + ((1 - a) * R + a * r) * math.sin(2 * math.pi * i / n)) for i, r in enumerate(rs)])


# Filled even-odd, so a second outline inside the first is a hole.
# k: width next to the font's own dot · over: how far a pointed top pokes past a line
DOTS = {
    "round":   dict(paths=[circle(256, 256, 236)], k=1.0, over=0.015),
    "soft":    dict(paths=[blend(0.4)], k=1.06, over=0.02),
    "softer":  dict(paths=[blend(0.7)], k=1.1, over=0.03),
    "tri":     dict(paths=[SIL], k=1.14, over=0.04),
    "eye":     dict(paths=[SIL + about(0.33)], k=1.18, over=0.04),
    "softeye": dict(paths=[blend(0.55) + about(0.32)], k=1.12, over=0.025),
    "ring":    dict(paths=[SIL + about(0.5)], k=1.22, over=0.04),
    "logo":    dict(paths=[SIL + record_svg(MARK_HOLE), record_svg(MARK_INNER)], k=1.28, over=0.04),
    "disc":    dict(paths=[circle(256, 256, 236) + about(0.44, -46)], k=1.08, over=0.015),
}
for _d in DOTS.values():
    _d["box"] = bounds(_d["paths"][0])


# ── Fonts ────────────────────────────────────────────────────────────────────
U, L = "/usr/share/fonts/", os.path.expanduser("~/.local/share/fonts/")
GAB, NSD = U + "ttf-gabarito-git/Gabarito-%s.ttf", U + "noto/NotoSerifDisplay-%s.ttf"
GEIST, RFLEX = L + "inir-iris/geist/Geist.ttf", U + "TTF/RobotoFlex-VF.ttf"
GSF = L + "inir/google-sans-flex/GoogleSansFlex.ttf"
FONTS = {
    "gab-black": (GAB % "Black", {}), "gab-xbold": (GAB % "ExtraBold", {}), "gab-bold": (GAB % "Bold", {}),
    "gab-semi": (GAB % "SemiBold", {}),
    "rubik-black": (L + "inir/rubik/Rubik-Black.ttf", {}), "rubik-bold": (L + "inir/rubik/Rubik-Bold.ttf", {}),
    "archivo-sx": (L + "inir-iris/archivo/ArchivoSemiExpanded-ExtraBold.ttf", {}),
    "archivo-bold": (L + "inir-iris/archivo/Archivo-Bold.ttf", {}),
    "mont-bold": (L + "inir/montserrat/Montserrat-Bold.ttf", {}),
    "space-bold": (U + "OTF/SpaceGrotesk-Bold.otf", {}),
    "geist-black": (GEIST, {"wght": 900}), "geist-bold": (GEIST, {"wght": 700}),
    "gsf-round": (GSF, {"wght": 900, "ROND": 100, "opsz": 144}),
    "gsf": (GSF, {"wght": 900, "ROND": 0, "opsz": 144}), "gsf-700": (GSF, {"wght": 700, "ROND": 0, "opsz": 144}),
    "inter-bold": (L + "inir/inter/InterDisplay-Bold.ttf", {}),
    "oxanium": (U + "TTF/Oxanium-ExtraBold.ttf", {}),
    "readex": (U + "ttf-readex-pro/ReadexPro-bold.ttf", {}),
    "rflex": (RFLEX, {"wght": 900, "wdth": 100, "opsz": 40}),
    "rflex-cond": (RFLEX, {"wght": 900, "wdth": 62, "opsz": 40}),
    "rflex-xcond": (RFLEX, {"wght": 900, "wdth": 30, "opsz": 40}),
    "rflex-wide": (RFLEX, {"wght": 900, "wdth": 151, "opsz": 40}),
    "nimbus-narrow": (U + "gsfonts/NimbusSansNarrow-Bold.otf", {}),
    "gothic-demi": (U + "gsfonts/URWGothic-Demi.otf", {}),
    "adwaita-black": (U + "Adwaita/AdwaitaSans-Regular.ttf", {"wght": 900, "opsz": 32}),
    "noto-black": (U + "noto/NotoSans-Black.ttf", {}),
    "bookman": (U + "gsfonts/URWBookman-Demi.otf", {}),
    "bookman-it": (U + "gsfonts/URWBookman-DemiItalic.otf", {}),
    "c059": (U + "gsfonts/C059-Bold.otf", {}), "p052": (U + "gsfonts/P052-Bold.otf", {}),
    "nsd-black": (NSD % "Black", {}), "nsd-bold": (NSD % "Bold", {}), "nsd-medium": (NSD % "Medium", {}),
    "nsd-black-it": (NSD % "BlackItalic", {}), "nsd-bold-it": (NSD % "BoldItalic", {}),
    "noto-serif-black": (U + "noto/NotoSerif-Black.ttf", {}),
}
_fonts = {}


def load(key):
    if key not in _fonts:
        path, axes = FONTS[key]
        f = TTFont(path)
        if "fvar" in f:      # pin every axis, so outlines and kerning are this one style's
            f = instancer.instantiateVariableFont(
                f, {a.axisTag: axes.get(a.axisTag, a.defaultValue) for a in f["fvar"].axes})
        _fonts[key] = (f, f.getGlyphSet(), 1000.0 / f["head"].unitsPerEm)
    return _fonts[key]


def glyph(key, ch):
    """Contours of one character in 1000-per-em units, and its advance."""
    f, gs, k = load(key)
    name = f.getBestCmap()[ord(ch)]
    rec = DecomposingRecordingPen(gs)
    gs[name].draw(rec)
    cs, cur = [], []
    for op in xf(rec.value, Transform(k, 0, 0, k, 0, 0)):
        cur.append(op)
        if op[0] in ("closePath", "endPath"):
            cs.append(cur)
            cur = []
    return cs, gs[name].width * k


def kern(key, a, b):
    """The font's own kerning for a pair of characters, in 1000-per-em units."""
    f, _, k = load(key)
    if "GPOS" not in f or not f["GPOS"].table.FeatureList or not f["GPOS"].table.LookupList:
        return 0
    t, cmap = f["GPOS"].table, f.getBestCmap()
    a, b = cmap[ord(a)], cmap[ord(b)]
    total = 0
    for i in sorted({i for fr in t.FeatureList.FeatureRecord if fr.FeatureTag == "kern"
                     for i in fr.Feature.LookupListIndex}):
        for st in t.LookupList.Lookup[i].SubTable:
            st = getattr(st, "ExtSubTable", st)
            if type(st).__name__ != "PairPos" or a not in st.Coverage.glyphs:
                continue
            if st.Format == 1:
                hit = [r.Value1 for r in st.PairSet[st.Coverage.glyphs.index(a)].PairValueRecord
                       if r.SecondGlyph == b]
                if not hit:
                    continue
                v = hit[0]
            else:
                v = st.Class1Record[st.ClassDef1.classDefs.get(a, 0)].Class2Record[
                    st.ClassDef2.classDefs.get(b, 0)].Value1
            total += (getattr(v, "XAdvance", 0) or 0) if v else 0
            break
    return total * k


def flat(contours):
    return [op for c in contours for op in c]


# ── The word from a font ─────────────────────────────────────────────────────
def wordmark(font="gab-xbold", dot="tri", vgap=None, track=0, layout="font", slant=0, size=1.0, **_):
    """Shapes in layout space (y up), where the dot goes, and the baseline-to-cap band."""
    F, Fadv = glyph(font, "F")
    I, Iadv = glyph(font, "i")
    N, _n = glyph(font, "N")
    I = sorted(I, key=lambda c: bounds(c)[1])
    dx0, dy0, dx1, dy1 = bounds(I[-1])
    stem = flat(I[:-1])
    d, x_top, cap = dx1 - dx0, bounds(stem)[3], bounds(flat(F))[3]

    D = DOTS[dot]
    bx0, by0, bx1, by1 = D["box"]
    mw = d * D["k"] * size
    s = mw / (bx1 - bx0)
    mh = (by1 - by0) * s
    g = (dy0 - x_top) if vgap is None else vgap * d
    squash = 1.0
    if layout == "level":      # dot's top on the cap line, stem shortened to keep the gap
        g = max(g, 0.26 * d)
        bottom = cap + D["over"] * mh - mh
        squash = (bottom - g) / x_top
    else:                      # where the font puts its own dot
        bottom = dy0 + ((dy1 - dy0 - mh) / 2 if dot == "round" else 0)
    dcx = (dx0 + dx1) / 2
    dot_at = lambda x: Transform(s, 0, 0, -s, x + dcx - mw / 2 - bx0 * s, bottom + mh + by0 * s)

    xi = Fadv + kern(font, "F", "i") + track
    xi += push([(flat(F), ID)], [(D["paths"][0], dot_at(xi))], 0.2 * d)
    xn = xi + Iadv + kern(font, "i", "N") + track
    xn += push([(D["paths"][0], dot_at(xi))], [(flat(N), Transform(1, 0, 0, 1, xn, 0))], 0.2 * d)

    sk = math.tan(math.radians(slant))
    skew = Transform(1, 0, sk, 1, 0, 0)
    shapes = [(flat(F), skew), (stem, skew.transform(Transform(1, 0, 0, squash, xi, 0))),
              (flat(N), skew.transform(Transform(1, 0, 0, 1, xn, 0)))]
    return shapes, dot_at(xi + (bottom + mh / 2) * sk), (0, cap)


def F_poly(t, H, w, mid, wmid):
    m0, m1 = H * mid - t / 2, H * mid + t / 2
    return poly((0, 0), (0, H), (w, H), (w, H - t), (t, H - t), (t, m1), (wmid, m1), (wmid, m0), (t, m0), (t, 0))


def N_poly(x, w, H, t, dg, left=None):
    """An N whose left stem may stop short, at `left`."""
    h = H if left is None else left
    run = w - dg                                 # how far the diagonal travels
    return poly((x, 0), (x, h), (x + dg, h), (x + w - t, h * t / run), (x + w - t, H), (x + w, H), (x + w, 0),
                (x + run, 0), (x + t, h * (1 - t / run)), (x + t, 0))


# ── The word drawn from bars (sibling of sympHH's four bars) ─────────────────
def bars(t=1.0, H=5.0, X=3.55, wF=2.6, wN=3.3, dot="tri", vgap=0.34, fgap=0.5, ngap=0.6, r=0,
         layout="font", mid=0.53, midlen=0.78, stencil=0, diag=1.18, size=1.0, **_):
    """F, i and N from bars of one thickness t. Layout space, y up."""
    D = DOTS[dot]
    bx0, by0, bx1, by1 = D["box"]
    mw = D["k"] * 1.08 * t * size
    s = mw / (bx1 - bx0)
    mh = (by1 - by0) * s
    arm = (1 + stencil) * t if stencil else 0
    if r or stencil:
        a = arm or t / 2
        shapes = [(rect(0, 0, t, H, r), ID), (rect(a, H - t, wF, H, r), ID),
                  (rect(a, H * mid - t / 2, wF * midlen + arm * (1 - midlen), H * mid + t / 2, r), ID)]
    else:
        shapes = [(F_poly(t, H, wF, mid, wF * midlen), ID)]
    bottom = H + D["over"] * mh - mh if layout == "level" else X + vgap * t
    dot_at = lambda x: Transform(s, 0, 0, -s, x + t / 2 - mw / 2 - bx0 * s, bottom + mh + by0 * s)
    xi = wF + fgap * t
    xi += push(shapes, [(D["paths"][0], dot_at(xi))], 0.3 * t)
    shapes.append((rect(xi, 0, xi + t, bottom - vgap * t, r), ID))
    xn = xi + (1 + ngap) * t
    xn += push([(D["paths"][0], dot_at(xi))], [(rect(xn, 0, xn + t, H), ID)], 0.3 * t)
    dg = t * diag
    if r:
        shapes += [(rect(xn, 0, xn + t, H, r), ID), (rect(xn + wN - t, 0, xn + wN, H, r), ID),
                   (poly((xn + r, H), (xn + dg, H), (xn + wN - r, 0), (xn + wN - dg, 0)), ID)]
    else:
        shapes.append((N_poly(xn, wN, H, t, dg), ID))
    return shapes, dot_at(xi), (0, H)


# ── Joined letters ───────────────────────────────────────────────────────────
def joined(how="leg", t=1.0, H=5.0, wF=2.5, wN=3.5, dot="tri", vgap=0.34, gap=0.5, mid=0.53, midlen=0.78,
           diag=1.2, size=1.0, **_):
    """leg: the N's left stem is the i · beam: F's arm runs on into the N, the dot under it ·
    bridge: F's middle arm runs into the i."""
    D = DOTS[dot]
    bx0, by0, bx1, by1 = D["box"]
    mw = D["k"] * 1.08 * t * size
    s = mw / (bx1 - bx0)
    mh = (by1 - by0) * s
    dg = t * diag
    bottom = H + D["over"] * mh - mh
    if how == "beam":
        bottom = H - t - vgap * t - mh
    top_i = bottom - vgap * t
    dot_at = lambda x: Transform(s, 0, 0, -s, x + t / 2 - mw / 2 - bx0 * s, bottom + mh + by0 * s)
    m0, m1 = H * mid - t / 2, H * mid + t / 2
    if how == "leg":
        shapes = [(F_poly(t, H, wF, mid, wF * midlen), ID)]
        xi = wF + gap * t
        xi += push(shapes, [(D["paths"][0], dot_at(xi))], 0.3 * t)
        shapes.append((N_poly(xi, wN, H, t, dg, left=top_i), ID))
    elif how == "beam":
        side = (mw - t) / 2 + 0.34 * t           # clear space either side of the dot
        xi = wF * midlen + max(side, gap * t)
        xn = xi + t + max(side, gap * t)
        run = wN - dg
        shapes = [(poly((0, 0), (0, H), (xn + dg, H), (xn + wN - t, H * t / run), (xn + wN - t, H), (xn + wN, H),
                        (xn + wN, 0), (xn + run, 0), (xn + t, H * (1 - t / run)), (xn + t, 0), (xn, 0),
                        (xn, H - t), (t, H - t), (t, m1), (wF * midlen, m1), (wF * midlen, m0), (t, m0), (t, 0)), ID),
                  (rect(xi, 0, xi + t, top_i), ID)]
    else:
        probe = [(F_poly(t, H, wF, mid, wF * midlen), ID)]
        xi = wF + gap * t
        xi += push(probe, [(D["paths"][0], dot_at(xi))], 0.3 * t)
        top_i = m1
        shapes = [(poly((0, 0), (0, H), (wF, H), (wF, H - t), (t, H - t), (t, m1), (xi + t, m1), (xi + t, 0), (xi, 0),
                        (xi, m0), (t, m0), (t, 0)), ID)]
        xn = xi + (1.6 if gap >= 0.5 else 1.45) * t
        xn += push([(D["paths"][0], dot_at(xi))], [(rect(xn, 0, xn + t, H), ID)], 0.3 * t)
        shapes.append((N_poly(xn, wN, H, t, dg), ID))
    return shapes, dot_at(xi), (0, H)


# ── Colour ───────────────────────────────────────────────────────────────────
#   "jf" = Jellyfin's purple→blue gradient, "jfw" = the same across the whole word.
DARK, LIGHT = "#16171B", "#EFEDE7"


def P(tile, ink, dot, card=DARK):
    return dict(tile=tile, ink=ink, dot=dot, card=card)


PAL = {
    "night": P("#111317", "#FAF9F6", "jf"), "black": P("#000000", "#FFFFFF", "jf"),
    "navy": P("#000B25", "#FFFFFF", "jf"), "plum": P("#1C1128", "#F6F0FB", "jf"),
    "paper": P("#F3F0EA", "#15161B", "jf"), "white": P("#FFFFFF", "#0B0C10", "jf"),
    "jelly": P("jf", "#FFFFFF", "#FFFFFF"), "jellyink": P("jf", "#0B0C1E", "#FFFFFF"),
    "jellydark": P("jf", "#FFFFFF", "#0B0C1E"), "violet": P("#7A3FB0", "#FFFFFF", "#7FE0FF"),
    "blue": P("#0A84C6", "#FFFFFF", "#1B1026"), "mono": P("#111317", "#FAF9F6", "#FAF9F6"),
    "allgrad": P("#111317", "jfw", "jfw"), "allgrad-paper": P("#F3F0EA", "jfw", "jfw"),
    "bluedot": P("#111317", "#FAF9F6", JF_BLUE), "purpledot": P("#111317", "#FAF9F6", JF_PURPLE),
    "bare-dark": P(None, "#FAF9F6", "jf"), "bare-light": P(None, "#15161B", "jf", LIGHT),
    "bare-grad": P(None, "jfw", "jfw"), "bare-grad-light": P(None, "jfw", "jfw", LIGHT),
    "bare-violet": P(None, "#8E4EC6", "#8E4EC6"), "bare-blue": P(None, "#00A4DC", "#00A4DC"),
    "bare-purple": P(None, "#AA5CC3", "jf"),
}


def num(v):
    return ("%.2f" % v).rstrip("0").rstrip(".")


def path_d(ops, *transforms):
    sp = SVGPathPen(None, ntos=num)
    play(ops, sp, *transforms)
    return sp.getCommands()


def squircle(n=5.0, steps=72):
    pw = lambda v: 256 + 256 * math.copysign(abs(v) ** (2 / n), v)
    return path_d(smooth([(pw(math.cos(2 * math.pi * i / steps)), pw(math.sin(2 * math.pi * i / steps)))
                          for i in range(steps)]))


TILES = {"sq": '<path d="%s"' % squircle(), "soft": '<path d="%s"' % squircle(3.6),
         "rr": '<rect width="512" height="512" rx="96"', "circle": '<circle cx="256" cy="256" r="256"'}


def render(spec):
    sid, pal = "m" + spec["id"], PAL[spec.get("pal", "night")]
    shapes, mt, band = {"bars": bars, "joined": joined}.get(spec.get("kind"), wordmark)(**spec)
    D = DOTS[spec.get("dot", "tri")]
    box = union([bounds(ops, t) for ops, t in shapes] + [bounds(D["paths"][0], mt)])
    tile = spec.get("tile", "sq") if pal["tile"] else None
    pad = spec.get("pad", 0.19 if tile == "circle" else 0.13 if tile else 0.05)
    avail = SIZE * (1 - 2 * pad)
    s = min(avail / (box[2] - box[0]), avail / (box[3] - box[1])) * spec.get("scale", 1)
    # centred on the letters (baseline to cap line), not on the dot poking above them
    fit = Transform(s, 0, 0, -s, SIZE / 2 - s * (box[0] + box[2]) / 2, SIZE / 2 + s * (band[0] + band[1]) / 2)
    if spec.get("stand"):      # letters rise out of the tile's bottom edge
        fit = Transform(s, 0, 0, -s, fit.dx, SIZE + 4)
    defs, body, paints = [], [], {}

    def paint(key):
        ends = {"jf": lambda: [fit.transformPoint(mt.transformPoint(p)) for p in MARK_GRAD],
                "jfw": lambda: [fit.transformPoint((box[0], box[3])), fit.transformPoint((box[2], box[1]))],
                "jft": lambda: [(0, 0), (SIZE, SIZE)]}
        if key not in ends:
            return key
        if key not in paints:
            (x1, y1), (x2, y2) = ends[key]()
            paints[key] = "url(#%s-%s)" % (sid, key)
            defs.append('<linearGradient id="%s-%s" gradientUnits="userSpaceOnUse" x1="%s" y1="%s" x2="%s" y2="%s">'
                        '<stop stop-color="%s"/><stop offset="1" stop-color="%s"/></linearGradient>'
                        % (sid, key, num(x1), num(y1), num(x2), num(y2), JF_PURPLE, JF_BLUE))
        return paints[key]

    clip = ""
    if tile:
        body.append(TILES[tile] + ' fill="%s"/>' % paint("jft" if pal["tile"] == "jf" else pal["tile"]))
        if spec.get("stand"):
            defs.append('<clipPath id="%s-c">%s/></clipPath>' % (sid, TILES[tile]))
            clip = ' clip-path="url(#%s-c)"' % sid
    body.append('<g fill="%s"%s>%s</g>' % (
        paint(pal["ink"]), clip, "".join('<path d="%s"/>' % path_d(o, t, fit) for o, t in shapes)))
    body.append('<g fill="%s" fill-rule="evenodd"%s>%s</g>' % (
        paint(pal["dot"]), clip, "".join('<path d="%s"/>' % path_d(o, mt, fit) for o in D["paths"])))
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">%s%s</svg>'
            % ("<defs>%s</defs>" % "".join(defs) if defs else "", "".join(body)))


# ── The batch ────────────────────────────────────────────────────────────────
GROUPS = []


def group(title, note, items):
    GROUPS.append((title, note, items))


def m(label, **kw):
    return dict(kw, label=label)


DOT_NAMES = [("Round, in Jellyfin's colours", "round"), ("Round, leaning towards the mark", "soft"),
             ("Halfway to the mark", "softer"), ("The mark's outline, filled", "tri"),
             ("Outline with a small eye", "eye"), ("Soft outline with an eye", "softeye"),
             ("Outline as a ring", "ring"), ("The whole mark, dot-sized", "logo"),
             ("Round, the mark cut out", "disc")]
group("The dot", "One typeface, nine dots, each about the size of the typeface's own dot and sitting where that dot sits.",
      [m(n, dot=d) for n, d in DOT_NAMES] + [
          m("Filled outline, a little smaller", dot="tri", size=0.88),
          m("Filled outline, a little larger", dot="tri", size=1.15),
          m("Whole mark, a little larger", dot="logo", size=1.15)])

group("Dot level with the capitals", "The i's stem is shortened so the dot's top meets the top of F and N. The word becomes one even band.",
      [m(n, dot=d, layout="level") for n, d in DOT_NAMES])

group("Typefaces", "FiN in each, with its own kerning. The dot is the mark's filled outline throughout.", [
    m(name, font=key) for name, key in [
        ("Gabarito Black", "gab-black"), ("Gabarito Bold", "gab-bold"), ("Gabarito SemiBold", "gab-semi"),
        ("Rubik Black", "rubik-black"), ("Rubik Bold", "rubik-bold"), ("Geist Black", "geist-black"),
        ("Geist Bold", "geist-bold"), ("Inter Display Bold", "inter-bold"), ("Google Sans Flex", "gsf"),
        ("Google Sans Flex, rounded", "gsf-round"), ("Google Sans Flex Bold", "gsf-700"),
        ("Archivo SemiExpanded", "archivo-sx"), ("Archivo Bold", "archivo-bold"), ("Montserrat Bold", "mont-bold"),
        ("Space Grotesk Bold", "space-bold"), ("URW Gothic Demi", "gothic-demi"), ("Readex Pro Bold", "readex"),
        ("Adwaita Sans Black", "adwaita-black"), ("Noto Sans Black", "noto-black"), ("Oxanium ExtraBold", "oxanium"),
        ("Roboto Flex Black", "rflex"), ("Roboto Flex, wide", "rflex-wide"), ("Roboto Flex, condensed", "rflex-cond"),
        ("Roboto Flex, extra condensed", "rflex-xcond"), ("Nimbus Sans Narrow Bold", "nimbus-narrow"),
        ("Noto Serif Display Black", "nsd-black"), ("Noto Serif Display Bold", "nsd-bold"),
        ("Noto Serif Display Medium", "nsd-medium"), ("Noto Serif Display Black Italic", "nsd-black-it"),
        ("Noto Serif Display Bold Italic", "nsd-bold-it"), ("Noto Serif Black", "noto-serif-black"),
        ("Bookman Demi", "bookman"), ("Bookman Demi Italic", "bookman-it"),
        ("Century Schoolbook Bold", "c059"), ("Palatino Bold", "p052")]])

group("Typefaces, dot level with the capitals", "The same idea in the faces where it sits best.", [
    m(name, font=key, layout="level", dot=dot) for name, key, dot in [
        ("Gabarito Black", "gab-black", "tri"), ("Gabarito Bold", "gab-bold", "tri"),
        ("Rubik Black", "rubik-black", "tri"), ("Geist Black", "geist-black", "eye"),
        ("Google Sans Flex, rounded", "gsf-round", "soft"), ("Archivo SemiExpanded", "archivo-sx", "tri"),
        ("Space Grotesk Bold", "space-bold", "eye"), ("URW Gothic Demi", "gothic-demi", "tri"),
        ("Roboto Flex, condensed", "rflex-cond", "tri"), ("Roboto Flex, extra condensed", "rflex-xcond", "tri"),
        ("Nimbus Sans Narrow Bold", "nimbus-narrow", "tri"), ("Noto Serif Display Black", "nsd-black", "tri")]])

group("Colour and tile", "One wordmark in different colours, with and without a tile behind it.", [
    m(name, pal=pal, layout="level", **kw) for name, pal, kw in [
        ("Night", "night", {}), ("Black", "black", {}), ("Jellyfin navy", "navy", {}), ("Plum", "plum", {}),
        ("Paper", "paper", {}), ("White", "white", {}), ("Jellyfin gradient tile", "jelly", {}),
        ("Gradient tile, dark letters", "jellyink", {}), ("Gradient tile, dark dot", "jellydark", {}),
        ("Violet tile", "violet", {}), ("Blue tile", "blue", {}), ("All one white", "mono", {}),
        ("Gradient across the word", "allgrad", {}), ("Gradient across the word, on paper", "allgrad-paper", {}),
        ("Flat blue dot", "bluedot", {}), ("Flat purple dot", "purpledot", {}),
        ("Circle", "night", dict(tile="circle")), ("Softer squircle", "night", dict(tile="soft")),
        ("No tile, white", "bare-dark", {}), ("No tile, ink", "bare-light", {}),
        ("No tile, gradient", "bare-grad", {}), ("No tile, gradient on light", "bare-grad-light", {}),
        ("No tile, one flat violet", "bare-violet", {}), ("No tile, purple letters", "bare-purple", {})]])

group("Drawn from bars", "Not a typeface: F, i and N built from bars of one thickness, the way sympHH's icon is four bars.", [
    m("Plain", kind="bars"),
    m("Dot level with the capitals", kind="bars", layout="level"),
    m("Round dot", kind="bars", dot="round"),
    m("Eye dot, level", kind="bars", dot="eye", layout="level"),
    m("Heavy", kind="bars", t=1.35, wF=3.1, wN=3.9, ngap=0.45),
    m("Heavy, level", kind="bars", t=1.35, wF=3.1, wN=3.9, ngap=0.45, layout="level"),
    m("Light", kind="bars", t=0.72, wF=2.4, wN=3.0),
    m("Soft corners", kind="bars", r=0.22, dot="soft"),
    m("Stencil F", kind="bars", stencil=0.34, wF=3.0, layout="level"),
    m("Tall and narrow", kind="bars", H=6.6, X=4.7, wF=2.2, wN=2.8),
    m("Tall and narrow, level", kind="bars", H=6.6, wF=2.2, wN=2.8, layout="level"),
    m("Tall, heavy, level", kind="bars", t=1.3, H=7.4, wF=2.8, wN=3.6, ngap=0.4, fgap=0.4, layout="level"),
    m("sympHH's way: flat violet, no tile", kind="bars", pal="bare-violet", layout="level"),
    m("sympHH's way: flat blue, no tile", kind="bars", pal="bare-blue"),
    m("No tile, gradient", kind="bars", pal="bare-grad", layout="level"),
    m("Gradient tile", kind="bars", pal="jelly", layout="level")])

HV = dict(kind="joined", t=1.3, wF=2.8, wN=4.0, gap=0.4)
TL = dict(kind="joined", H=6.4, wF=2.3, wN=3.1)
group("Joined letters", "Drawn from bars again, but with the letters sharing parts. Narrower, so the word fills more of the tile.", [
    m("The N's left leg is the i", kind="joined"),
    m("The same, heavy", **HV),
    m("The same, tall", **TL),
    m("The same, with the eye dot", dot="eye", **HV),
    m("The same, round dot", dot="round", **HV),
    m("The same, on paper", pal="paper", **HV),
    m("The same, gradient tile", pal="jelly", **HV),
    m("The same, no tile, gradient", pal="bare-grad", **HV),
    m("One beam over the dot", kind="joined", how="beam", H=5.6),
    m("Beam, heavy", how="beam", **dict(HV, H=6.4)),
    m("Beam, gradient tile", how="beam", pal="jelly", **dict(HV, H=6.4)),
    m("F reaches into the i", kind="joined", how="bridge", mid=0.5),
    m("F reaches into the i, tall", how="bridge", mid=0.52, **TL),
    m("F reaches into the i, paper", kind="joined", how="bridge", mid=0.5, pal="paper", dot="eye")])

group("Further out", "Standing on the edge, slanted, tightened, serif. Less safe, here to show the range.", [
    m("Standing on the tile's edge", kind="bars", t=1.2, H=7.0, wF=2.8, wN=3.6, ngap=0.42, fgap=0.42, layout="level",
      stand=True, pad=0.12),
    m("Standing, gradient tile", kind="bars", t=1.2, H=7.0, wF=2.8, wN=3.6, ngap=0.42, fgap=0.42, layout="level",
      stand=True, pad=0.12, pal="jelly"),
    m("Slanted", font="gab-black", layout="level", slant=9),
    m("Slanted, condensed", font="rflex-cond", layout="level", slant=9),
    m("Tight", font="gab-black", layout="level", track=-22),
    m("Extra condensed, gradient tile", font="rflex-xcond", layout="level", pal="jelly"),
    m("Extra condensed on paper", font="rflex-xcond", pal="paper", dot="eye"),
    m("Display serif on paper", font="nsd-black", pal="paper"),
    m("Display serif on plum, whole mark", font="nsd-bold", pal="plum", dot="logo"),
    m("Display serif italic, gradient tile", font="nsd-black-it", pal="jelly"),
    m("Bookman on paper", font="bookman", pal="paper", dot="soft"),
    m("Avant Garde, gradient across", font="gothic-demi", layout="level", pal="allgrad"),
    m("Rounded on violet", font="gsf-round", layout="level", pal="violet", dot="soft"),
    m("Geist on navy, whole mark", font="geist-black", pal="navy", dot="logo")])


PAGE = """<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>esseFiN icon mockups</title>
<style>
:root{color-scheme:dark}
body{margin:0;background:#0d0e11;color:#e8e6e1;font:15px/1.5 Rubik,system-ui,sans-serif}
main{max-width:1240px;margin:0 auto;padding:40px 28px 80px}
h1{font:600 30px/1.2 Gabarito,Rubik,system-ui,sans-serif;margin:0 0 6px}
h2{font:600 21px/1.2 Gabarito,Rubik,system-ui,sans-serif;margin:56px 0 4px}
p{margin:0 0 18px;color:#a3a09a;max-width:68ch}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(210px,1fr));gap:14px}
figure{margin:0;border-radius:14px;padding:18px 16px 12px;display:flex;flex-direction:column;align-items:center;gap:14px}
figure svg{display:block}
.sizes{display:flex;align-items:flex-end;gap:14px;height:64px}
figcaption{align-self:stretch;display:flex;gap:8px;font-size:13px;line-height:1.35}
figcaption b{font:600 13px/1.35 ui-monospace,monospace;opacity:.6}
.dark{background:#1d1f25;color:#d9d7d2}.light{background:#efede7;color:#2a2a2e}
</style>
<svg width="0" height="0" style="position:absolute" aria-hidden="true">%(symbols)s</svg>
<main>
<h1>esseFiN icon mockups</h1>
<p>%(count)d ways of setting FiN with a Jellyfin-style dot on the i. Each one is shown large, then at 64, 32 and 16 pixels. Pick by number.</p>
%(groups)s
</main></html>
"""


def main():
    os.makedirs(OUT, exist_ok=True)
    for f in os.listdir(OUT):
        if f.endswith(".svg"):
            os.remove(os.path.join(OUT, f))
    n, symbols, sections = 0, [], []
    for title, note, items in GROUPS:
        cards = []
        for spec in items:
            n += 1
            spec["id"] = "%03d" % n
            svg = render(spec)
            slug = re.sub(r"[^a-z0-9]+", "-", spec["label"].lower()).strip("-")
            with open(os.path.join(OUT, "%s-%s.svg" % (spec["id"], slug)), "w") as fh:
                fh.write(svg + "\n")
            symbols.append('<symbol id="s%s" viewBox="0 0 512 512">%s</symbol>'
                           % (spec["id"], svg[svg.index(">") + 1:-len("</svg>")]))
            use = '<use href="#s%s"/>' % spec["id"]
            cards.append(
                '<figure class="%s"><svg width="168" height="168" role="img" aria-label="Mockup %s">%s</svg>'
                '<div class="sizes">%s</div><figcaption><b>%s</b><span>%s</span></figcaption></figure>'
                % ("light" if PAL[spec.get("pal", "night")]["card"] == LIGHT else "dark", spec["id"], use,
                   "".join('<svg width="%d" height="%d" aria-hidden="true">%s</svg>' % (z, z, use) for z in (64, 32, 16)),
                   spec["id"], html.escape(spec["label"])))
        sections.append('<h2>%s</h2><p>%s</p><div class="grid">%s</div>'
                        % (html.escape(title), html.escape(note), "".join(cards)))
        print("%3d  %s" % (n, title))
    with open(os.path.join(HERE, "gallery.html"), "w") as fh:
        fh.write(PAGE % dict(symbols="".join(symbols), count=n, groups="".join(sections)))


if __name__ == "__main__":
    main()
