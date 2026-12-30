#!/usr/bin/env python3
"""Icon trial (throwaway): one mockup sheet of the picked icons, as picks.png.

Run `python3 sheet.py [work folder]`. Needs rsvg-convert and google-chrome-stable.
Small sizes are drawn at their true pixel size, so view the sheet at 100 % to judge them.
"""
import base64
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

import make

HERE = os.path.dirname(os.path.abspath(__file__))
WORK = sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp()
W, H = 2400, 3600       # taller than needed, the spare part is trimmed off
SMALL = (64, 48, 32, 24, 16)

# number, name, one line, and for the serifs a sturdier cut used from 32 px down
PICKS = [
    (110, "Shared leg, heavy", "The N’s left leg is the i.", None),
    (111, "Shared leg, tall", "The same, drawn to fill the tile.", None),
    (113, "Shared leg, round dot", "A plain dot, only the colours are Jellyfin’s.", None),
    (122, "F reaches into the i", "One stroke from F to i, a dot with an eye.", None),
    (130, "Display serif on paper", "Fine lines, a filled dot.", dict(font="noto-serif-black", pal="paper", dot="tri")),
    (131, "Display serif on plum", "Fine lines, the whole mark as the dot.",
     dict(font="noto-serif-black", pal="plum", dot="eye")),
]
make.PAL["mono-dark"] = make.P(None, "#FFFFFF", "#FFFFFF")
make.PAL["mono-light"] = make.P(None, "#15161B", "#15161B")
SPECS = [s for _, _, items in make.GROUPS for s in items]


def svg(n, tag, **kw):
    return make.render(dict(SPECS[n - 1], id="%d%s" % (n, tag), **kw))


def png(job):
    text, px = job
    raw = subprocess.run(["rsvg-convert", "-w", str(px), "-h", str(px)], input=text.encode(),
                         capture_output=True, check=True).stdout
    return '<img width="%d" height="%d" src="data:image/png;base64,%s" alt="">' % (px, px, base64.b64encode(raw).decode())


def strip(text):
    with ThreadPoolExecutor(5) as pool:
        return "".join(pool.map(png, [(text, px) for px in SMALL]))


def sized(text, px):
    return text.replace("<svg ", '<svg width="%d" height="%d" ' % (px, px), 1)


tag = iter(range(10 ** 6))


def board(n, name, line, cut):
    at = lambda px, **kw: sized(svg(n, "x%d" % next(tag), **kw), px)
    other = lambda c: '<i style="background:%s"></i>' % c
    bare = lambda pal: at(88 if n == 111 else 124, pal=pal)      # 111 is as tall as its tile
    small = svg(n, "s")
    rows = '<div class="sizes"><div class="on-dark">%s</div><div class="on-light">%s</div></div>' % ((strip(small),) * 2)
    if cut:
        c = make.render(dict(cut, id="%dc" % n))
        rows += ('<p class="cap">The same with a sturdier small-size cut</p>'
                 '<div class="sizes"><div class="on-dark">%s</div><div class="on-light">%s</div></div>' % ((strip(c),) * 2))
    return f"""<section>
<header><b>{n}</b><div><h2>{name}</h2><p>{line}</p></div></header>
<div class="top">
 <div class="hero">{at(372)}</div>
 <div class="use">
  <div class="win"><div class="bar">{at(44)}<span>esseFiN</span><em>Search</em></div>
   <div class="body"><div class="rail"><u class="sel"></u><u></u><u></u></div>
    <div class="panel"><div class="back"></div><div class="cards"><q></q><q></q><q></q><q></q></div></div></div></div>
  <div class="dock"><div>{other('#5b6b7a')}{other('#8a6a4f')}{at(84)}{other('#4f6b58')}{other('#d7d3ca')}</div></div>
 </div>
</div>
<div class="row">
 <div class="launch"><div class="hit">{at(68)}<div><strong>esseFiN</strong><span>Films, shows and music from Jellyfin</span></div></div>
  <div class="miss">{other('#5b6b7a')}<div><strong>Files</strong><span>Browse your folders</span></div></div></div>
 <div class="bare"><div class="on-dark">{bare('bare-dark')}</div><div class="on-light">{bare('bare-light')}</div>
  <div class="on-dark">{bare('mono-dark')}</div><div class="on-light">{bare('mono-light')}</div></div>
</div>
<p class="cap">64, 48, 32, 24 and 16 pixels, true size</p>
{rows}
</section>"""


