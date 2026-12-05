import math,re
tok=open('/home/claude/build/locus/web/src/tokens.css').read()
raw=tok[tok.index(':root {'):tok.index('\n@theme inline {')]
S=80; W=1056; H=856; cx=W/2; cy=H/2+8
X=lambda x:cx+x*S; Y=lambda y:cy-y*S
def path(f,x0,x1,n=400):
    return "M"+" L".join(f"{X(x0+(x1-x0)*i/n):.1f},{Y(f(x0+(x1-x0)*i/n)):.1f}" for i in range(n+1))
a,b=1.5,2
sine=path(lambda x:a*math.sin(b*x),-6.6,6.6,700)
ghost=path(lambda x:1.0*math.sin(b*x),-6.6,6.6,700)
par=path(lambda x:x*x-2*x-2,-2.2,4.2,200)
grid=""
for i in range(-14,15):
    x=X(i*0.5); cls='gM' if i%2==0 else 'gm'
    grid+=f'<line class="{cls}" x1="{x}" y1="0" x2="{x}" y2="{H}"/>'
for j in range(-11,12):
    y=Y(j*0.5)
    if 0<=y<=H: grid+=f'<line class="{"gM" if j%2==0 else "gm"}" x1="0" y1="{y}" x2="{W}" y2="{y}"/>'
labels=""
for i in range(-6,7):
    if i==0: continue
    labels+=f'<text class="al" x="{X(i)}" y="{Y(0)+16}" text-anchor="middle">{str(i).replace("-","−")}</text>'
for j in range(-5,6):
    if j==0: continue
    labels+=f'<text class="al" x="{X(0)-8}" y="{Y(j)+4}" text-anchor="end">{str(j).replace("-","−")}</text>'
