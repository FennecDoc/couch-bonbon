# Couch Bonbon brand

Decided in D-043. Everything here is drawn from one file, `source/mark.js`.

| File | Use |
|---|---|
| `couch-bonbon-mark.svg` / `.png` | The mark on its own ("The Lean"), transparent |
| `couch-bonbon-logo-on-dark.png` / `-on-light.png` | The mark with the name, transparent |
| `couch-bonbon-icon.svg`, `couch-bonbon-icon-1024.png` | The app icon, 64 px and up |
| `couch-bonbon-icon-small.svg` | The app icon at 40 and 48 px: fewer fine lines |
| `couch-bonbon-icon-tiny.svg` | The app icon at 32 px and below: only the sweets and the arm |

Colours: amber `#F7AE3C`, pink `#EE5F85`, mint `#3FC3AC`, cream `#FFF5E3`, navy `#181B26`.
Lettering: Bagel Fat One (SIL Open Font License 1.1, `source/BagelFatOne-OFL.txt`).

## "A Bonbon Game"
The opening for our games, about four seconds. How to switch it on: `docs/PACKAGING.md`.

- Movement: `crates/couch_core/src/splash/motion.rs`. Drawing: `crates/couch_core/src/shaders/splash.wgsl`.
- Sound: `crates/couch_core/assets/splash/a_bonbon_game.ogg`. The pink sweet says "Bon" and the mint one answers "bon".

## Building the files again
Needs Node with Playwright, and Python with Pillow. It rewrites the files above, the launcher's
icon (`crates/couch_launcher/assets/icon/`) and the splash artwork (`crates/couch_core/assets/splash/atlas.png`).

```bash
npm pack @fontsource/bagel-fat-one   # then unpack it
node docs/brand/source/build.js package/files/bagel-fat-one-latin-400-normal.woff2 /tmp/brand
python3 docs/brand/source/finish.py /tmp/brand
```
