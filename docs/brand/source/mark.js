// The Couch Bonbon mark ("The Lean", chosen by the owner on 25 December 2026), as SVG.
// This file is the drawing: build.js turns it into the logo files, the icons and the
// "A Bonbon Game" splash artwork. The logo has foil sweets on a satin sofa (foil.py, chosen
// 26 December 2026); the `flat` drawing is for icons of 64 px and below. Units: the sofa is about 556 wide, centred on x = 0,
// with the floor at y = 172 and y pointing down.
const C={navy:'#181B26',edge:'#333B52',a1:'#FFD06E',a2:'#F7AE3C',a3:'#E08F22',a4:'#B8691A',p1:'#FF86A6',p2:'#EE5F85',p3:'#C93B66',cream:'#FFF5E3',wood:'#7A4322'};
const M={p1:'#8CEBD6',p2:'#3FC3AC',p3:'#218F80'};
const defs=`<defs>
<linearGradient id="gBack" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${C.a2}"/><stop offset="1" stop-color="${C.a3}"/></linearGradient>
<linearGradient id="gSeat" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${C.a1}"/><stop offset="1" stop-color="${C.a2}"/></linearGradient>
<linearGradient id="gArm" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${C.a1}"/><stop offset=".45" stop-color="${C.a2}"/><stop offset="1" stop-color="${C.a3}"/></linearGradient>
<radialGradient id="gSweet" cx=".38" cy=".28" r=".85"><stop offset="0" stop-color="${C.p1}"/><stop offset=".55" stop-color="${C.p2}"/><stop offset="1" stop-color="${C.p3}"/></radialGradient>
<linearGradient id="gFan" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${C.p1}"/><stop offset="1" stop-color="${C.p3}"/></linearGradient>
<radialGradient id="mSweet" cx=".38" cy=".28" r=".85"><stop offset="0" stop-color="${M.p1}"/><stop offset=".55" stop-color="${M.p2}"/><stop offset="1" stop-color="${M.p3}"/></radialGradient><linearGradient id="mFan" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${M.p1}"/><stop offset="1" stop-color="${M.p3}"/></linearGradient>
<filter id="soft5" filterUnits="userSpaceOnUse" x="-300" y="-160" width="600" height="360"><feGaussianBlur stdDeviation="4.5"/></filter><filter id="soft2" filterUnits="userSpaceOnUse" x="-300" y="-160" width="600" height="360"><feGaussianBlur stdDeviation="1.3"/></filter>
<radialGradient id="cu"><stop offset="0" stop-color="#FFE3A0" stop-opacity=".42"/><stop offset="1" stop-color="#FFE3A0" stop-opacity="0"/></radialGradient>
<linearGradient id="ar" x1="0" x2="1"><stop offset="0" stop-color="#8A4310" stop-opacity=".34"/><stop offset=".28" stop-color="#8A4310" stop-opacity="0"/><stop offset=".72" stop-color="#8A4310" stop-opacity="0"/><stop offset="1" stop-color="#8A4310" stop-opacity=".30"/></linearGradient>
<linearGradient id="low" x1="0" y1="0" x2="0" y2="1"><stop offset=".5" stop-color="#8A4310" stop-opacity="0"/><stop offset="1" stop-color="#8A4310" stop-opacity=".38"/></linearGradient></defs>`;
function body(){return 'M-78,0 C-78,-46 -44,-62 0,-62 C44,-62 78,-46 78,0 C78,46 44,62 0,62 C-44,62 -78,46 -78,0Z'}
function fan(side,flare,simple){ // twisted wrapper end
  const f=1+flare; const y=50*f, X=132+flare*6;
  return `<g transform="scale(${side},1)"><path d="M64,-13 C84,-14 100,${-y*.8} 118,${-y} Q${X+8},${-y*.86} ${X-3},${-y*.45} Q${X+15},${-y*.2} ${X-1},0 Q${X+15},${y*.2} ${X-3},${y*.45} Q${X+8},${y*.86} 118,${y} C100,${y*.8} 84,14 64,13Z" fill="url(#gFan)"/>
  ${simple?'':`<path d="M80,-5 Q100,${-y*.34} 122,${-y*.47} M80,0 L124,0 M80,5 Q100,${y*.34} 122,${y*.47}" stroke="${C.p3}" stroke-width="4" stroke-linecap="round" fill="none" opacity=".75"/>`}</g>`}
