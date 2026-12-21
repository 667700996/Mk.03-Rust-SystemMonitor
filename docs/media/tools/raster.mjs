// Rasterises every SVG in a directory to PNG with headless Chrome, embedding JetBrains Mono.
//   npm install puppeteer   (set CHROME=/path/to/chrome to use an installed browser)
//   node raster.mjs <dir-with-svgs> <JetBrainsMono-Regular.ttf> [scale]   → NNN.png next to each NNN.svg
import puppeteer from 'puppeteer';
import fs from 'node:fs';
import path from 'node:path';
const [dir, fontPath, scale = '1'] = process.argv.slice(2);
const font = fs.readFileSync(fontPath).toString('base64');
const fontBold = fs.readFileSync(fontPath.replace('Regular', 'Bold')).toString('base64');
const cfg = { executablePath: process.env.CHROME || undefined, args: ['--no-sandbox'] };
const browser = await puppeteer.launch({ executablePath: cfg.executablePath, args: cfg.args, headless: true });
const page = await browser.newPage();
const files = fs.readdirSync(dir).filter(f => f.endsWith('.svg')).sort();
for (const f of files) {
  let svg = fs.readFileSync(path.join(dir, f), 'utf8');
  const [, w, h] = svg.match(/width="(\d+)" height="(\d+)"/);
  svg = svg.replace('<style>', `<style>@font-face{font-family:"JetBrains Mono";src:url(data:font/ttf;base64,${font})}@font-face{font-family:"JetBrains Mono";font-weight:700;src:url(data:font/ttf;base64,${fontBold})}`);
  await page.setViewport({ width: +w, height: +h, deviceScaleFactor: +scale });
  await page.setContent(`<html><body style="margin:0">${svg}</body></html>`);
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path.join(dir, f.replace('.svg', '.png')), clip: { x: 0, y: 0, width: +w, height: +h } });
}
await browser.close();
console.log(`rasterised ${files.length} frames`);
