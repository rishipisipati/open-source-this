# generates mockup.html (static; inline SVG scene reads tokens from web/src/tokens.css)
W,H,HZ=1440,900,300
def wid(t): return 60+(440-60)*t
def X(y,u):
    t=(y-HZ)/(H-HZ); return 720+(u-1.5)*wid(t)
def P(pts): return ' '.join(f'{x:.1f},{y:.1f}' for x,y in pts)
def V(n): return f'var(--scene-{n})'
s=[]
a=s.append
a(f'<svg class="scene" viewBox="0 0 {W} {H}" preserveAspectRatio="xMidYMid slice" aria-hidden="true">')
a(f'<defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{V("sky-top")}"/><stop offset="1" stop-color="{V("sky-bottom")}"/></linearGradient>'
  f'<linearGradient id="fog" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{V("fog")}" stop-opacity="0.9"/><stop offset="1" stop-color="{V("fog")}" stop-opacity="0"/></linearGradient></defs>')
a(f'<rect width="{W}" height="{HZ+2}" fill="url(#sky)"/>')
a(f'<polygon points="1050,70 1100,55 1150,70 1165,120 1120,150 1070,140" fill="{V("sun")}"/>')
for cx,cy,sc in [(260,120,1),(640,80,.8),(900,170,.7),(1300,110,1.1)]:
    a(f'<g transform="translate({cx} {cy}) scale({sc})" fill="#fff" opacity=".92"><polygon points="0,30 25,5 60,12 85,-4 120,14 140,32 110,44 20,44"/><polygon points="25,5 60,12 45,30 20,30" fill="#eef8fe"/></g>')
def hills(color,base,pts):
    a(f'<polygon points="0,{HZ+4} {P(pts)} {W},{HZ+4}" fill="{color}"/>')
hills(V('hill-1'),0,[(0,230),(110,200),(240,250),(380,190),(520,240),(660,205),(800,250),(930,185),(1080,235),(1210,195),(1340,240),(1440,210)])
hills(V('hill-2'),0,[(0,262),(150,225),(300,268),(470,222),(620,270),(780,232),(960,272),(1120,228),(1280,270),(1440,236)])
hills(V('hill-3'),0,[(0,285),(180,258),(360,288),(560,262),(760,290),(980,264),(1180,290),(1440,262)])
# ground
a(f'<rect y="{HZ}" width="{W}" height="{H-HZ}" fill="{V("verge")}"/>')
a(f'<polygon points="{W},{HZ} {W},{H} 0,{H} 0,{HZ}" fill="{V("hill-3")}" opacity=".22"/>')
# road edge shoulders + road
a(f'<polygon points="{P([(X(HZ,-.08),HZ),(X(HZ,4.08),HZ),(X(H,4.08),H),(X(H,-.08),H)])}" fill="{V("road-edge")}"/>')
a(f'<polygon points="{P([(X(HZ,0),HZ),(X(HZ,4),HZ),(X(H,4),H),(X(H,0),H)])}" fill="{V("road")}"/>')
# lane tints
cols=['--lane-a','--lane-b','--lane-c','--lane-d']
for i,c in enumerate(cols):
    a(f'<polygon points="{P([(X(HZ,i),HZ),(X(HZ,i+1),HZ),(X(H,i+1),H),(X(H,i),H)])}" fill="var({c})" opacity="{.15 if i==1 else .07}"/>')
# a subtle two-tone facet of the road (flat-shaded stripes)
for k in range(6):
    t0=(k/6)**1.7; t1=((k+.5)/6)**1.7
    if k%2==0:
        y0=HZ+t0*600;y1=HZ+t1*600
        a(f'<polygon points="{P([(X(y0,0),y0),(X(y0,4),y0),(X(y1,4),y1),(X(y1,0),y1)])}" fill="#fff" opacity=".035"/>')
# edge lines + dashes
for u in (.05,3.95):
    a(f'<polygon points="{P([(X(HZ,u-.02),HZ),(X(HZ,u+.02),HZ),(X(H,u+.03),H),(X(H,u-.03),H)])}" fill="{V("lane-line")}"/>')
n=14
for u in (1,2,3):
    for k in range(n):
        t0=(k/n)**2.2; t1=(k/n+.45/n)**2.2
        y0=HZ+t0*600;y1=HZ+t1*600
        a(f'<polygon points="{P([(X(y0,u-.018),y0),(X(y0,u+.018),y0),(X(y1,u+.018),y1),(X(y1,u-.018),y1)])}" fill="{V("lane-line")}"/>')