// dent: how far the seat gives in the middle; splay: arms lean out
function sofaBack({dent=0,simple=false}={}){
  const d=dent*.12;
  return `<g fill="${C.wood}"><path d="M-196,140 h34 l-7,32 h-20Z"/><path d="M196,140 h-34 l7,32 h20Z"/></g>
  <path d="M-204,120 V-62 C-204,-112 -176,-128 -132,-129 Q-66,-133 -4,${-126+d} L4,${-126+d} Q66,-133 132,-129 C176,-128 204,-112 204,-62 V120Z" fill="url(#gBack)"/>
  ${simple?'':`<path d="M0,${-122+d} V60" stroke="${C.a4}" stroke-width="5" opacity=".55" stroke-linecap="round"/><path d="M-172,-92 C-160,-106 -140,-109 -116,-110 M34,-110 C60,-112 84,-112 104,-111" stroke="${C.a1}" stroke-width="8" stroke-linecap="round" fill="none" opacity=".8"/>
  <path d="M-200,52 Q0,${26+dent*.5} 200,52 V80 H-200Z" fill="${C.a4}" opacity=".45"/>`}`}
function sofaFront({dent=0,splay=0,simple=false,cx=0}={}){
  const T=48,d=dent;
  const top=`M-198,${T+16} Q-198,${T} -182,${T} C${cx-120},${T-d*.10} ${cx-92},${T+d} ${cx},${T+d} C${cx+(178-cx)*.55},${T+d} ${cx+(178-cx)*.72},${T-d*.10} 182,${T} Q198,${T} 198,${T+16}`;
  const arm=s=>`<g transform="scale(${s},1) rotate(${splay},220,150)"><path d="M178,150 V12 C178,-26 200,-42 228,-42 C258,-42 278,-24 278,10 V124 Q278,150 252,150Z" fill="url(#gArm)"/>${simple?'':`<path d="M200,4 C201,-14 212,-22 228,-22" stroke="${C.cream}" stroke-width="8" stroke-linecap="round" fill="none" opacity=".55"/><path d="M178,150 V30" stroke="${C.a4}" stroke-width="5" opacity=".4"/>`}</g>`;
  return `<rect x="-200" y="96" width="400" height="54" rx="10" fill="${C.a3}"/>
  ${simple?'':`<rect x="-198" y="104" width="396" height="9" fill="${C.a4}" opacity=".5"/>`}
  <path d="${top} V96 Q198,108 184,108 H-184 Q-198,108 -198,96Z" fill="url(#gSeat)"/>
  ${simple?'':`<path d="M-176,${T+11} C${cx-118},${T+11-d*.1} ${cx-92},${T+11+d} ${cx},${T+11+d} C${cx+(178-cx)*.55},${T+11+d} ${cx+(178-cx)*.72},${T+11-d*.1} 176,${T+11}" stroke="${C.cream}" stroke-width="5" stroke-linecap="round" fill="none" opacity=".5"/>`}
  ${arm(-1)}${arm(1)}`}
const mint=s=>s.replaceAll('#gSweet','#mSweet').replaceAll('#gFan','#mFan').replaceAll(C.p3,M.p3);
// D3: one sweet leans on the arm, the other leans on the first. Light always comes from the top left.
function lit({x,y,rot,k,simple,low=true,flare=0,tail=1,name}){const id='L'+(name||Math.round(x*7+rot*3+k*100))+(simple?'s':'');
 return `<g transform="translate(${x},${y}) rotate(${rot}) scale(${k})">${low&&tail>.01?`<g transform="translate(-60,0) scale(${tail}) translate(60,0)">${fan(-1,flare,simple)}</g>`:''}${fan(1,flare,simple)}<clipPath id="${id}"><path d="${body()}"/></clipPath>
 <g clip-path="url(#${id})"><circle r="84" fill="url(#gSweet)" transform="rotate(${-rot})"/><g fill="none" stroke="${C.cream}" stroke-width="${simple?24:19}"><path d="M-46,74 C-40,24 -16,-14 2,-76"/><path d="M4,76 C10,26 36,-12 52,-74"/></g>
 ${simple?'':`<g transform="rotate(${-rot})"><path d="M-90,26 C-50,58 40,56 90,4 V90 H-90Z" fill="${C.p3}" opacity=".28"/></g>`}</g>
 ${simple?'':`<path transform="rotate(${-rot})" d="M-47,-14 C-42,-31 -30,-42 -14,-47" stroke="#fff" stroke-width="9" stroke-linecap="round" fill="none" opacity=".78"/>`}</g>`}
