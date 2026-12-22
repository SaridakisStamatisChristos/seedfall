// The timeline is itself a picture of history: every realm is a stream whose
// thickness is its share of all living people. Children flow beside parents.

import { INKS, chart } from './palette.js';

const STEP = 3;

function order(world) {
  const children = new Map();
  world.realms.forEach((r) => {
    if (!children.has(r.parent)) children.set(r.parent, []);
    children.get(r.parent).push(r.id);
  });
  const out = [];
  const walk = (id) => {
    out.push(id);
    (children.get(id) ?? []).forEach(walk);
  };
  (children.get(-1) ?? []).forEach(walk);
  return out;
}

/** Draw one world's streams into a box; `flip` mirrors it for the fork below. */
export function drawStreams(ctx, world, x0, y0, w, h, flip = false, labels = true) {
  const c = chart();
  const years = [];
  for (let y = 0; y <= world.years; y += STEP) years.push(y);
  const X = (y) => x0 + (y / world.years) * w;
  const base = new Float32Array(years.length);
  const total = years.map((y) => Math.max(1, world.worldPop[y]));
  const names = [];
  for (const id of order(world)) {
    const r = world.realms[id];
    const from = Math.max(0, Math.floor(r.born / STEP));
    const to = Math.min(years.length - 1, Math.ceil((r.died < 0 ? world.years : r.died) / STEP));
    const top = [], bottom = [];
    let best = [0, 0, 0];
    for (let i = from; i <= to; i++) {
      const share = world.realmPeople(id, years[i]) / total[i];
      const a = base[i], b = a + share;
      base[i] = b;
      const place = (v) => (flip ? y0 + h - v * h : y0 + v * h);
      top.push([X(years[i]), place(a)]);
      bottom.push([X(years[i]), place(b)]);
      if (share > best[0]) best = [share, X(years[i]), place((a + b) / 2)];
    }
    if (top.length < 2) continue;
    ctx.beginPath();
    top.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    bottom.reverse().forEach(([x, y]) => ctx.lineTo(x, y));
    ctx.closePath();
    ctx.fillStyle = INKS[r.colour];
    ctx.globalAlpha = 0.86;
    ctx.fill();
    ctx.globalAlpha = 1;
    ctx.strokeStyle = c.halo;
    ctx.lineWidth = 0.7;
    ctx.stroke();
    names.push([r.name, ...best, ((to - from) * STEP * w) / world.years]);
  }
  if (!labels) return;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  const placed = [];
  for (const [name, share, x, y, length] of names.sort((a, b) => b[1] - a[1])) {
    const size = Math.min(15, share * h * 0.5);
    if (size < 8) break;
    ctx.font = `650 ${size}px Archivo, sans-serif`;
    const half = ctx.measureText(name).width / 2 + 3;
    const cx = Math.min(x0 + w - half, Math.max(x0 + half, x));
    if (half * 2 > length || placed.some((p) => Math.abs(p[0] - cx) < p[2] + half && Math.abs(p[1] - y) < size + 2)) continue;
    placed.push([cx, y, half]);
    ctx.fillStyle = '#fffdf4';
    ctx.fillText(name, cx, y + 0.5);
  }
}

export class Timeline {
  constructor(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
  }

  draw(a, b = null, drift = null) {
    const { canvas, ctx } = this;
    const ratio = Math.min(devicePixelRatio || 1, 2);
    const [w, h] = [canvas.clientWidth, canvas.clientHeight];
    if (!w || !h) return;
    [canvas.width, canvas.height] = [w * ratio, h * ratio];
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    if (!b) {
      drawStreams(ctx, a, 0, 0, w, h);
      return;
    }
    const band = 16;
    const half = (h - band) / 2;
    drawStreams(ctx, a, 0, 0, w, half);
    drawStreams(ctx, b, 0, half + band, w, half, true);
    const c = chart();
    ctx.fillStyle = c.halo;
    ctx.fillRect(0, half, w, band);
    ctx.fillStyle = c.mark;
    ctx.beginPath();
    ctx.moveTo(0, half + band / 2);
    drift.forEach((d, y) => ctx.lineTo((y / a.years) * w, half + band / 2 - (d * (band - 2)) / 2));
    for (let y = a.years; y >= 0; y--) ctx.lineTo((y / a.years) * w, half + band / 2 + (drift[y] * (band - 2)) / 2);
    ctx.fill();
    ctx.fillRect(0, half + band / 2 - 0.5, w, 1);
  }
}
