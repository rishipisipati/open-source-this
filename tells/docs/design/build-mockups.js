// Usage: node build-mockups.js <dir containing node_modules/@fontsource*>
// Writes direction-{a,b}.html (+ home-dark.html) and PNGs beside this file. No network.
const fs=require('fs'),path=require('path'),{chromium}=require('playwright');
const nm=path.join(process.argv[2],'node_modules'), out=__dirname;
const face=(fam,file,w='100 900')=>`@font-face{font-family:'${fam}';font-weight:${w};src:url(data:font/woff2;base64,${fs.readFileSync(path.join(nm,file)).toString('base64')}) format('woff2')}`;
const NAV=['Your tells','Rhythm','People','Where you talk','According to Meta','Watching','Your voice',"What's in here",'Call it'];
const F=[
 ['You usually text <em>Maya</em> first: 71% of 212 conversations since 2022.'],
 ['You answer <em>Theo</em> in about 4 minutes. Theo takes about 45.'],
 ["Meta still lists running among your interests. Since 2025 you've been liking ceramics."],
 ['In 2023 your chat with <em>Alex</em> moved from Messenger to encrypted Messenger, then to WhatsApp.'],
 ['You and <em>Priya</em> last spoke in March 2024. Your data runs to November 2026.'],
 ['From January to March 2022, 24% of your messages went out between midnight and 5&nbsp;am. The rest of that year, 9%.']];
const Y=[[2022,72,50],[2023,69,48],[2024,73,41],[2025,70,40],[2026,71,33]];
const DEF='A conversation starts after 6 hours of silence, and whoever sends the next message started it. One-to-one chats with Maya only.';
const bars=(w,h)=>{const s=(h-40)/100,st=w/Y.length;return `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="Share of conversations you started, by year">
<line x1="0" x2="${w}" y1="${h-20-50*s}" y2="${h-20-50*s}" stroke="var(--control)" stroke-dasharray="3 4"/><text x="${w}" y="${h-24-50*s}" text-anchor="end" class="ax">half</text>
${Y.map((d,i)=>`<rect x="${i*st+8}" y="${h-20-d[1]*s}" width="${st-40}" height="${d[1]*s}" rx="2" fill="var(--mark)"/><text x="${i*st+8+(st-40)/2}" y="${h-26-d[1]*s}" text-anchor="middle" class="val">${d[1]}%</text><text x="${i*st+8+(st-40)/2}" y="${h-4}" text-anchor="middle" class="ax">${d[0]}</text>`).join('')}</svg>`};
const light='--paper:#EEF1EA;--sheet:#F9FAF6;--ink:#1C2621;--muted:#4F5C55;--rule:#CBD3C6;--control:#78857D;--accent:#842954;--mark:#376850';
const dark='--paper:#141A17;--sheet:#1C2420;--ink:#E8EDE6;--muted:#A7B3AB;--rule:#33403A;--control:#708178;--accent:#E79BBE;--mark:#7FB594';

