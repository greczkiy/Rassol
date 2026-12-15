// RASSOL. Standalone vector panorama, generated once and bundled offline.
// To regenerate after artwork changes: node coast.mjs
import { mkdirSync, writeFileSync } from 'node:fs'
let seed = 913
const r = (max=1) => (seed = seed*16807%2147483647)/2147483647*max
const n = Math.round
let out = `<svg xmlns="http://www.w3.org/2000/svg" width="1240" height="316" viewBox="0 0 1240 316" preserveAspectRatio="xMidYMid slice">
<defs>
<linearGradient id="sky" x2="0" y2="1">
 <stop stop-color="#214862"/><stop offset=".23" stop-color="#66708a"/><stop offset=".45" stop-color="#eb8a81"/><stop offset=".65" stop-color="#ffb365"/><stop offset=".8" stop-color="#e7606a"/>
</linearGradient>
<radialGradient id="haze"><stop stop-color="#ffeb90"/><stop offset=".55" stop-color="#ff9061" stop-opacity=".85"/><stop offset="1" stop-color="#ff676a" stop-opacity="0"/></radialGradient>
<linearGradient id="sun" x2="0" y2="1"><stop stop-color="#fffee1"/><stop offset=".65" stop-color="#ffdf91"/><stop offset="1" stop-color="#ff9665"/></linearGradient>
<linearGradient id="sea" x2="0" y2="1"><stop stop-color="#8f6077"/><stop offset=".38" stop-color="#355668"/><stop offset="1" stop-color="#153442"/></linearGradient>
<linearGradient id="trail"><stop stop-color="#ff7061" stop-opacity="0"/><stop offset=".5" stop-color="#ffa571"/><stop offset="1" stop-color="#ff7061" stop-opacity="0"/></linearGradient>
<linearGradient id="edge"><stop stop-color="#0c1a1b"/><stop offset=".23" stop-color="#0c1a1b" stop-opacity=".99"/><stop offset=".43" stop-color="#0c1a1b" stop-opacity=".72"/><stop offset=".6" stop-color="#0c1a1b" stop-opacity="0"/></linearGradient>
</defs>
<path fill="url(#sky)" d="M0 0h1240v316H0z"/>
<ellipse cx="872" cy="155" rx="398" ry="215" fill="url(#haze)"/>
<circle cx="876" cy="160" r="89" fill="url(#sun)"/>`
const path = (d,fill,alpha=1) => {out+=`<path fill="${fill}"${alpha<1?` opacity=".${Math.round(alpha*100).toString().padStart(2,'0')}"`:''} d="${d}"/>\n`}
const box=(x,y,w,h)=>`M${x} ${y}h${w}v${h}h-${w}z`
for(let i=0;i<36;i++){
 const y=30+n(r(156)),x=470+n(r(800)),w=12+n(r(150))
 path(`M${x} ${y}q${n(w*.34)} -4 ${w} 0l-${n(w*.85)} 1z`,y<90?'#ffa78b':'#ffce87',.12+r(.46))
}
for(const [x,y,w] of [[908,130,100],[891,136,130],[793,155,100],[743,160,119],[889,174,113],[780,181,133],[845,194,228]]){
 path(`M${x} ${y}l${w} -1 -26 3z`,'#fb825b',.64)
}
// Layered skyline. Window highlights and rooftop antennae are part of the same paths.
for (let layer=0;layer<3;layer++){
 let blocks='',lit='',shade='',windows='',antenna=''
 for(let x=385; x<1250;){
  const w=n(6+r(10+layer*7))
  const peak=Math.max(Math.exp(-(((x-657)/113)**2)),Math.exp(-(((x-1080)/90)**2))*.69)
  const h=n((.2+r(.79))*(22+peak*[85,151,87][layer]))+6
  const y=228-h, right=x<876, edge=right?x+w-5:x
  blocks+=box(x,y,w,h)
  shade+=box(edge,y,5,h)
  if(r()<.7) blocks+=box(x+2,y-5,w-4,6)
  if(h>66){
   blocks+=box(x+5,y-10,w-10,10)
   const top=y-15-n(r(17))
   antenna+=box(x+6,top,1,y-top)
   lit+=box(x+6,top,2,2)
  }
  for(let dy=y+4;dy<224;dy+=4)for(let dx=x+2;dx<x+w-3;dx+=4)if(r()<.28){
    if(r()<.14) lit+=box(dx,dy,2,1)
    else windows+=box(dx,dy,2,1)
  }
  x+=w+n(r(6))
 }
 path(blocks+antenna,['#ab5260','#503950','#1a2c3d'][layer],layer===0?.52:1)
 path(shade,'#ff8366',.22)
 path(windows,'#f68972',.43)
 path(lit,'#ffdb98',.93)
}
path('M0 228h1240v100H0z','url(#sea)')
path('M625 228h500l74 88H554z','url(#trail)',.7)
for(let i=0;i<6;i++){
 let d=''
 for(let j=0;j<68;j++){
  const y=n(r(87)),x=i<2?875+n((r()-.5)*(90+y*1.6)):460+n(r(765))
  d+=box(x,y+228,2+n(r(7+y*.48)),1+(y>48&&r()<.28?1:0))
 }
 path(d,['#ffefab','#ffb678','#f49786','#221f3c','#1b3649','#091e2b'][i],i===0?.78:.4)
}
// A low causeway and its piers are silhouetted against the open water.
path('M310 230Q540 228 662 213T840 217L929 225V228L840 222Q754 207 663 219T310 237Z','#192534')
for(let x=495;x<916;x+=32){
 const y=226-n(12*Math.exp(-(((x-747)/115)**2)))
 path(`M${x} ${y}h10l-3 5v${232-y}h-4v-${232-y}z`,'#192534')
}
path('M942 234h30l-5 4h-18zM957 201v32h-12zM959 209v24h9z','#352635')
for(const [x,y,z] of [[738,51,1.05],[760,65,.66],[776,49,.55],[796,42,.35],[794,55,.46],[1002,118,.43]]){
 out+=`<path transform="translate(${x} ${y}) scale(${z})" fill="#222438" d="M-11 -3Q-3 -3 0 1Q3 -3 11 -2Q4 -1 0 4Q-4 0 -11 -3Z"/>`
}
function palm(x,y,scale,tilt,shade){
 out+=`<g transform="translate(${x} ${y}) rotate(${tilt}) scale(${scale})">`
 path('M-3 -2C-6 79 -33 184 -21 318L-2 318C-16 185 5 79 4 -2Z',shade)
 let crown=''
 for(const [angle,len,drop] of [[-176,116,-44],[-157,91,-35],[-127,77,-28],[-99,78,32],[-78,79,43],[-44,115,53],[-19,96,55],[7,108,67],[33,87,51],[61,83,37],[113,94,-37],[137,100,-36],[159,102,-47]]){
  const a=angle*Math.PI/180
  const point=(t,b=0,s=0)=>{
    const u=len*t+s, v=drop*t*t+b
    return `${n(u*Math.cos(a)-v*Math.sin(a))} ${n(u*Math.sin(a)+v*Math.cos(a))} `
  }
  crown+=`M-3 -4Q${point(.5,-3)}${point(1)}Q${point(.5,3)}3 4Z`
  for(let j=1;j<22;j++){
   const t=j/23, L=(.5+r(.55))*Math.sin(t*2.99)**.7*(15+len*.05)
   const sign=drop>0?1:-1
   crown+=`M${point(t,-1*sign)}Q${point(t,.45*L*sign,6)}${point(t,L*sign,3+r(10))}Q${point(t,L*.28*sign,6)}${point(t+.066)}Z`
   if(j<18)crown+=`M${point(t)}l${n(7*Math.cos(a))} ${n(-5+4*Math.sin(a))}L${point(t+.07)}Z`
  }
 }
 path(crown,shade)
 out+='</g>'
}
palm(1015,165,.53,-6,'#233040')
palm(1178,130,.75,12,'#122637')
palm(1068,95,.91,-14,'#102232')
palm(1148,26,1.68,-9,'#0a1a21')
palm(491,79,.87,13,'#0e2429')
path('M0 292Q412 211 552 275T822 311Q1022 308 1103 262T1250 202V320H0Z','#0a1a21')
for(let x=905;x<1240;x+=3){
 const y=n(318-(x-903)**2*.00094)
 let blades=''
 for(let i=0;i<3;i++)blades+=`M${x} ${y}q-${n(r(8))} -8 ${n(r(56)-28)} -${n(r(38))}l${n(r(9))} 46Z`
 path(blades,'#0a1a21')
}
path('M0 0H1240V316H0Z','url(#edge)')
mkdirSync('public',{recursive:true})
writeFileSync('public/coast.svg',out+'</svg>\n')
