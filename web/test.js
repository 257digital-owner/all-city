// Opens the web build as a sideways phone, taps Play, walks, paints.
const { chromium } = require('playwright');
(async () => {
  const browser = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
  const ctx = await browser.newContext({ viewport: { width: 844, height: 390 }, hasTouch: true, isMobile: true });
  const page = await ctx.newPage();
  let crashed = false;
  page.on('console', m => { console.log('console', m.type(), m.text().slice(0, 400)); if (m.text().includes('panicked')) crashed = true; });
  page.on('pageerror', e => { if (!String(e).includes('control flow')) console.log('pageerror', String(e)); });
  const cdp = await ctx.newCDPSession(page);
  const touch = (type, points) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points });
  const wait = s => page.waitForTimeout(s * 1000);
  const shot = n => page.screenshot({ path: `results/${n}.png`, timeout: 120000 });
  const hold = async (x, y, s) => { await touch('touchStart', [{ x, y }]); await wait(s); await touch('touchEnd', []); };
  await page.goto('http://localhost:8000/');
  await wait(40); await shot('m1-menu');
  await hold(422, 253, 1.5); await wait(30); await shot('m2-start');
  const s = 390 / 600;
  await touch('touchStart', [{ x: 140 * s, y: 390 - 140 * s }]);
  await touch('touchMove', [{ x: 140 * s, y: 390 - 140 * s - 45 }]);
  await wait(90); await touch('touchEnd', []); await wait(3); await shot('m3-walked');
  await hold(844 - 120 * s, 390 - 265 * s, 1.5); await wait(2);
  await hold(844 - 110 * s, 390 - 120 * s, 25); await wait(10); await shot('m4-painted');
  await page.setViewportSize({ width: 390, height: 844 }); await wait(8); await shot('m5-upright');
  console.log(crashed ? 'CRASHED' : 'NO PANIC');
  await browser.close();
  process.exit(crashed ? 1 : 0);
})();