function A(vars){return `<!doctype html><meta charset="utf-8"><title>Tells, direction A</title><style>
${face('Literata','@fontsource-variable/literata/files/literata-latin-wght-normal.woff2')}
${face('Schibsted','@fontsource-variable/schibsted-grotesk/files/schibsted-grotesk-latin-wght-normal.woff2')}
:root{${vars}}*{margin:0;padding:0;box-sizing:border-box}
body{width:1440px;height:900px;overflow:hidden;background:var(--paper);color:var(--ink);font:15px/1.5 Schibsted,sans-serif;display:grid;grid-template-columns:256px 1fr}
aside{display:flex;flex-direction:column;padding:32px 24px 24px;border-right:1px solid var(--rule)}
.brand{font:600 28px/1 Literata,serif;padding:0 12px;margin-bottom:32px}
nav a{display:block;padding:8px 12px;border-radius:6px}nav a.on{background:var(--sheet);font-weight:600;box-shadow:inset 0 0 0 1px var(--rule)}
.foot{margin-top:auto;display:grid;gap:16px}.tog{display:flex;justify-content:space-between;align-items:center;padding:0 12px}
.sw{width:40px;height:24px;border-radius:12px;border:1px solid var(--control);padding:3px}.sw i{display:block;width:16px;height:16px;border-radius:8px;background:var(--control)}
button{font:600 15px Schibsted;color:var(--ink);background:transparent;border:1px solid var(--ink);border-radius:6px;padding:12px}
.na{color:var(--muted);font-size:13px;padding:0 12px}
main{padding:32px 64px 0;max-width:1040px}
header{display:flex;justify-content:space-between;align-items:baseline;padding-bottom:16px;border-bottom:1px solid var(--ink)}
h1{font:600 32px/1.2 Literata,serif}header p{color:var(--muted)}
ol{list-style:none}li{border-bottom:1px solid var(--rule);padding:16px 0;font:400 22px/1.45 Literata,serif;text-wrap:pretty}
em{font-style:normal;text-decoration:underline;text-decoration-color:var(--accent);text-decoration-thickness:2px;text-underline-offset:5px}
li.open{background:var(--sheet);border:1px solid var(--rule);border-radius:8px;margin:16px -24px;padding:20px 24px}
.d{display:grid;grid-template-columns:448px 1fr;gap:40px;margin-top:16px;font:15px/1.5 Schibsted}
dl{display:grid;grid-template-columns:96px 1fr;gap:8px 16px;align-content:start}dt{color:var(--muted)}
.lk{color:var(--accent);text-decoration:underline;text-underline-offset:3px}
.ax{font:13px Schibsted;fill:var(--muted)}.val{font:600 14px Schibsted;fill:var(--ink)}
</style><body><aside><div class="brand">Tells</div><nav aria-label="Sections">${NAV.map((n,i)=>`<a class="${i?'':'on'}">${n}</a>`).join('')}</nav>
<div class="foot"><div class="tog">Hide names<span class="sw"><i></i></span></div><button>Wipe everything</button><p class="na">Not affiliated with Meta</p></div></aside>
<main><header><h1>Your tells</h1><p>Sample data about a fictional person, Ines Duarte. March 2019 to November 2026.</p></header><ol>
<li class="open">${F[0][0]}<div class="d"><div>${bars(448,184)}</div><dl><dt>Sample</dt><dd>212 conversations</dd><dt>Dates</dt><dd>January 2022 to November 2026</dd><dt>Counted as</dt><dd>${DEF}</dd><dt>Sources</dt><dd><span class="lk">Messenger and WhatsApp files</span></dd></dl></div></li>
${F.slice(1).map(f=>`<li>${f[0]}</li>`).join('')}</ol></main>`}

