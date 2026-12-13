// Draws every icon from res/logo.svg: res/gendock.ico (each size Windows
// asks for, drawn on its own so small ones stay crisp) and the package logos.
// Uses a browser to draw the SVG, as its glows and gradients need one.
//
//   npm install --no-save playwright && npx playwright install chromium   (once)
//   node scripts/make-icon.mjs
import { chromium } from 'playwright';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const SVG = fs.readFileSync(path.join(ROOT, 'res', 'logo.svg'), 'utf8');
const ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];

const browser = await chromium.launch();
const page = await browser.newPage({ deviceScaleFactor: 1 });

/** The logo as a PNG of `size` x `size` pixels. */
async function draw(size) {
  await page.setViewportSize({ width: size, height: size });
  const svg = SVG.replace('width="1024" height="1024"', `width="${size}" height="${size}"`);
  await page.setContent(`<html><body style="margin:0;background:transparent">${svg}</body></html>`);
  return page.screenshot({ omitBackground: true, clip: { x: 0, y: 0, width: size, height: size } });
}

/** An .ico holding PNG images, the largest first. */
function ico(images) {
  const head = Buffer.alloc(6 + 16 * images.length);
  head.writeUInt16LE(0, 0);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(images.length, 4);
  let at = head.length;
  images.forEach(([size, png], i) => {
    const e = 6 + 16 * i;
    head.writeUInt8(size >= 256 ? 0 : size, e);
    head.writeUInt8(size >= 256 ? 0 : size, e + 1);
    head.writeUInt16LE(1, e + 4);
    head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(png.length, e + 8);
    head.writeUInt32LE(at, e + 12);
    at += png.length;
  });
  return Buffer.concat([head, ...images.map(([, png]) => png)]);
}

const frames = [];
for (const s of [...ICO_SIZES].reverse()) frames.push([s, await draw(s)]);
fs.writeFileSync(path.join(ROOT, 'res', 'gendock.ico'), ico(frames));

const assets = path.join(ROOT, 'package', 'content', 'Assets');
fs.writeFileSync(path.join(assets, 'logo.png'), await draw(150));
fs.writeFileSync(path.join(assets, 'logo44.png'), await draw(256));

// The Microsoft Store package's logos, each at the sizes Windows asks for.
const store = path.join(ROOT, 'package', 'store', 'Assets');
fs.mkdirSync(store, { recursive: true });
for (const [name, size] of [['StoreLogo', 50], ['Square44x44Logo', 44], ['Square150x150Logo', 150]]) {
  for (const scale of [100, 200]) fs.writeFileSync(path.join(store, `${name}.scale-${scale}.png`), await draw((size * scale) / 100));
}
for (const size of [16, 20, 24, 32, 40, 48, 64, 256]) {
  const png = await draw(size);
  for (const kind of ['', '_altform-unplated', '_altform-lightunplated']) fs.writeFileSync(path.join(store, `Square44x44Logo.targetsize-${size}${kind}.png`), png);
}

await browser.close();
console.log('icon written:', ICO_SIZES.join(', '));