# pines
def pine(x,y,s):
    a(f'<g transform="translate({x:.1f} {y:.1f}) scale({s:.3f})">'
      f'<polygon points="-5,0 5,0 5,-26 -5,-26" fill="{V("trunk")}"/>'
      f'<polygon points="-34,-22 34,-22 0,-84" fill="{V("pine-shade")}"/><polygon points="0,-84 34,-22 0,-22" fill="{V("pine")}"/>'
      f'<polygon points="-28,-60 28,-60 0,-116" fill="{V("pine-shade")}"/><polygon points="0,-116 28,-60 0,-60" fill="{V("pine")}"/>'
      f'<polygon points="-20,-96 20,-96 0,-144" fill="{V("pine-shade")}"/><polygon points="0,-144 20,-96 0,-96" fill="{V("pine")}"/></g>')
for side in (-1,1):
    for k,t in enumerate([.04,.09,.15,.23,.33,.46,.62,.82]):
        y=HZ+t*600
        for off in ([.55,1.4,2.6] if t>.2 else [.5,1.6]):
            u=-off if side<0 else 4+off
            if k%2==0 and off>2: continue
            xx=X(y,u)
            if -80<xx<W+80: pine(xx,y,.18+t*1.15)
a(f'<rect y="{HZ-30}" width="{W}" height="90" fill="url(#fog)"/>')
# speed-limit sign (left roadside)
def sign(cx,gy,s):
    a(f'<g transform="translate({cx} {gy}) scale({s})"><polygon points="-3,0 3,0 3,-120 -3,-120" fill="#9aa7b5"/>'
      f'<polygon points="-3,0 3,0 3,-120 0,-120" fill="#7f8c9a"/>'
      f'<circle cx="0" cy="-176" r="46" fill="#fff" stroke="#d62e2e" stroke-width="9"/>'
      f'<text x="0" y="-160" text-anchor="middle" font-family="Fredoka Variable, system-ui" font-weight="700" font-size="46" fill="#12202e">70</text></g>')
sign(X(690,-.55),690,1.0)
# gate row
gy=580; 
xs=[X(gy,u) for u in range(5)]; lw=xs[1]-xs[0]; Hh=lw*1.18
top=gy-Hh
opts=[('A','404'),('B','401'),('C','500'),('D','302')]
a(f'<polygon points="{xs[0]-10},{gy} {xs[0]+8},{gy} {xs[0]+8},{top-6} {xs[0]-10},{top-6}" fill="{V("gate-post")}"/>')
a(f'<polygon points="{xs[4]-8},{gy} {xs[4]+10},{gy} {xs[4]+10},{top-6} {xs[4]-8},{top-6}" fill="{V("gate-post")}"/>')
for i in (1,2,3):
    a(f'<polygon points="{xs[i]-4},{gy} {xs[i]+4},{gy} {xs[i]+4},{top+100} {xs[i]-4},{top+100}" fill="{V("gate-post")}" opacity=".9"/>')
a(f'<polygon points="{xs[0]-14},{top-34} {xs[4]+14},{top-34} {xs[4]+10},{top+6} {xs[0]-10},{top+6}" fill="{V("gate-frame")}"/>')
a(f'<polygon points="{xs[0]-14},{top-34} {xs[4]+14},{top-34} {xs[4]+12},{top-22} {xs[0]-12},{top-22}" fill="#fff"/>')
pw=lw-14; ph=lw*.56
for i,(L,t) in enumerate(opts):
    x0=xs[i]+7; y0=top+6
    c=f'var(--lane-{L.lower()})'
    a(f'<g><rect x="{x0}" y="{y0}" width="{pw}" height="{ph}" fill="{c}"/>'
      f'<polygon points="{x0},{y0} {x0+pw},{y0} {x0},{y0+ph}" fill="#fff" opacity=".14"/>'
      f'<polygon points="{x0+pw},{y0+ph} {x0+pw},{y0} {x0+pw*.55},{y0+ph}" fill="#000" opacity=".10"/>'
      f'<rect x="{x0}" y="{y0+ph-6}" width="{pw}" height="6" fill="#000" opacity=".18"/>'
      f'<circle cx="{x0+pw/2}" cy="{y0+ph*.3}" r="21" fill="#fff"/>'
      f'<text x="{x0+pw/2}" y="{y0+ph*.3+9}" text-anchor="middle" font-family="Fredoka Variable, system-ui" font-weight="700" font-size="27" fill="#12202e">{L}</text>'
      f'<text x="{x0+pw/2}" y="{y0+ph*.78}" text-anchor="middle" font-family="Fredoka Variable, system-ui" font-weight="600" font-size="40" fill="var(--lane-{L.lower()}-ink)">{t}</text></g>')