CSS = """
*{box-sizing:border-box;margin:0}
body{width:%dpx;background:#0c0d10;color:#ebe8e2;font:400 22px/1.4 Rubik,sans-serif;padding:52px}
main{display:grid;grid-template-columns:1fr 1fr;gap:36px}
section{background:#17181d;border-radius:36px;padding:32px;display:flex;flex-direction:column;gap:18px}
header{display:flex;align-items:center;gap:24px}
header b{font:700 60px/1 Gabarito;letter-spacing:-.01em}
h2{font:600 30px/1.15 Gabarito}header p{color:#a5a199}
svg,img{display:block;flex:none}
.top{display:grid;grid-template-columns:440px 1fr;gap:18px}
.hero{background:#2b2d35;border-radius:24px;display:grid;place-items:center}
.use{display:flex;flex-direction:column;gap:18px}
.win{background:#1c1722;border-radius:20px;overflow:hidden;height:300px}
.bar{display:flex;align-items:center;gap:14px;height:68px;padding:0 18px;font:600 25px/1 Gabarito;color:#eadff2}
.bar em{margin-left:auto;font:400 18px/44px Rubik;color:#a596b0;background:#2c2435;height:44px;width:270px;border-radius:22px;padding:0 20px}
.body{display:flex;height:232px}
.rail{width:80px;display:flex;flex-direction:column;align-items:center;gap:18px;padding-top:12px}
.rail u{width:52px;height:30px;border-radius:15px;background:#2c2435}.rail .sel{background:#d9b9f0}
.panel{flex:1;background:#261f2e;border-radius:22px 0 0 0;padding:16px}
.back{height:98px;border-radius:16px;background:#4a3a5c}
.cards{display:grid;grid-template-columns:repeat(4,1fr);gap:12px;margin-top:14px}
.cards q{height:110px;border-radius:14px;background:#3a2f48;quotes:none}
.dock{height:136px;border-radius:20px;background:linear-gradient(100deg,#31506a,#7a6d86 60%%,#b98f7c);display:grid;place-items:center}
.dock>div{display:flex;align-items:center;gap:14px;background:#14161bcc;border-radius:26px;padding:12px 16px}
.dock i,.miss i{width:84px;height:84px;border-radius:21px;display:block;flex:none}
.row{display:grid;grid-template-columns:440px 1fr;gap:18px}
.launch{background:#24262d;border-radius:20px;padding:12px;display:flex;flex-direction:column;gap:6px}
.hit,.miss{display:flex;align-items:center;gap:16px;padding:9px;border-radius:14px}.hit{background:#363945}
.miss i{width:68px;height:68px;border-radius:17px}
.launch strong{display:block;font:500 22px/1.3 Rubik}.launch span{display:block;font-size:16.5px;color:#aaa79f;white-space:nowrap}
.bare{display:grid;grid-template:1fr 1fr/1fr 1fr;border-radius:20px;overflow:hidden}
.bare>div{display:grid;place-items:center;overflow:hidden;height:101px}.bare svg{margin:-20px 0}
.sizes{display:grid;grid-template-columns:1fr 1fr;border-radius:20px;overflow:hidden}
.sizes>div{display:flex;align-items:center;justify-content:center;gap:30px;height:96px}
.on-dark{background:#22242b}.on-light{background:#d3d7dd}
.cap{color:#a5a199;font-size:19px;margin-bottom:-8px}
""" % W


def main():
    os.makedirs(WORK, exist_ok=True)
    page = os.path.join(WORK, "picks.html")
    with open(page, "w") as fh:
        fh.write('<!doctype html><html lang="en"><meta charset="utf-8"><style>%s</style><main>%s</main></html>'
                 % (CSS, "".join(board(*p) for p in PICKS)))
    out = os.path.join(HERE, "picks.png")
    subprocess.run(["google-chrome-stable", "--headless=new", "--hide-scrollbars", "--force-device-scale-factor=1",
                    "--user-data-dir=" + os.path.join(WORK, "chrome"), "--window-size=%d,%d" % (W, H),
                    "--screenshot=" + out, "file://" + page], check=True, capture_output=True, timeout=60)
    subprocess.run(["magick", out, "-gravity", "north", "-background", "#0c0d10", "-trim", "+repage",
                    "-bordercolor", "#0c0d10", "-border", "52", "-strip", out], check=True)
    print(out)


if __name__ == "__main__":
    main()
