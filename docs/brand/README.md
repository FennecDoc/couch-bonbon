# Couch Bonbon brand

Decided in D-043, with foil sweets since D-044. The shapes are drawn in `source/mark.js`; the foil is
worked out by `source/foil.py`.

Use the foil logo wherever it is 100 px or wider. Use the flat drawing where it is smaller, or where a
vector file or plain colours are needed.

| File | Use |
|---|---|
| `couch-bonbon-mark.png` | The mark on its own ("The Lean"), transparent |
| `couch-bonbon-mark-flat.svg` | The same mark, drawn flat |
| `couch-bonbon-logo-on-dark.png` / `-on-light.png` | The mark with the name, transparent |
| `couch-bonbon-icon-1024.png` | The app icon, 128 px and up |
| `couch-bonbon-icon-flat.svg` | The app icon at 64 px |
| `couch-bonbon-icon-small.svg` | The app icon at 40 and 48 px: fewer fine lines |
| `couch-bonbon-icon-tiny.svg` | The app icon at 32 px and below: only the sweets and the arm |

Flat colours: amber `#F7AE3C`, pink `#EE5F85`, mint `#3FC3AC`, cream `#FFF5E3`, navy `#181B26`.
Foil: pink `#F2476F`, mint `#2FC2A8`, silver `#FBF1E4`.
Lettering: Bagel Fat One (SIL Open Font License 1.1, `source/BagelFatOne-OFL.txt`).

## "A Bonbon Game"
The opening for our games, about four seconds. How to switch it on: `docs/PACKAGING.md`.

- Movement: `crates/couch_core/src/splash/motion.rs`. Drawing: `crates/couch_core/src/shaders/splash.wgsl`.
- The foil is lit live, so the lights slide over the sweets as they tumble. The shader and `source/foil.py` hold the
  same studio: change both together. `COUCH_SPLASH_AT=3.45` holds the last picture, to compare with the logo.
- Sound: `crates/couch_core/assets/splash/a_bonbon_game.ogg`. The pink sweet says "Bon" and the mint one answers "bon".

## Building the files again
Needs Node with Playwright, and Python with Pillow and NumPy. It rewrites the files above, the launcher's
icon (`crates/couch_launcher/assets/icon/`) and the splash artwork (`crates/couch_core/assets/splash/atlas.png`).

```bash
npm pack @fontsource/bagel-fat-one   # then unpack it
node docs/brand/source/build.js package/files/bagel-fat-one-latin-400-normal.woff2 /tmp/brand
python3 docs/brand/source/finish.py /tmp/brand
```
