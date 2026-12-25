// Builds everything drawn from mark.js. Needs Node, Playwright (Chromium) and Pillow:
//   npm pack @fontsource/bagel-fat-one   (OFL lettering; unpack it)
//   node docs/brand/source/build.js package/files/bagel-fat-one-latin-400-normal.woff2 <work dir>
//   python3 docs/brand/source/finish.py <work dir>
const {chromium} = require('playwright'), fs = require('fs'), path = require('path');
const [, , font, work] = process.argv;
const here = __dirname, brand = path.join(here, '..');
fs.mkdirSync(work, {recursive: true});

(async () => {
  const b = await chromium.launch(), p = await b.newPage();
  const f = fs.readFileSync(font).toString('base64');
  await p.setContent(`<style>@font-face{font-family:Bagel;src:url(data:font/woff2;base64,${f})}body{margin:0;background:transparent}</style><body></body>`);
  await p.addScriptTag({content: fs.readFileSync(path.join(here, 'mark.js'), 'utf8') + ';Object.assign(window,{C,M,defs,mark,markTiny,body,fan,mint,sofaBack,sofaFront})'});
  await p.evaluate(() => document.fonts.load('100px Bagel'));

  // --- logo files and icons
  const svgs = await p.evaluate(() => {
    const wrap = (vb, s) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}">${defs}${s}</svg>`;
    const tile = s => wrap('-376 -376 752 752', `<clipPath id="tl"><rect x="-352" y="-352" width="704" height="704" rx="150"/></clipPath><rect x="-376" y="-376" width="752" height="752" rx="172" fill="${C.edge}"/><rect x="-352" y="-352" width="704" height="704" rx="150" fill="${C.navy}"/><g clip-path="url(#tl)">${s}</g>`);
    return {
      mark: wrap('-290 -145 580 330', mark()),
      icon: tile(`<g transform="translate(0,-25) scale(1.2)">${mark()}</g>`),
      'icon-small': tile(`<g transform="translate(-10,-25) scale(1.24)">${mark({simple: true})}</g>`),
      'icon-tiny': tile(`<g transform="translate(-128,-20) scale(2.05)">${markTiny()}</g>`),
    };
  });
  for (const k in svgs) fs.writeFileSync(path.join(brand, `couch-bonbon-${k}.svg`), svgs[k] + '\n');
  const shot = async (html, w, h, file) => {
    await p.setViewportSize({width: Math.ceil(w), height: Math.ceil(h)});
    await p.evaluate(h => { document.body.innerHTML = h; }, html);
    await p.screenshot({path: file, omitBackground: true});
  };
  const sized = (s, w, h) => s.replace('<svg', `<svg width="${w}" height="${h}" style="display:block"`);
  await shot(sized(svgs.mark, 1740, 990), 1740, 990, path.join(brand, 'couch-bonbon-mark.png'));
  for (const n of [16, 20, 24, 32, 40, 48, 64, 128, 256, 1024])
    await shot(sized(svgs[n <= 32 ? 'icon-tiny' : n <= 48 ? 'icon-small' : 'icon'], n, n), n, n, path.join(work, `icon-${n}.png`));
  for (const [name, ink] of [['on-dark', '#FFF5E3'], ['on-light', '#181B26']])
    await shot(`<div style="width:1500px;text-align:center">${sized(svgs.mark, 1380, 785).replace('display:block', 'display:block;margin:auto')}<div style="font:400 212px/1.2 Bagel;color:${ink};margin-top:10px">Couch Bonbon</div></div>`, 1500, 1060, path.join(brand, `couch-bonbon-logo-${name}.png`));

  // --- splash artwork: each moving part on its own, at 4K size.
  // k = pixels per unit; box = [x, y, width, height] in units (y down).
  const K = 2.84, W = 2, parts = await p.evaluate(() => {
    const c = document.createElement('canvas').getContext('2d'); c.font = '112px Bagel';
    const word = (s, ink) => { const m = c.measureText(s), w = m.width; return {svg: `<text x="${-w / 2}" y="0" font-family="Bagel" font-size="112" fill="${ink}">${s}</text>`, box: [-w / 2 - 8, -112, w + 16, 144], advance: w}; };
    const seat = sofaFront({dent: 0});
    const pieces = seat.split('\n').map(s => s.trim());
    return {
      back: {svg: sofaBack({dent: 12}), box: [-208, -136, 416, 312]},
      base: {svg: pieces[0] + pieces[1], box: [-204, 92, 408, 62]},
      seat: {svg: pieces[2] + pieces[3], box: [-202, 44, 404, 68]},
      arm: {svg: pieces[4].slice(pieces[4].lastIndexOf('<g transform="scale(1,1)')), box: [170, -46, 112, 200]},
      fan_pink: {svg: fan(1, 0), box: [60, -56, 90, 112]},
      fan_mint: {svg: mint(fan(1, 0)), box: [60, -56, 90, 112]},
      // the sweet's body: red = stripes, opacity = shape; the shader colours and lights it
      body: {svg: `<clipPath id="b"><path d="${body()}"/></clipPath><path d="${body()}" fill="#000"/><g clip-path="url(#b)" fill="none" stroke="#f00" stroke-width="19"><path d="M-46,74 C-40,24 -16,-14 2,-76"/><path d="M4,76 C10,26 36,-12 52,-74"/></g>`, box: [-82, -66, 164, 132]},
      shine: {svg: '<path d="M-47,-14 C-42,-31 -30,-42 -14,-47" stroke="#fff" stroke-width="9" stroke-linecap="round" fill="none" opacity=".78"/>', box: [-56, -56, 50, 50]},
      word_a: word('A', '#FFF5E3'), word_bon1: word('Bon', '#FFB840'), word_bon2: word('bon', '#FFB840'), word_game: word('Game', '#FFF5E3'),
      space: {advance: c.measureText(' ').width},
    };
  });
  const meta = {};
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