# rider-lane marker on panel B
a(f'<polygon points="{xs[1]+lw/2-12},{gy-14} {xs[1]+lw/2+12},{gy-14} {xs[1]+lw/2},{gy-34}" fill="#fff" opacity=".9"/>')
# bike (rear view) centred at x=720, ground y=880
bx,by=720,884
a(f'<polygon points="{bx-95},{by} {bx+95},{by} {bx+70},{by+12} {bx-70},{by+12}" fill="#000" opacity=".22"/>')
a(f'<g transform="translate({bx} {by})">'
  f'<polygon points="-16,0 16,0 22,-30 20,-96 -20,-96 -22,-30" fill="{V("bike-dark")}"/>'   # rear tyre
  f'<polygon points="0,0 16,0 22,-30 20,-96 0,-96" fill="#000" opacity=".25"/>'
  f'<polygon points="-34,-86 34,-86 40,-112 -40,-112" fill="{V("bike-body")}"/>'              # fender
  f'<rect x="-9" y="-108" width="18" height="8" fill="#ffefb0"/>'                              # tail light
  f'<polygon points="-46,-112 46,-112 54,-150 30,-168 -30,-168 -54,-150" fill="{V("bike-body")}"/>'  # body
  f'<polygon points="0,-112 46,-112 54,-150 30,-168 0,-168" fill="#000" opacity=".14"/>'
  f'<polygon points="-30,-166 30,-166 24,-176 -24,-176" fill="{V("bike-dark")}"/>'           # seat
  f'<polygon points="-34,-176 34,-176 44,-236 24,-262 -24,-262 -44,-236" fill="{V("rider")}"/>'     # jacket
  f'<polygon points="0,-176 34,-176 44,-236 24,-262 0,-262" fill="#000" opacity=".14"/>'
  f'<polygon points="-92,-206 -76,-246 -52,-250 -44,-232 -48,-210" fill="{V("rider")}"/><polygon points="92,-206 76,-246 52,-250 44,-232 48,-210" fill="{V("rider")}"/>'  # arms
  f'<polygon points="-62,-206 -92,-200 -92,-188 -60,-192" fill="{V("bike-dark")}"/><polygon points="62,-206 92,-200 92,-188 60,-192" fill="{V("bike-dark")}"/>'  # bars
  f'<polygon points="-24,-262 24,-262 34,-292 20,-316 -20,-316 -34,-292" fill="{V("bike-body")}"/>'  # helmet
  f'<polygon points="0,-262 24,-262 34,-292 20,-316 0,-316" fill="#000" opacity=".16"/>'
  f'<polygon points="-24,-286 24,-286 20,-300 -20,-300" fill="{V("bike-dark")}"/></g>')
a('</svg>')
scene='\n'.join(s)
def pips():
    o=[]
    for i in range(5):
        if i<4: o.append('<svg class="pip" viewBox="0 0 24 30" width="26" height="32"><polygon points="12,1 23,6 23,18 12,29 1,18 1,6" fill="var(--pip-full)"/><polygon points="12,1 23,6 23,18 12,29" fill="#000" opacity=".14"/><polyline points="7,15 11,19 17,10" fill="none" stroke="#fff" stroke-width="2.6" stroke-linejoin="round" stroke-linecap="round"/></svg>')
        else: o.append('<svg class="pip" viewBox="0 0 24 30" width="26" height="32"><polygon points="12,1 23,6 23,18 12,29 1,18 1,6" fill="none" stroke="var(--pip-broken)" stroke-width="2.4" stroke-dasharray="4 3"/><polyline points="12,3 9,11 14,16 10,27" fill="none" stroke="var(--pip-broken)" stroke-width="2.4" stroke-linejoin="round"/></svg>')
    return ''.join(o)
