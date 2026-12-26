// Builds everything drawn from mark.js. Needs Node, Playwright (Chromium), and Python with
// Pillow and NumPy (it runs foil.py for the sweets' foil):
//   npm pack @fontsource/bagel-fat-one   (OFL lettering; unpack it)
//   node docs/brand/source/build.js package/files/bagel-fat-one-latin-400-normal.woff2 <work dir>
//   python3 docs/brand/source/finish.py <work dir>
const {chromium} = require('playwright'), fs = require('fs'), path = require('path'), {execFileSync} = require('child_process');
const [, , font, work] = process.argv;
const here = __dirname, brand = path.join(here, '..');
fs.mkdirSync(work, {recursive: true});

(async () => {
  const b = await chromium.launch(), p = await b.newPage();
  const f = fs.readFileSync(font).toString('base64');
  await p.setContent(`<style>@font-face{font-family:Bagel;src:url(data:font/woff2;base64,${f})}body{margin:0;background:transparent}</style><body></body>`);
  await p.addScriptTag({content: fs.readFileSync(path.join(here, 'mark.js'), 'utf8') + ';Object.assign(window,{C,M,defs,mark,markTiny,body,fan,mint,sofaBack,sofaFront,satinBack,satinFront,logo})'});
  await p.evaluate(() => document.fonts.load('100px Bagel'));

  const shot = async (html, w, h, file) => {
    await p.setViewportSize({width: Math.ceil(w), height: Math.ceil(h)});
    await p.evaluate(async h => { document.body.innerHTML = h; await Promise.all([...document.querySelectorAll('image')].map(i => { const m = new Image(); m.src = i.getAttribute('href'); return m.decode(); })); }, html);
    await p.screenshot({path: file, omitBackground: true});
  };

  // --- the sweets' outlines, 8 px a unit, and the foil that foil.py makes from them
  const outlines = await p.evaluate(() => ({
    body: `<path d="${body()}"/>`, fan: fan(1, 0, true).replace('url(#gFan)', '#000'),
    stripes: '<g fill="none" stroke="#000" stroke-width="19"><path d="M-46,74 C-40,24 -16,-14 2,-76"/><path d="M4,76 C10,26 36,-12 52,-74"/></g>',
  }));
  for (const n in outlines)
    await shot(`<svg width="2432" height="1248" viewBox="-152 -78 304 156" style="display:block">${outlines[n]}</svg>`, 2432, 1248, path.join(work, `mask-${n}.png`));
  execFileSync('python3', [path.join(here, 'foil.py'), work], {stdio: 'inherit'});
  // (finish.py gives the shadow its warm brown; here it is needed at once)
  execFileSync('python3', ['-c', `from PIL import Image; import sys; a = Image.open(sys.argv[1] + '/part-shadow.png').getchannel('A'); s = Image.new('RGBA', a.size, (149, 89, 52, 0)); s.putalpha(a); s.save(sys.argv[1] + '/foil-shadow.png')`, work]);
  const foil = Object.fromEntries(['pink', 'mint', 'shadow'].map(n => [n, 'data:image/png;base64,' + fs.readFileSync(path.join(work, `foil-${n}.png`)).toString('base64')]));

  // --- logo files and icons
  const svgs = await p.evaluate(foil => {
    const wrap = (vb, s) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}">${defs}${s}</svg>`;
    const tile = s => wrap('-376 -376 752 752', `<clipPath id="tl"><rect x="-352" y="-352" width="704" height="704" rx="150"/></clipPath><rect x="-376" y="-376" width="752" height="752" rx="172" fill="${C.edge}"/><rect x="-352" y="-352" width="704" height="704" rx="150" fill="${C.navy}"/><g clip-path="url(#tl)">${s}</g>`);
    return {
      logo: wrap('-290 -145 580 330', logo(foil)),
      icon: tile(`<g transform="translate(0,-25) scale(1.2)">${logo(foil)}</g>`),
      'mark-flat': wrap('-290 -145 580 330', mark()),
      'icon-flat': tile(`<g transform="translate(0,-25) scale(1.2)">${mark()}</g>`),
      'icon-small': tile(`<g transform="translate(-10,-25) scale(1.24)">${mark({simple: true})}</g>`),
      'icon-tiny': tile(`<g transform="translate(-128,-20) scale(2.05)">${markTiny()}</g>`),
    };
  }, foil);
  for (const k of ['mark-flat', 'icon-flat', 'icon-small', 'icon-tiny']) fs.writeFileSync(path.join(brand, `couch-bonbon-${k}.svg`), svgs[k] + '\n');
  const sized = (s, w, h) => s.replace('<svg', `<svg width="${w}" height="${h}" style="display:block"`);
  await shot(sized(svgs.logo, 1740, 990), 1740, 990, path.join(brand, 'couch-bonbon-mark.png'));
  for (const n of [16, 20, 24, 32, 40, 48, 64, 128, 256, 1024])
    await shot(sized(svgs[n <= 32 ? 'icon-tiny' : n <= 48 ? 'icon-small' : n <= 64 ? 'icon-flat' : 'icon'], n, n), n, n, path.join(work, `icon-${n}.png`));
  for (const [name, ink] of [['on-dark', '#FFF5E3'], ['on-light', '#181B26']])
    await shot(`<div style="width:1500px;text-align:center">${sized(svgs.logo, 1380, 785).replace('display:block', 'display:block;margin:auto')}<div style="font:400 212px/1.2 Bagel;color:${ink};margin-top:10px">Couch Bonbon</div></div>`, 1500, 1060, path.join(brand, `couch-bonbon-logo-${name}.png`));

  // --- splash artwork: each moving part on its own, at 4K size.
  // k = pixels per unit; box = [x, y, width, height] in units (y down).
  const K = 2.84, W = 2, parts = await p.evaluate(() => {
    const c = document.createElement('canvas').getContext('2d'); c.font = '112px Bagel';
    const word = (s, ink) => { const m = c.measureText(s), w = m.width; return {svg: `<text x="${-w / 2}" y="0" font-family="Bagel" font-size="112" fill="${ink}">${s}</text>`, box: [-w / 2 - 8, -112, w + 16, 144], advance: w}; };
    const front = satinFront({dent: 0});
    return {
      back: {svg: satinBack(), box: [-208, -136, 416, 312]},
      base: {svg: front.base, box: [-204, 92, 408, 62]},
      seat: {svg: front.seat, box: [-202, 44, 404, 68]},
      arm: {svg: front.arm, box: [170, -46, 112, 200]},
      word_a: word('A', '#FFF5E3'), word_bon1: word('Bon', '#FFB840'), word_bon2: word('bon', '#FFB840'), word_game: word('Game', '#FFF5E3'),
      space: {advance: c.measureText(' ').width},
    };
  });
  // The sweets' parts come from foil.py: their relief, which the splash lights itself.
  const meta = JSON.parse(fs.readFileSync(path.join(work, 'foil.json')));
  for (const name in parts) {
    const q = parts[name];
    meta[name] = {box: q.box, advance: q.advance};
    if (!q.svg) continue;
    const k = name.startsWith('word') ? W : K, [x, y, w, h] = q.box, pw = Math.ceil(w * k), ph = Math.ceil(h * k);
    meta[name].box = [x, y, pw / k, ph / k];
    await shot(`<svg xmlns="http://www.w3.org/2000/svg" width="${pw}" height="${ph}" style="display:block" viewBox="${x} ${y} ${pw / k} ${ph / k}">${await p.evaluate(() => defs)}${q.svg}</svg>`, pw, ph, path.join(work, `part-${name}.png`));
  }
  fs.writeFileSync(path.join(work, 'parts.json'), JSON.stringify(meta, null, 1));
  await b.close();
})();
