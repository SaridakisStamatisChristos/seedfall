// Drives the built page in a real Chrome. CHROME can point at a binary;
// otherwise an installed Chrome is found by channel.
import { after, before, test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { chromium } from 'playwright-core';
import { serve } from '../scripts/serve.mjs';

let server, browser, base;
const errors = [];
before(async () => {
  server = await serve();
  base = `http://127.0.0.1:${server.address().port}/`;
  const where = process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: 'chrome' };
  browser = await chromium.launch({ ...where, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
});
after(async () => {
  await browser?.close();
  server?.close();
  assert.deepEqual(errors, [], 'the page logged errors');
});

const state = (page) => page.evaluate(() => window.seedfall.state);
const ready = (page) => page.waitForFunction(() => window.seedfall?.state.ready, null, { timeout: 60_000 });
async function visit(hash = '', options = {}) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...options });
  const page = await context.newPage();
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  await page.goto(base + hash);
  return page;
}

test('a link opens the same history the native engine tells', async () => {
  const [link, hash] = (await readFile(new URL('./golden.txt', import.meta.url), 'utf8')).split('\n')[7].split(' ');
  const page = await visit(`#${link}&y=500`);
  await ready(page);
  const s = await state(page);
  assert.equal(s.hash, hash);
  assert.equal(s.year, 500);
  assert.equal(s.playing, false, 'a bookmarked year should wait to be looked at');
  assert.ok((await page.locator('#log li').count()) > 20);
});

test('time plays, pauses and scrubs both ways to the same map', async () => {
  const page = await visit('#v=1&s=tide');
  await ready(page);
  const from = (await state(page)).year;
  await page.waitForFunction((y) => window.seedfall.state.year > y + 8, from);
  await page.click('#play');
  assert.equal((await state(page)).playing, false);
  const scrub = async (y) => {
    await page.locator('#scrub').evaluate((e, v) => ((e.value = v), e.dispatchEvent(new Event('input'))), y);
    await page.waitForFunction((v) => document.querySelector('#year').textContent === String(v), y);
    return page.locator('#log').innerText();
  };
  const first = await scrub(700);
  await scrub(1200);
  assert.match(await page.locator('#log').innerText(), /summed up/);
  await scrub(20);
  assert.equal(await scrub(700), first);
});

test('typing a word makes its world, and Back returns', async () => {
  const page = await visit('#v=1&s=one&y=10');
  await ready(page);
  const one = (await state(page)).hash;
  await page.fill('#seed', '  Two, Words! ');
  await page.press('#seed', 'Enter');
  await page.waitForFunction((h) => window.seedfall.state.ready && window.seedfall.state.hash !== h, one);
  assert.match(page.url(), /s=two-words$/);
  await page.goBack();
  await page.waitForFunction((h) => window.seedfall.state.ready && window.seedfall.state.hash === h, one);
});

test('a fork shares its past, drifts, and can be kept or dropped', async () => {
  const page = await visit('#v=1&s=stamatis&y=299');
  await ready(page);
  await page.click('#open-fork');
  assert.match(await page.locator('#fork-title').innerText(), /year 300/);
  await page.click('#fork [value=ok]');
  await page.waitForFunction(() => window.seedfall.state.forkHash);
  await ready(page);
  const s = await state(page);
  assert.match(page.url(), /&f=300b$/);
  assert.notEqual(s.forkHash, s.hash);
  assert.ok(s.apart.slice(0, 300).every((d) => d === 0), 'the past changed');
  assert.ok(s.apart[1200] > 0.2, `only ${s.apart[1200]} differs in the end`);
  await page.click('#keep');
  await page.waitForFunction((h) => window.seedfall.state.ready && window.seedfall.state.hash === h, s.forkHash);
  assert.match(page.url(), /&e=300b$/);
  await page.goBack();
  await page.waitForFunction(() => window.seedfall.state.ready && window.seedfall.state.forkHash);
  await page.click('#drop');
  await page.waitForFunction((h) => window.seedfall.state.ready && !window.seedfall.state.forkHash && window.seedfall.state.hash === h, s.hash);
});