labels+=f'<text class="al" x="{X(0)-8}" y="{Y(0)+16}" text-anchor="end">0</text>'
tx=-1.2; ty=a*math.sin(b*tx)
rx=1+math.sqrt(3)
pois=[(1-math.sqrt(3),0),(rx,0),(1,-3),(0,-2)]
pd="".join(f'<circle class="poi{" hot" if abs(p[0]-rx)<1e-9 and p[1]==0 else ""}" cx="{X(p[0]):.1f}" cy="{Y(p[1]):.1f}" r="{5.5 if abs(p[0]-rx)<1e-9 and p[1]==0 else 4.5}"/>' for p in pois)
px,py=X(rx),Y(0)
svg=f'''<svg id="plane" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" aria-label="Graph plane. 4 visible curves.">
<defs><clipPath id="clip"><rect width="{W}" height="{H}"/></clipPath></defs>
<rect width="{W}" height="{H}" class="cv"/>
<g clip-path="url(#clip)">{grid}
<line class="ax" x1="0" y1="{Y(0)}" x2="{W}" y2="{Y(0)}"/><line class="ax" x1="{X(0)}" y1="0" x2="{X(0)}" y2="{H}"/>
{labels}
<path d="{ghost}" fill="none" stroke="var(--u-curve-1)" stroke-opacity=".22" stroke-width="2" stroke-dasharray="1 5" stroke-linecap="round"/>
<path d="{sine}" fill="none" stroke="var(--u-curve-1)" stroke-width="2.5" stroke-linejoin="round"/>
<circle cx="{X(0)}" cy="{Y(0)}" r="{3*S}" fill="var(--u-curve-2)" fill-opacity="var(--u-ineq-fill)" stroke="none" opacity="0"/>
<circle cx="{X(0)}" cy="{Y(0)}" r="{3*S}" fill="none" stroke="var(--u-curve-2)" stroke-width="2.5"/>
<path d="{par}" fill="none" stroke="var(--u-curve-3)" stroke-width="2.5" stroke-linejoin="round"/>
{pd}
<g class="trace"><line x1="{X(tx)}" y1="0" x2="{X(tx)}" y2="{H}" stroke="var(--u-trace)" stroke-opacity=".25" stroke-dasharray="3 4"/>
<circle cx="{X(tx):.1f}" cy="{Y(ty):.1f}" r="6" fill="var(--u-canvas)" stroke="var(--u-curve-1)" stroke-width="2.5"/></g>
</g></svg>'''
tix,tiy=X(tx),Y(ty)
fmt=lambda v:f"{v:.2f}".replace("-","−")
html=f'''<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Locus Workspace mockup</title>
<style>
@font-face{{font-family:"Hanken Grotesk Variable";src:url(fonts/hanken-grotesk-latin-wght-normal.woff2) format("woff2");font-weight:100 900}}
@font-face{{font-family:"Spline Sans Mono Variable";src:url(fonts/spline-sans-mono-latin-wght-normal.woff2) format("woff2");font-weight:300 700}}
{raw}
*{{box-sizing:border-box;margin:0}}
html,body{{height:100%}}
body{{background:var(--u-bg);color:var(--u-ink);font:13px/20px "Hanken Grotesk Variable",Inter,system-ui,sans-serif;-webkit-font-smoothing:antialiased;overflow:hidden}}
.mono,.num{{font-family:"Spline Sans Mono Variable",ui-monospace,monospace;font-variant-numeric:tabular-nums slashed-zero;letter-spacing:-.01em}}
.app{{display:grid;grid-template-rows:44px 1fr;height:900px;width:1440px}}
.top{{display:flex;align-items:center;gap:12px;padding:0 12px;background:var(--u-surface);border-bottom:1px solid var(--u-line)}}
.logo{{display:flex;align-items:center;gap:8px;font-weight:700;font-size:15px;letter-spacing:-.01em}}
.sep{{width:1px;height:20px;background:var(--u-line)}}
.crumb{{color:var(--u-ink-2)}} .title{{font-weight:600;padding:3px 6px;border-radius:5px}}
.saved{{color:var(--u-ink-3);font-size:12px;display:flex;gap:6px;align-items:center}}
.dot{{width:6px;height:6px;border-radius:50%;background:var(--u-ok)}}
.sp{{flex:1}}
.btn{{height:28px;padding:0 10px;border-radius:6px;border:1px solid var(--u-line-strong);background:var(--u-surface);color:var(--u-ink);font:600 12.5px "Hanken Grotesk Variable",Inter;display:inline-flex;align-items:center;gap:6px}}
.btn.p{{background:var(--u-accent);border-color:var(--u-accent);color:var(--u-ink-inverse)}}
.btn.g{{border-color:transparent;background:transparent;color:var(--u-ink-2)}}
.kbd{{font:500 10.5px "Spline Sans Mono Variable",monospace;border:1px solid var(--u-line-strong);border-bottom-width:2px;border-radius:4px;padding:0 4px;color:var(--u-ink-2);background:var(--u-surface-2)}}
.ava{{width:26px;height:26px;border-radius:50%;background:var(--u-accent-soft);color:var(--u-accent-ink);font-weight:700;font-size:11px;display:grid;place-items:center}}
.main{{display:grid;grid-template-columns:380px 4px 1fr;min-height:0}}
.panel{{background:var(--u-surface);display:flex;flex-direction:column;min-height:0}}
.ph{{display:flex;align-items:center;justify-content:space-between;padding:10px 12px;border-bottom:1px solid var(--u-line);color:var(--u-ink-3);font-size:11px;letter-spacing:.06em;text-transform:uppercase;font-weight:600}}
.rows{{overflow:hidden;flex:1}}
.row{{display:grid;grid-template-columns:44px 1fr 28px;border-bottom:1px solid var(--u-line);padding:8px 8px 8px 0;min-height:56px}}
.row.act{{background:var(--u-surface-2)}}
.sw{{display:grid;place-items:start center;padding-top:3px}}
.sw i{{width:22px;height:22px;border-radius:50%;display:grid;place-items:center;font:600 10.5px "Spline Sans Mono Variable",monospace;color:var(--u-ink-inverse);font-style:normal}}
.sw i.off{{background:transparent!important;border:2px solid var(--u-line-strong);color:var(--u-ink-3)}}
.in{{font:500 14px/22px "Spline Sans Mono Variable",monospace;letter-spacing:-.02em;color:var(--u-ink);min-height:22px}}
.row.act .in:after{{content:"";display:inline-block;width:1.5px;height:16px;background:var(--u-accent);vertical-align:-3px;margin-left:1px}}
.pv{{font:italic 15px/22px "STIX Two Math","Latin Modern Math",Cambria,Georgia,serif;color:var(--u-ink-2);padding-top:1px}}
.pv b{{font-style:normal;font-weight:400}}
.x{{color:var(--u-ink-3);font-size:16px;text-align:center}}
.sl{{display:grid;grid-template-columns:auto 1fr auto;gap:8px;align-items:center;margin-top:6px}}
.sl .mn{{font:500 11px "Spline Sans Mono Variable",monospace;color:var(--u-ink-3)}}
.track{{height:4px;border-radius:2px;background:var(--u-surface-3);position:relative}}
.track u{{position:absolute;left:0;top:0;bottom:0;border-radius:2px;background:var(--u-accent);opacity:.85}}
.track s{{position:absolute;top:-5px;width:14px;height:14px;border-radius:50%;background:var(--u-surface);border:2px solid var(--u-accent);margin-left:-7px;box-shadow:var(--shadow-1)}}
.play{{width:24px;height:24px;border-radius:50%;border:1px solid var(--u-line-strong);display:grid;place-items:center;background:var(--u-surface);color:var(--u-ink-2)}}
.sr{{display:flex;gap:6px;margin-top:4px;font:500 11px "Spline Sans Mono Variable",monospace;color:var(--u-ink-3)}}
.sr span{{border:1px solid var(--u-line);border-radius:4px;padding:0 5px;background:var(--u-surface)}}
.err .in{{text-decoration:underline wavy var(--u-danger);text-decoration-thickness:1.5px;text-underline-offset:4px;text-decoration-skip-ink:none}}
.errmsg{{margin-top:6px;font-size:12px;line-height:17px;color:var(--u-danger);display:grid;gap:2px}}
.errmsg em{{font-style:normal;color:var(--u-ink-2)}}
.add{{padding:10px 12px;display:flex;align-items:center;gap:8px;color:var(--u-ink-3);border-top:1px solid var(--u-line)}}
.handle{{background:var(--u-line);cursor:col-resize}}
.stage{{position:relative;background:var(--u-canvas);overflow:hidden}}
#plane{{display:block}}
.cv{{fill:var(--u-canvas)}} .gm{{stroke:var(--u-grid-minor);stroke-width:1}} .gM{{stroke:var(--u-grid-major);stroke-width:1}}
.ax{{stroke:var(--u-axis);stroke-width:1.5}}
.al{{fill:var(--u-axis-label);paint-order:stroke;stroke:var(--u-canvas);stroke-width:4px;stroke-linejoin:round;font:500 11px "Spline Sans Mono Variable",monospace}}
.poi{{fill:var(--u-poi);stroke:var(--u-canvas);stroke-width:2}} .poi.hot{{fill:var(--u-poi-hover)}}
.zoom{{position:absolute;right:16px;bottom:16px;display:flex;flex-direction:column;border:1px solid var(--u-line-strong);border-radius:8px;background:var(--u-surface);box-shadow:var(--shadow-2);overflow:hidden}}
.zoom button{{width:34px;height:34px;border:0;background:none;color:var(--u-ink);display:grid;place-items:center;border-bottom:1px solid var(--u-line)}}
.zoom button:last-child{{border:0;color:var(--u-accent)}}
.tip{{position:absolute;left:{tix+12:.0f}px;top:{tiy-52:.0f}px;background:var(--u-surface);border:1px solid var(--u-line-strong);border-radius:8px;padding:6px 9px;box-shadow:var(--shadow-2);font-size:12px;line-height:17px}}
.tip .c{{display:flex;gap:6px;align-items:center;color:var(--u-ink-2)}}.tip .c i{{width:8px;height:8px;border-radius:50%;background:var(--u-curve-1)}}
.pop{{position:absolute;left:{px-16-292:.0f}px;top:{py-215:.0f}px;width:292px;background:var(--u-surface);border:1px solid var(--u-line-strong);border-radius:10px;box-shadow:var(--shadow-pop);padding:12px 14px}}
.pop h4{{font-size:13px;font-weight:700;display:flex;justify-content:space-between;align-items:center}}
.pop .big{{font:600 18px/26px "Spline Sans Mono Variable",monospace;margin:2px 0 8px;letter-spacing:-.02em}}
.pop dl{{display:grid;grid-template-columns:auto 1fr;gap:3px 12px;font-size:12px;border-top:1px solid var(--u-line);padding-top:8px}}
.pop dt{{color:var(--u-ink-3)}} .pop dd{{text-align:right;font:500 12px "Spline Sans Mono Variable",monospace;color:var(--u-ink)}}
.pop .act{{display:flex;gap:6px;margin-top:10px}}
.pop:before{{content:"";position:absolute;right:-6px;top:{215-5:.0f}px;width:10px;height:10px;background:var(--u-surface);border-right:1px solid var(--u-line-strong);border-top:1px solid var(--u-line-strong);transform:rotate(45deg)}}
.desc{{position:absolute;left:16px;bottom:16px;max-width:520px;background:color-mix(in srgb,var(--u-surface) 88%,transparent);border:1px solid var(--u-line);border-radius:8px;padding:7px 11px;font-size:12px;color:var(--u-ink-2);display:flex;gap:8px}}
.desc b{{color:var(--u-ink);font-weight:600;white-space:nowrap}}
.chip{{position:absolute;left:16px;top:14px;display:flex;gap:8px;font-size:12px;color:var(--u-ink-3)}}
.chip span{{background:var(--u-surface);border:1px solid var(--u-line);border-radius:999px;padding:1px 9px}}
</style></head><body>
<div class="app">
<header class="top" role="banner">
 <div class="logo"><svg width="24" height="24" viewBox="0 0 24 24" fill="none"><rect x="1" y="1" width="22" height="22" rx="6" fill="var(--u-accent)"/><path d="M12 4v16M4 12h16" stroke="var(--u-ink-inverse)" stroke-opacity=".35" stroke-width="1"/><path d="M4.5 16.5C8 16.5 8.5 7.5 12 7.5s4 9 7.5 9" stroke="var(--u-ink-inverse)" stroke-width="2" stroke-linecap="round"/><circle cx="12" cy="12" r="2.2" fill="var(--u-ink-inverse)"/></svg>Locus</div>
 <span class="sep"></span><span class="crumb">Library /</span><span class="title">Sine family with a circle</span>
 <span class="saved"><span class="dot"></span>Saved just now</span>
 <span class="sp"></span>
 <button class="btn g">Search commands <span class="kbd">Ctrl K</span></button>
 <button class="btn g">Snapshot <span class="kbd">Ctrl S</span></button>
 <button class="btn">History</button><button class="btn p">Share</button>
 <button class="btn g" aria-label="Theme"><svg width="14" height="14" viewBox="0 0 14 14"><circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M7 1.5a5.5 5.5 0 010 11z" fill="currentColor"/></svg></button><span class="ava">MR</span>
</header>
<div class="main">
<aside class="panel" aria-label="Expressions">
 <div class="ph"><span>Expressions · 6</span><span class="num" style="text-transform:none;letter-spacing:0">Enter adds row</span></div>
 <div class="rows">
  <div class="row"><div class="sw"><i style="background:var(--u-ink-3)">1</i></div><div><div class="in">a = 1.5</div><div class="pv"><b>a</b> = 1.5</div>
   <div class="sl"><span class="mn">−5</span><div class="track"><u style="width:65%"></u><s style="left:65%"></s></div><span class="play"><svg width="10" height="10"><path d="M2 1l7 4-7 4z" fill="currentColor"/></svg></span></div>
   <div class="sr"><span>min −5</span><span>step 0.1</span><span>max 5</span></div></div><div class="x">⋯</div></div>
  <div class="row"><div class="sw"><i style="background:var(--u-ink-3)">2</i></div><div><div class="in">b = 2</div><div class="pv"><b>b</b> = 2</div>
   <div class="sl"><span class="mn">−5</span><div class="track"><u style="width:70%"></u><s style="left:70%"></s></div><span class="play"><svg width="10" height="10"><rect x="2" y="1" width="2.2" height="8" fill="currentColor"/><rect x="6" y="1" width="2.2" height="8" fill="currentColor"/></svg></span></div>
   <div class="sr"><span>min −5</span><span>step 0.5</span><span>max 5</span></div></div><div class="x">⋯</div></div>
  <div class="row act"><div class="sw"><i style="background:var(--u-curve-1)">3</i></div><div><div class="in">y = a sin(b x)</div><div class="pv">y = a sin(b x)</div></div><div class="x">⋯</div></div>
  <div class="row"><div class="sw"><i style="background:var(--u-curve-2)">4</i></div><div><div class="in">x^2 + y^2 = 9</div><div class="pv">x<sup style="font-size:10px">2</sup> + y<sup style="font-size:10px">2</sup> = 9</div></div><div class="x">⋯</div></div>
  <div class="row"><div class="sw"><i style="background:var(--u-curve-3)">5</i></div><div><div class="in">y = x^2 - 2x - 2</div><div class="pv">y = x<sup style="font-size:10px">2</sup> − 2x − 2</div></div><div class="x">⋯</div></div>
  <div class="row err"><div class="sw"><i class="off">6</i></div><div><div class="in">y = sin(2x</div>
   <div class="errmsg" role="alert"><span>Missing ")" to close the "(" at column 8.</span><em>Hint: add ")" at the end, or press Tab to apply the fix.</em></div></div><div class="x">⋯</div></div>
 </div>
 <div class="add"><span style="font-size:16px">+</span> Add expression <span class="kbd">Enter</span></div>
</aside>
<div class="handle" role="separator" aria-orientation="vertical" aria-label="Resize expression panel"></div>
<section class="stage" aria-label="Graph canvas">{svg}
 <div class="chip"><span class="num">x −6.6 to 6.6</span><span class="num">y −5.3 to 5.4</span><span>Evaluated in 18 ms</span></div>
 <div class="tip" role="status"><div class="c"><i></i>y = a sin(b x)</div><div class="num"><b style="font-weight:600">({fmt(tx)}, {fmt(ty)})</b></div></div>
 <div class="pop" role="dialog" aria-label="Point of interest: root"><h4>Root <span class="kbd">Esc</span></h4><div class="big">x ≈ 2.7321</div>
  <dl><dt>Curve</dt><dd>y = x² − 2x − 2</dd><dt>Method</dt><dd>Brent</dd><dt>Bracket</dt><dd>[2.5, 3]</dd><dt>Iterations</dt><dd>7</dd><dt>Residual |f(x)|</dt><dd>3.1e−13</dd></dl>
  <div class="act"><button class="btn p">Label point</button><button class="btn">Copy value</button></div></div>
 <div class="desc"><b>Description</b><span>Sine wave, amplitude 1.5, period π. Circle of radius 3 at the origin. Parabola opening up, vertex (1, −3), roots near −0.73 and 2.73.</span></div>
 <div class="zoom"><button aria-label="Zoom in">+</button><button aria-label="Zoom out">−</button><button aria-label="Home view"><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M2 8l6-5 6 5M4 7v6h8V7"/></svg></button></div>
</section></div></div></body></html>'''
open('mockup.html','w').write(html)