function B(){
 const hrs=[6,3,2,1,1,1,2,8,14,12,10,11,18,17,11,10,12,16,21,24,27,30,26,15];
 const cx=280,cy=280,r0=96;const pt=(r,a)=>[cx+r*Math.sin(a),cy-r*Math.cos(a)].map(n=>n.toFixed(1)).join(' ');
 const wed=hrs.map((v,h)=>{const a=h/24*2*Math.PI+.015,b=(h+1)/24*2*Math.PI-.015,r=r0+12+v*4.2;return `<path d="M${pt(r0,a)}L${pt(r,a)}A${r} ${r} 0 0 1 ${pt(r,b)}L${pt(r0,b)}A${r0} ${r0} 0 0 0 ${pt(r0,a)}Z" fill="${h<5?'#C4441C':'#22252A'}"/>`}).join('');
 const lab=[0,6,12,18].map(h=>{const [x,y]=pt(256,h/24*2*Math.PI).split(' ');return `<text x="${x}" y="${+y+5}" text-anchor="middle" class="ax">${String(h).padStart(2,'0')}</text>`}).join('');
 return `<!doctype html><meta charset="utf-8"><title>Tells, direction B</title><style>
${face('Archivo','@fontsource-variable/archivo/files/archivo-latin-wght-normal.woff2')}
${face('Spline Mono','@fontsource/spline-sans-mono/files/spline-sans-mono-latin-400-normal.woff2','400')}
*{margin:0;padding:0;box-sizing:border-box}
body{width:1440px;height:900px;overflow:hidden;background:#F4F5F6;color:#22252A;font:15px/1.5 Archivo,sans-serif}
header{display:flex;align-items:center;gap:32px;height:72px;padding:0 40px;background:#fff;border-bottom:1px solid #D5D8DD}
.brand{font:600 24px Archivo;letter-spacing:-.02em}nav{display:flex;gap:4px}nav a{padding:6px 10px;border-radius:999px;white-space:nowrap;font-size:14px}nav a.on{background:#22252A;color:#fff}
.r{margin-left:auto;display:flex;gap:16px;align-items:center;font-size:14px;white-space:nowrap}button{font:600 14px Archivo;background:#fff;border:1px solid #22252A;border-radius:999px;padding:8px 16px}
main{display:grid;grid-template-columns:560px 1fr;gap:56px;padding:32px 40px}
h1{font:600 32px/1.2 Archivo;letter-spacing:-.01em}.mu{color:#565D67}
.ax{font:14px 'Spline Mono';fill:#565D67}
ol{list-style:none;background:#fff;border:1px solid #D5D8DD;border-radius:16px}li{padding:16px 24px;font:500 19px/1.45 Archivo;border-bottom:1px solid #E3E5E9}li:last-child{border:0}
em{font-style:normal;color:#A93714}
.d{display:flex;gap:32px;margin-top:12px;font:400 13px/1.6 Archivo}.v{--mark:#22252A;--control:#8B929C}.val{font:13px 'Spline Mono';fill:#22252A}.v .ax{font-size:12px}
footer{position:absolute;bottom:16px;left:40px;font-size:13px;color:#565D67}
</style><body><header><div class="brand">Tells</div><nav aria-label="Sections">${NAV.map((n,i)=>`<a class="${i?'':'on'}">${n}</a>`).join('')}</nav><div class="r">Hide names<i style="width:40px;height:24px;border-radius:12px;border:1px solid #6B727C;padding:3px;display:block"><i style="display:block;width:16px;height:16px;border-radius:8px;background:#6B727C"></i></i><button>Wipe everything</button></div></header>
<main><section><h1>When you send</h1><p class="mu">22,904 messages by hour of day, sample data for Ines Duarte.</p>
<svg width="560" height="560" viewBox="0 0 560 560" role="img" aria-label="Messages sent by hour of day">${wed}${lab}<text x="280" y="276" text-anchor="middle" style="font:600 32px Archivo">9 pm</text><text x="280" y="300" text-anchor="middle" class="ax">busiest hour</text></svg></section>
<section><h1 style="margin-bottom:16px">Your tells</h1><ol><li>${F[0][0]}<div class="d"><div class="v">${bars(360,136)}</div><div class="mu">212 conversations, Jan 2022 to Nov 2026.<br>${DEF}</div></div></li>${F.slice(1).map(f=>`<li>${f[0]}</li>`).join('')}</ol></section></main><footer>Not affiliated with Meta</footer>`}

(async()=>{const br=await chromium.launch();const only=process.argv[3];
 const jobs=[['direction-a',A(light),2],['direction-b',B(),2],['home-dark',A(dark),2]];
 for(const [n,html,s] of jobs){ if(only&&!n.startsWith(only))continue;
  // HTML sources keep fonts inline so they render offline.
  fs.writeFileSync(path.join(out,n+'.html'),html);
  const p=await br.newPage({viewport:{width:1440,height:900},deviceScaleFactor:s});
  await p.route('**/*',r=>r.request().url().startsWith('file:')?r.continue():r.abort());
  await p.goto('file://'+path.join(out,n+'.html'));await p.evaluate(()=>document.fonts.ready);
  await p.screenshot({path:path.join(out,n+'.png')});
  console.log(n,await p.evaluate(()=>[...document.querySelectorAll('main')].map(m=>m.scrollHeight)));await p.close();}
 fs.copyFileSync(path.join(out,'direction-a.png'),path.join(out,'home-light.png'));
 await br.close();})();
