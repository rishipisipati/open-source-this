const {chromium}=require('playwright');const path=require('path');
(async()=>{const b=await chromium.launch();
for(const t of ['light','dark']){const p=await b.newPage({viewport:{width:1440,height:900},deviceScaleFactor:+(process.env.DSF||2)});
await p.goto('file://'+path.join(__dirname,'mockup.html'));
await p.evaluate(t=>document.documentElement.dataset.theme=t,t);await p.evaluate(()=>document.fonts.ready);
await p.screenshot({path:path.join(__dirname,process.env.OUT_PREFIX||'mockup-')+t+'.png'});}
await b.close()})();
