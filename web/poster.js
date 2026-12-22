// A printable sheet: the map as it stands, the whole timeline, and the facts.
import { MapView, Camera } from './map.js';
import { drawStreams } from './timeline.js';
import { chart } from './palette.js';

export async function poster(world, caption, address) {
  const [w, h, m] = [1600, 2000, 80];
  const c = chart();
  const sheet = document.createElement('canvas');
  [sheet.width, sheet.height] = [w, h];
  const ctx = sheet.getContext('2d');
  const paper = getComputedStyle(document.documentElement).getPropertyValue('--paper');
  ctx.fillStyle = paper;
  ctx.fillRect(0, 0, w, h);
  await document.fonts.ready;

  ctx.fillStyle = c.ink;
  ctx.textBaseline = 'alphabetic';
  ctx.font = '450 30px Archivo, sans-serif';
  ctx.fillText('The history of', m, 112);
  let size = 120;
  do ctx.font = `750 ${(size -= 4)}px Archivo, sans-serif`;
  while (ctx.measureText(world.meta.seed).width > w - m * 2);
  ctx.fillText(world.meta.seed, m - 4, 220);

  // Render the map afresh at poster size, off screen but in the document.
  const host = document.createElement('div');
  host.style.cssText = `position:fixed;left:-9999px;top:0;width:${(w - m * 2) / 1.6}px;height:${((w - m * 2) * 9) / 16 / 1.6}px`;
  document.body.append(host);
  try {
    const view = new MapView(host, new Camera(), 1.6);
    view.show(world);
    view.draw();
    const [mw, mh] = [w - m * 2, ((w - m * 2) * 9) / 16];
    ctx.drawImage(view.gl_canvas, m, 270, mw, mh);
    ctx.drawImage(view.top, m, 270, mw, mh);
    view.gl.getExtension('WEBGL_lose_context')?.loseContext();
    ctx.strokeStyle = c.ink;
    ctx.lineWidth = 2;
    ctx.strokeRect(m, 270, mw, mh);
  } finally {
    host.remove();
  }

  ctx.fillStyle = c.ink;
  ctx.font = 'italic 400 28px "Source Serif 4", serif';
  ctx.fillText(caption, m, 1126);
  drawStreams(ctx, world, m, 1190, w - m * 2, 330);
  ctx.fillStyle = c.ink;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  ctx.font = '500 24px Archivo, sans-serif';
  for (let y = 0; y <= world.years; y += 200) ctx.fillText(y, Math.min(w - m - 24, Math.max(m + 8, m + (y / world.years) * (w - m * 2))), 1556);
  ctx.textAlign = 'left';
  world.facts().slice(0, 4).forEach(([label, value, detail], i) => {
    const x = m + (i * (w - m * 2)) / 4;
    ctx.font = '450 24px Archivo, sans-serif';
    ctx.globalAlpha = 0.7;
    ctx.fillText(label, x, 1680);
    ctx.fillText(detail, x, 1772);
    ctx.globalAlpha = 1;
    ctx.font = '700 42px Archivo, sans-serif';
    ctx.fillText(value, x, 1732, (w - m * 2) / 4 - 20);
  });
  ctx.font = '450 26px Archivo, sans-serif';
  ctx.globalAlpha = 0.8;
  ctx.fillText(address, m, h - 90, w - m * 2);
  return new Promise((done) => sheet.toBlob(done, 'image/png'));
}
