import re,sys
css=open('/home/claude/build/hashmark/web/src/tokens.css').read()
def block(start):
    i=css.index(start); j=css.index('}',i); return dict(re.findall(r'--u-([a-z0-9-]+): (#[0-9a-f]{6})',css[i:j]))
light=block(':root {'); dark=block(':root[data-theme="dark"]')
def L(h):
    c=[int(h[i:i+2],16)/255 for i in (1,3,5)]
    c=[x/12.92 if x<=.03928 else ((x+.055)/1.055)**2.4 for x in c]
    return .2126*c[0]+.7152*c[1]+.0722*c[2]
def cr(a,b):
    x,y=sorted([L(a),L(b)],reverse=True); return (x+.05)/(y+.05)
bad=0
for name,t in(('light',light),('dark',dark)):
    for fg in('ink','ink-2','ink-3','accent-ink'):
        for bg in('surface','surface-2','bg'):
            r=cr(t[fg],t[bg]); bad+=r<4.5
            if r<4.5:print('FAIL',name,fg,bg,round(r,2))
    for fg in('ok','warn','danger','accent'):
        r=cr(t[fg],t['surface']); 
        if r<4.5:print('note',name,fg,'on surface',round(r,2)); 
    r=cr(t['ink-inverse'],t['accent']); 
    if r<4.5:print('FAIL accent button',name,round(r,2));bad+=1
for i in range(1,11):
    r=cr(light[f'code-{i}'],light['code-ink'])
    if r<7:print('FAIL code',i,round(r,2));bad+=1
print('failures:',bad)