test('rules change the world and travel in the link', async () => {
  const page = await visit('#v=1&s=rules&y=5');
  await ready(page);
  const before = (await state(page)).hash;
  await page.click('#open-rules');
  await page.locator('#rule-7').fill('28');
  await page.click('#rules [value=ok]');
  await page.waitForFunction((h) => window.seedfall.state.ready && window.seedfall.state.hash !== h, before);
  assert.match(page.url(), /&r=a28$/);
});

test('clicking land opens the realm; the poster is a real picture', async () => {
  const page = await visit('#v=1&s=stamatis&y=640');
  await ready(page);
  const box = await page.locator('#stage').boundingBox();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.33);
  await page.waitForSelector('#card:not([hidden])');
  assert.match(await page.locator('#card').innerText(), /Ruler[\s\S]*People[\s\S]*Knows/);
  await page.click('#open-share');
  assert.equal(await page.locator('#link').inputValue(), `${base}#v=1&s=stamatis`);
  const [download] = await Promise.all([page.waitForEvent('download'), page.click('#poster')]);
  assert.equal(download.suggestedFilename(), 'seedfall-stamatis.png');
  const png = await readFile(await download.path());
  assert.ok(png.length > 300_000, `poster is only ${png.length} bytes`);
  if (process.env.KEEP_POSTER) execFileSync('cp', [await download.path(), process.env.KEEP_POSTER]);
});

test('a bad link explains itself and leaves a way out', async () => {
  for (const [hash, reason] of [['#v=1&s=a&r=a99', /level from 0 to 31/], ['#v=9&s=a', /version 9/], ['#v=1&s=a&zz=1', /Unknown setting/], ['#hello', /Unknown setting “hello”/]]) {
    const page = await visit(hash);
    await page.waitForFunction(() => window.seedfall?.state.failed);
    assert.match(await page.locator('#wait-text').innerText(), reason, hash);
    await page.fill('#seed', 'rescue');
    await page.press('#seed', 'Enter');
    await ready(page);
  }
});

test('a phone gets the whole page without sideways scrolling', async () => {
  const page = await visit('#v=1&s=stamatis&f=300b&y=700', { viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true });
  await ready(page);
  const wide = await page.evaluate(() => document.documentElement.scrollWidth);
  assert.ok(wide <= 360, `page is ${wide}px wide`);
  const small = await page.locator('button:visible').evaluateAll((all) => all.filter((b) => b.getBoundingClientRect().height < 32).map((b) => b.id));
  assert.deepEqual(small, []);
});

test('a slice of years holds only those years, even at odd playback speeds', async () => {
  const page = await visit('#v=1&s=stamatis&y=640');
  await ready(page);
  const years = await page.evaluate(() => window.seedfall.eventsIn(500.4, 510.6).map((e) => e.year));
  assert.ok(years.length > 10);
  assert.ok(Math.min(...years) >= 501 && Math.max(...years) <= 510, `${Math.min(...years)}–${Math.max(...years)}`);
});

test('the poster shows the whole map', async () => {
  // Every corner of the map is open sea; a cropped map would show land there.
  const page = await visit('#v=1&s=stamatis&y=640', { colorScheme: 'light' });
  await ready(page);
  const corners = await page.evaluate(async () => {
    const { poster } = await import('./poster.js');
    const bitmap = await createImageBitmap(await poster(window.seedfall.world, 'x', 'y'));
    const c = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d');
    c.drawImage(bitmap, 0, 0);
    return [[90, 280], [1510, 280], [90, 1070], [1510, 1070]].map(([x, y]) => [...c.getImageData(x, y, 1, 1).data]);
  });
  for (const [r, g, b] of corners) assert.ok(b >= r && b > 200 && g > 200, `corner is rgb(${r}, ${g}, ${b})`);
});

test('reduced motion opens at the end instead of playing', async () => {
  const page = await visit('#v=1&s=calm', { reducedMotion: 'reduce' });
  await ready(page);
  const s = await state(page);
  assert.equal(s.year, 1200);
  assert.equal(s.playing, false);
});