html=f'''<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Gatecrash Ride mockup</title>
<link rel="stylesheet" href="../../web/src/tokens.css">
<style>
@font-face{{font-family:"Fredoka Variable";src:url(fredoka-latin-wght-normal.woff2) format("woff2");font-weight:300 700}}
*{{box-sizing:border-box}}
html,body{{margin:0;height:100%;background:var(--u-bg);font-family:"Inter","Inter Variable",system-ui,sans-serif;overflow:hidden}}
.stage{{position:relative;width:100vw;height:100vh;min-width:1280px;overflow:hidden;background:var(--scene-sky-bottom)}}
.scene{{position:absolute;inset:0;width:100%;height:100%}}
.hud{{position:absolute;background:var(--u-hud);color:var(--u-hud-ink);border:1px solid var(--u-hud-line);border-radius:var(--radius-lg);box-shadow:var(--shadow-hud);backdrop-filter:blur(10px)}}
.disp{{font-family:"Fredoka Variable",ui-rounded,system-ui,sans-serif;font-variant-numeric:tabular-nums}}
.lbl{{font-size:11px;font-weight:700;letter-spacing:.09em;text-transform:uppercase;color:var(--u-hud-ink-2)}}
.q{{left:50%;top:20px;transform:translateX(-50%);width:min(820px,calc(100vw - 520px));padding:14px 22px 0;overflow:hidden}}
.q .meta{{display:flex;gap:10px;align-items:center;margin-bottom:6px}}
.chip{{font-size:11.5px;font-weight:600;border-radius:999px;padding:2px 10px;background:var(--u-hud-track);color:var(--u-hud-ink)}}
.q h1{{margin:0 0 12px;font-size:25px;line-height:32px;font-weight:600;text-wrap:balance;letter-spacing:-.01em}}
.dist{{display:flex;align-items:center;gap:12px;margin:0 -22px;padding:9px 22px 11px;border-top:1px solid var(--u-hud-line);background:var(--u-hud-strong)}}
.dist .track{{flex:1;height:10px;border-radius:99px;background:var(--u-hud-track);position:relative}}
.dist .fill{{position:absolute;left:0;top:0;bottom:0;width:38%;border-radius:99px;background:linear-gradient(90deg,var(--lane-a),var(--boost))}}
.dist .fill::after{{content:"";position:absolute;right:-6px;top:-4px;width:18px;height:18px;border-radius:50%;background:#fff;border:3px solid var(--u-accent)}}
.dist b{{font-size:15px;font-weight:600}}
.health{{left:20px;top:20px;padding:12px 16px 12px}}
.pips{{display:flex;gap:6px;margin-top:6px}}
.score{{right:20px;top:20px;padding:12px 18px;text-align:right;min-width:190px}}
.score .n{{font-size:40px;line-height:40px;font-weight:600}}
.streak{{display:inline-flex;gap:6px;align-items:center;margin-top:8px;font-size:13px;font-weight:600;border-radius:99px;padding:3px 11px 3px 9px;background:var(--lane-b);color:var(--lane-b-ink)}}
.speed{{left:20px;bottom:20px;padding:12px 18px 14px;display:flex;gap:16px;align-items:center}}
.speed .n{{font-size:48px;line-height:46px;font-weight:600}}
.speed small{{font-size:13px;font-weight:600;color:var(--u-hud-ink-2)}}
.keys{{right:20px;bottom:20px;padding:10px 14px;display:flex;gap:14px;font-size:12.5px;color:var(--u-hud-ink-2);align-items:center}}
kbd{{font:600 12px "Inter",system-ui;background:var(--u-surface);color:var(--u-ink);border:1px solid var(--u-line-strong);border-bottom-width:2px;border-radius:6px;padding:1px 7px}}
.pill{{position:absolute;left:50%;transform:translateX(-50%);bottom:20px;display:none}}
</style></head><body{' data-theme="dark"' if False else ''}>
<div class="stage">
{scene}
<section class="hud q" aria-label="Question">
 <div class="meta"><span class="lbl">Question 12</span><span class="chip">Web &amp; Systems Engineering</span><span class="chip">Medium</span></div>
 <h1>Which HTTP status code means the resource was not found?</h1>
 <div class="dist"><span class="lbl">Gate in</span><b class="disp">180 m</b><div class="track"><div class="fill"></div></div><span class="lbl">Cruise 70</span></div>
</section>
<section class="hud health" aria-label="Health 4 of 5"><div class="lbl">Health</div><div class="pips">{pips()}</div></section>
<section class="hud score" aria-label="Score"><div class="lbl">Score</div><div class="n disp">2,450</div><span class="streak disp">&#9650; Streak 6 &middot; &times;1.5</span></section>
<section class="hud speed" aria-label="Speed">
 <svg width="96" height="62" viewBox="0 0 96 62"><path d="M8 54 A40 40 0 0 1 88 54" fill="none" stroke="var(--u-hud-track)" stroke-width="10" stroke-linecap="round"/><path d="M8 54 A40 40 0 0 1 56 15" fill="none" stroke="var(--lane-a)" stroke-width="10" stroke-linecap="round"/><path d="M70 22 A40 40 0 0 1 88 54" fill="none" stroke="var(--boost)" stroke-width="10" stroke-linecap="round" opacity=".55"/></svg>
 <div><div class="n disp">70</div><small>km/h &middot; limit 70</small></div></section>
<section class="hud keys" aria-hidden="true"><span><kbd>&larr;</kbd> <kbd>&rarr;</kbd> steer</span><span><kbd>1</kbd>&ndash;<kbd>4</kbd> lane</span><span><kbd>Space</kbd> commit</span><span><kbd>Esc</kbd> pause</span></section>
</div></body></html>'''
open('mockup.html','w').write(html)