const POSE={pink:[112,-10,-52,.94],mint:[-22,6,-24,.86]};
// The whole mark. `simple` leaves out the fine lines, for icons of 48 px.
function mark({simple=false}={}){
  const g=simple?1.2:1,P=simple?[104,-26,-52,.94]:POSE.pink,Q=simple?[-44,-8,-24,.86]:POSE.mint;
  const q=(a,o)=>lit({x:a[0],y:a[1],rot:a[2],k:a[3]*g,simple,...o});
  return sofaBack({dent:12,simple})+q(P,{low:false,name:'p'})+mint(q(Q,{name:'m'}))+sofaFront({dent:14,cx:46,simple})}
// --- the logo: foil on satin
// The sofa's hard strokes turned into soft light.
function soften(s){
  return s.replace(/<path ([^>]*?)stroke="(#FFD06E|#FFF5E3)"([^>]*?)\/>/g,m=>`<g filter="url(#soft5)">${m.replace(/stroke-width="(\d+)"/,(q,n)=>`stroke-width="${n*1.9}"`)}</g>`)
    .replace(/<path ([^>]*?)stroke="#B8691A"([^>]*?)\/>/g,m=>`<g filter="url(#soft2)">${m}</g>`)}
const BACK='M-204,120 V-62 C-204,-112 -176,-128 -132,-129 Q-66,-133 -4,-124.5 L4,-124.5 Q66,-133 132,-129 C176,-128 204,-112 204,-62 V120Z';
const ARM='M178,150 V12 C178,-26 200,-42 228,-42 C258,-42 278,-24 278,10 V124 Q278,150 252,150Z';
const armLight=`<path d="${ARM}" fill="url(#ar)"/><path d="${ARM}" fill="url(#low)" opacity=".6"/>`;
function satinBack(){return soften(sofaBack({dent:12}))+`<clipPath id="bk"><path d="${BACK}"/></clipPath><g clip-path="url(#bk)"><path d="${BACK}" fill="url(#low)"/><ellipse cx="-102" cy="-58" rx="98" ry="84" fill="url(#cu)"/><ellipse cx="102" cy="-58" rx="98" ry="84" fill="url(#cu)"/></g>`}
// The front in the pieces the splash moves: base, cushion, one arm (the right one).
function satinFront(o){const l=sofaFront(o).split('\n').map(s=>s.trim()),arm=l[4].slice(l[4].lastIndexOf('<g transform="scale(1,1)'));
  return {base:l[0]+soften(l[1]),seat:l[2]+soften(l[3]),arm:soften(arm)+armLight}}
// `foil` has foil.py's pictures as addresses: {pink, mint, shadow}.
function logo(foil){
  const at=p=>`translate(${p[0]},${p[1]}) rotate(${p[2]}) scale(${p[3]})`,P=POSE.pink,Q=POSE.mint;
  const sweet=(n,p)=>`<image href="${foil[n]}" x="-152" y="-78" width="304" height="156" transform="${at(p)}"/>`;
  // A shadow falls down and to the right, on the sofa and on the sweet behind, not past them.
  const shadow=(p,clip)=>`<g clip-path="url(#${clip})"><image href="${foil.shadow}" x="-150" y="-76" width="300" height="152" opacity=".5" transform="translate(${SHADOW[0]},${SHADOW[1]}) ${at(p)}"/></g>`;
  const solid=fan(1,0,true).replace('<g transform="scale(1,1)">','').replace('</g>','').replace('<path','<path transform="'+at(P)+'"');
  const f=satinFront({dent:14,cx:46});
  return `<clipPath id="onBack"><path d="${BACK}"/></clipPath><clipPath id="onBoth"><path d="${BACK}"/><path d="${body()}" transform="${at(P)}"/>${solid}</clipPath>`
    +satinBack()+shadow(P,'onBack')+sweet('pink',P)+shadow(Q,'onBoth')+sweet('mint',Q)+f.base+f.seat+`<g transform="scale(-1,1)">${f.arm}</g>`+f.arm}
const SHADOW=[9,13];
// 32 px and below: only the two sweets and the arm, close up.
function markTiny(){return sofaBack({dent:12,simple:true})+lit({x:98,y:-34,rot:-56,k:1.12,simple:true,low:false,name:'tp'})+mint(lit({x:-14,y:0,rot:-24,k:1.02,simple:true,name:'tm'}))+sofaFront({dent:14,cx:46,simple:true})}
