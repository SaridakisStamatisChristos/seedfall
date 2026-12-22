// The map: a WebGL2 layer for land, sea and territory, and a 2D layer above it
// for rivers, towns, names and the marks events leave.

import { W, H, N, NONE, KIND } from './world.js';
import { INKS, chart, rgb } from './palette.js';

const UP = 4; // terrain is resampled this much finer than the simulation grid

const VERT = `#version 300 es
in vec2 at; void main() { gl_Position = vec4(at, 0., 1.); }`;

const FRAG = `#version 300 es
precision highp float; precision highp usampler2D;
uniform sampler2D relief; uniform sampler2D ground; uniform usampler2D realm;
uniform vec2 size, origin; uniform float scale, tint, edge, shade;
uniform vec3 deep, mid, shallow, depth, coast, land, green, sand, ice, rock, grid;
uniform vec3 inks[16];
out vec4 color;
const vec2 MAP = vec2(${W}., ${H}.);

float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float wave(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
float height(vec2 p) { return texture(relief, p / MAP).r; }
uvec4 cell(ivec2 c) { return texelFetch(realm, clamp(c, ivec2(0), ivec2(MAP) - 1), 0); }
uint who(uvec4 c) { return c.r | (c.g << 8); }
// A crisp anti-aliased line where v crosses zero.
float line(float v, float width) { return 1. - smoothstep(width - .5, width + .5, abs(v) / max(fwidth(v), 1e-5)); }

void main() {
  vec2 px = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y);
  vec2 p = origin + px / scale;
  // Past the edge of the map there is only deep water.
  vec2 over = max(max(-p, p - MAP), 0.);
  float h = height(p) - 2500. * smoothstep(0., 3., max(over.x, over.y));

  // Sea: tints and contours by depth, as on a chart.
  vec3 sea = mix(shallow, mid, smoothstep(-90., -110., h));
  sea = mix(sea, deep, smoothstep(-690., -720., h));
  sea = mix(sea, depth, .55 * max(line(h + 100., .5), line(h + 705., .5)));

  // Land: paper, tinted by what grows, shaded from the north-west.
  vec4 g = texture(ground, p / MAP);
  vec3 soil = land;
  soil = mix(soil, green, g.r); soil = mix(soil, sand, g.g); soil = mix(soil, ice, g.b);
  soil = mix(soil, rock, smoothstep(1100., 2600., h));
  float e = .3;
  vec2 slope = vec2(height(p + vec2(e, 0)) - height(p - vec2(e, 0)), height(p + vec2(0, e)) - height(p - vec2(0, e)));
  float light = clamp(dot(slope, vec2(.7, .7)) / 420., -1., 1.);

  // Territory: weigh the four nearest cells so frontiers run smooth, with a
  // little wander so they do not look ruled.
  vec2 q = p - .5 + (vec2(wave(p * 1.7), wave(p * 1.7 + 40.)) - .5) * .9;
  ivec2 b = ivec2(floor(q)); vec2 f = fract(q);
  uvec4 c[4]; float w[4];
  c[0] = cell(b); c[1] = cell(b + ivec2(1, 0)); c[2] = cell(b + ivec2(0, 1)); c[3] = cell(b + ivec2(1, 1));
  w[0] = (1. - f.x) * (1. - f.y); w[1] = f.x * (1. - f.y); w[2] = (1. - f.x) * f.y; w[3] = f.x * f.y;
  float best = -1., rest = 0.; int k = 0;
  for (int i = 0; i < 4; i++) {
    float s = 0.;
    for (int j = 0; j < 4; j++) if (who(c[j]) == who(c[i])) s += w[j];
    if (s > best) { best = s; k = i; }
  }
  uint me = who(c[k]);
  if (me != 65535u) {
    // Old atlases wash colour in and press it hardest along the frontier.
    float near = 0.;
    for (int i = 0; i < 8; i++) {
      float a = float(i) * .7854; vec2 o = q + vec2(cos(a), sin(a)) * 1.5;
      if (who(cell(ivec2(floor(o + .5)))) != me) near += .125;
    }
    near = max(smoothstep(0., .4, near), 1. - smoothstep(.5, 1., best));
    vec3 ink = inks[int(c[k].b)];
    soil = mix(soil, ink, mix(tint, edge, near * .75));
    soil = mix(soil, coast, .75 * (1. - smoothstep(0., 1.6, (best - .5) / max(fwidth(best), 1e-4))));
    float fresh = float(c[k].a) / 255.;
    soil = mix(soil, vec3(1), fresh * .45);
  }
  soil *= 1. + light * shade;

  float shore = h / max(fwidth(h), 1e-4);
  vec3 col = mix(sea, soil, smoothstep(-.5, .5, shore));
  col = mix(col, coast, .85 * (1. - smoothstep(.4, 1.4, abs(shore))));
  vec2 m = abs(fract(p / 32. + .5) - .5) * 32. * scale;
  col = mix(col, grid, (h < 0. ? .28 : .1) * (1. - smoothstep(0., 1., min(m.x, m.y))));
  color = vec4(col, 1);
}`;

/** Catmull-Rom resampling with a little added roughness, for natural coasts. */
function refine(elev) {
  const w = W * UP, h = H * UP;
  const at = (x, y) => elev[Math.min(H - 1, Math.max(0, y)) * W + Math.min(W - 1, Math.max(0, x))];
  const weights = Array.from({ length: UP }, (_, i) => {
    const t = (i + 0.5) / UP - 0.5;
    const f = t < 0 ? t + 1 : t;
    return [(-f + 2 * f * f - f ** 3) / 2, (2 - 5 * f * f + 3 * f ** 3) / 2, (f + 4 * f * f - 3 * f ** 3) / 2, (f ** 3 - f * f) / 2];
  });
  const rows = new Float32Array(w * H);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < w; x++) {
      const k = weights[x % UP], b = Math.floor((x + 0.5) / UP - 0.5);
      rows[y * w + x] = at(b - 1, y) * k[0] + at(b, y) * k[1] + at(b + 1, y) * k[2] + at(b + 2, y) * k[3];
    }
  }
  const out = new Float32Array(w * h);
  const row = (y) => Math.min(H - 1, Math.max(0, y)) * w;
  let s = 1;
  const grain = new Float32Array(4096).map(() => ((s = (s * 16807) % 2147483647) / 2147483647) - 0.5);
  const lattice = (x, y) => grain[(x * 73 + y * 1259) & 4095];
  const rough = (x, y) => {
    const ix = Math.floor(x), iy = Math.floor(y), fx = x - ix, fy = y - iy;
    const top = lattice(ix, iy) * (1 - fx) + lattice(ix + 1, iy) * fx;
    return top * (1 - fy) + (lattice(ix, iy + 1) * (1 - fx) + lattice(ix + 1, iy + 1) * fx) * fy;
  };
  for (let y = 0; y < h; y++) {
    const k = weights[y % UP], b = Math.floor((y + 0.5) / UP - 0.5);
    const [r0, r1, r2, r3] = [row(b - 1), row(b), row(b + 1), row(b + 2)];
    for (let x = 0; x < w; x++) {
      const v = rows[r0 + x] * k[0] + rows[r1 + x] * k[1] + rows[r2 + x] * k[2] + rows[r3 + x] * k[3];
      const size = 14 + Math.min(260, Math.abs(v) * 0.16);
      out[y * w + x] = v + (rough(x / 5, y / 5) + rough(x / 2 + 9, y / 2 + 5) * 0.5) * size;
    }
  }
  return out;
}

/** Where a biome sits between grass, sand and ice, softened. */
function cover(biome) {
  const mix = { 2: [0.1, 0, 0.55], 3: [0.75, 0, 0.12], 4: [0.9, 0, 0], 5: [0.3, 0, 0], 6: [0, 0.6, 0], 7: [0, 1, 0], 8: [0.25, 0.35, 0], 9: [1, 0, 0], 1: [0, 0, 1], 10: [0, 0, 0.5] };
  const out = new Uint8Array(N * 4);
  for (let i = 0; i < N; i++) (mix[biome[i]] ?? [0, 0, 0]).forEach((v, k) => (out[i * 4 + k] = v * 255));
  return out;
}

export class Camera {
  constructor() {
    this.reset();
  }
  reset() {
    this.x = W / 2;
    this.y = H / 2;
    this.zoom = 1;
  }
  clamp() {
    this.zoom = Math.min(9, Math.max(1, this.zoom));
    const slack = 0.5 / this.zoom;
    this.x = Math.min(W * (1 - slack), Math.max(W * slack, this.x));
    this.y = Math.min(H * (1 - slack), Math.max(H * slack, this.y));
  }
}

export class MapView {
  constructor(host, camera, ratio = null) {
    this.fixedRatio = ratio;
    this.host = host;
    this.camera = camera;
    this.gl_canvas = host.appendChild(document.createElement('canvas'));
    this.top = host.appendChild(document.createElement('canvas'));
    this.ctx = this.top.getContext('2d');
    this.world = null;
    this.selected = NONE;
    this.focus = null;
    this.trail = 8;
    this.labels = new Map();
    this.start();
    this.gl_canvas.addEventListener('webglcontextlost', (e) => e.preventDefault());
    this.gl_canvas.addEventListener('webglcontextrestored', () => {
      this.start();
      if (this.world) this.show(this.world);
      this.draw();
    });
  }

  start() {
    const gl = (this.gl = this.gl_canvas.getContext('webgl2', { antialias: false, alpha: false }));
    if (!gl) throw new Error('Seedfall draws its map with WebGL 2, which this browser has switched off or does not support.');
    const program = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(program, s);
    }
    gl.bindAttribLocation(program, 0, 'at');
    gl.linkProgram(program);
    gl.useProgram(program);
    this.u = new Proxy({}, { get: (seen, k) => (seen[k] ??= gl.getUniformLocation(program, k)) });
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    ['relief', 'ground', 'realm'].forEach((name, unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
      const filter = name === 'realm' ? gl.NEAREST : gl.LINEAR;
      for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, filter);
      for (const p of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, p, gl.CLAMP_TO_EDGE);
      gl.uniform1i(this.u[name], unit);
    });
    this.palette();
  }

  palette() {
    const { gl, u } = this;
    const c = chart();
    for (const k of ['deep', 'mid', 'shallow', 'depth', 'coast', 'land', 'green', 'sand', 'ice', 'rock', 'grid']) gl.uniform3fv(u[k], rgb(c[k]));
    for (const k of ['tint', 'edge', 'shade']) gl.uniform1f(u[k], c[k]);
    gl.uniform3fv(u.inks, INKS.flatMap(rgb));
  }

  /** Swap in another world. */
  show(world) {
    const { gl } = this;
    const sameLand = this.world?.elev === world.elev;
    this.world = world;
    this.labels.clear();
    if (!sameLand) {
      gl.activeTexture(gl.TEXTURE0);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16F, W * UP, H * UP, 0, gl.RED, gl.FLOAT, refine(world.elev));
      gl.activeTexture(gl.TEXTURE1);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, W, H, 0, gl.RGBA, gl.UNSIGNED_BYTE, cover(world.biome));
    }
    this.lend = shoreLenders(world.elev);
    this.rivers = riverPaths(world);
    this.pixels = new Uint8Array(N * 4);
  }

  get scale() {
    return Math.min(this.width / W, this.height / H) * this.camera.zoom;
  }
  get originX() {
    return this.camera.x - this.width / 2 / this.scale;
  }
  get originY() {
    return this.camera.y - this.height / 2 / this.scale;
  }
  toCell(px, py) {
    return [this.originX + px / this.scale, this.originY + py / this.scale];
  }
  realmAt(px, py) {
    const [x, y] = this.toCell(px, py).map(Math.floor);
    if (x < 0 || y < 0 || x >= W || y >= H) return NONE;
    return this.world.owner[this.lend[y * W + x]];
  }

  resize() {
    const ratio = this.fixedRatio ?? Math.min(devicePixelRatio || 1, 2);
    const [w, h] = [this.host.clientWidth, this.host.clientHeight];
    if (w === this.width && h === this.height && ratio === this.ratio) return;
    [this.width, this.height, this.ratio] = [w, h, ratio];
    for (const c of [this.gl_canvas, this.top]) [c.width, c.height] = [w * ratio, h * ratio];
  }

  draw() {
    if (!this.world) return;
    this.resize();
    if (!this.width || !this.height) return;
    this.paintLand();
    this.paintMarks();
  }

  paintLand() {
    const { gl, u, world, pixels, lend, ratio } = this;
    const { owner, changed, realms, year } = world;
    for (let i = 0, o = 0; i < N; i++, o += 4) {
      const from = lend[i];
      const id = owner[from];
      pixels[o] = id & 255;
      pixels[o + 1] = id >> 8;
      if (id !== NONE) {
        pixels[o + 2] = realms[id].colour;
        const age = year - changed[from];
        pixels[o + 3] = age >= 0 && age < this.trail ? 255 * (1 - age / this.trail) : 0;
      }
    }
    gl.activeTexture(gl.TEXTURE2);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8UI, W, H, 0, gl.RGBA_INTEGER, gl.UNSIGNED_BYTE, pixels);
    gl.viewport(0, 0, this.gl_canvas.width, this.gl_canvas.height);
    gl.uniform2f(u.size, this.gl_canvas.width, this.gl_canvas.height);
    gl.uniform2f(u.origin, this.originX, this.originY);
    gl.uniform1f(u.scale, this.scale * ratio);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  paintMarks() {
    const { ctx, world, ratio, scale } = this;
    const c = chart();
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);
    const X = (cell) => ((cell % W) + 0.5 - this.originX) * scale;
    const Y = (cell) => (Math.floor(cell / W) + 0.5 - this.originY) * scale;
    const seen = (x, y, pad = 30) => x > -pad && y > -pad && x < this.width + pad && y < this.height + pad;

    ctx.save();
    ctx.translate(-this.originX * scale, -this.originY * scale);
    ctx.scale(scale, scale);
    ctx.strokeStyle = c.river;
    ctx.lineCap = ctx.lineJoin = 'round';
    for (const [size, path] of this.rivers) {
      ctx.lineWidth = Math.min(0.9, 0.12 + size * 0.05) * (scale < 5 ? 1.15 : 0.85);
      ctx.stroke(path);
    }
    ctx.restore();

    // Towns, largest last so they sit on top.
    const taken = [];
    const here = world.towns.filter((t) => world.alive(t)).map((t) => ({ t, people: world.townPeople(t.id) }));
    const seats = new Map();
    for (const e of here) {
      const r = world.owner[e.t.cell];
      if (r !== NONE && (seats.get(r)?.people ?? -1) < e.people) seats.set(r, e);
    }
    here.sort((a, b) => a.people - b.people);
    const grow = Math.max(0.75, Math.min(2.1, Math.sqrt(scale / 4.2)));
    for (const e of here) {
      const [x, y] = [X(e.t.cell), Y(e.t.cell)];
      if (!seen(x, y)) continue;
      const seat = seats.get(world.owner[e.t.cell]) === e;
      e.r = Math.max(0.9, Math.log2(e.people / 160 + 1) * 0.42) * grow;
      ctx.beginPath();
      if (seat) ctx.rect(x - e.r - 0.6, y - e.r - 0.6, e.r * 2 + 1.2, e.r * 2 + 1.2);
      else ctx.arc(x, y, e.r, 0, 7);
      ctx.fillStyle = seat ? c.ink : c.halo;
      ctx.fill();
      ctx.lineWidth = seat ? 1.4 : 0.9;
      ctx.strokeStyle = seat ? c.halo : c.ink;
      ctx.stroke();
    }

    this.paintEvents(X, Y, seen, c);
    this.paintNames(X, Y, seen, c, here, seats, taken);
  }

  paintEvents(X, Y, seen, c) {
    const { ctx, world } = this;
    const { year } = world;
    const span = this.trail;
    const k = this.width < 560 ? 0.62 : 1;
    for (const e of world.eventsIn(year - span, year)) {
      if (e.cell === NONE) continue;
      const [x, y] = [X(e.cell), Y(e.cell)];
      if (!seen(x, y)) continue;
      const age = (year - e.year) / span;
      ctx.globalAlpha = 1 - age;
      ctx.strokeStyle = ctx.fillStyle = c.mark;
      if (e.kind === KIND.SICK) {
        ctx.globalAlpha = 0.32 * (1 - age);
        ctx.beginPath();
        ctx.arc(x, y, (5 + age * 4) * k, 0, 7);
        ctx.fill();
      } else if (e.kind === KIND.CAPTURE || e.kind === KIND.RAZE || e.kind === KIND.FALL) {
        const r = (e.kind === KIND.CAPTURE && e.weight < 2 ? 4 : 6.5) * k;
        ctx.lineWidth = e.kind === KIND.RAZE ? 2.6 : 1.7;
        ctx.beginPath();
        ctx.moveTo(x - r, y - r);
        ctx.lineTo(x + r, y + r);
        ctx.moveTo(x + r, y - r);
        ctx.lineTo(x - r, y + r);
        ctx.stroke();
      } else if (e.weight >= 2) {
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.arc(x, y, (6 + age * 16) * k, 0, 7);
        ctx.stroke();
      }
    }
    ctx.globalAlpha = 1;
    if (this.focus !== null && this.focus !== NONE) {
      const [x, y] = [X(this.focus), Y(this.focus)];
      ctx.strokeStyle = c.mark;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(x, y, 15, 0, 7);
      for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        ctx.moveTo(x + dx * 11, y + dy * 11);
        ctx.lineTo(x + dx * 20, y + dy * 20);
      }
      ctx.stroke();
    }
  }

  paintNames(X, Y, seen, c, here, seats, taken) {
    const { ctx, world, scale } = this;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineJoin = 'round';
    const free = (x, y, w, h) => {
      if (taken.some((b) => Math.abs(b[0] - x) * 2 < b[2] + w && Math.abs(b[1] - y) * 2 < b[3] + h)) return false;
      taken.push([x, y, w, h]);
      return true;
    };
    const small = this.width < 560;
    // Water in italics and land in capitals, as hydrographers have it.
    for (const [cell, kind, name] of world.meta.marks) {
      const [x, y] = [X(cell), Y(cell)];
      if (!seen(x, y, 80)) continue;
      if (kind === 0) {
        const size = (name.endsWith('Ocean') ? 17 : 13.5) * (small ? 0.75 : 1) * Math.min(1.5, Math.sqrt(this.camera.zoom));
        ctx.font = `italic 400 ${size}px "Source Serif 4", serif`;
        ctx.fillStyle = c.water;
        ctx.letterSpacing = '1.5px';
        const half = ctx.measureText(name).width / 2 + 6;
        const cx = Math.min(this.width - half, Math.max(half, x));
        // Leave the name out rather than print it across land.
        const wet = [-0.9, -0.45, 0, 0.45, 0.9].every((f) => {
          const [mx, my] = this.toCell(cx + half * f, y).map(Math.floor);
          return !(world.elev[my * W + mx] >= 0);
        });
        if (wet && free(cx, y, half * 2, size)) ctx.fillText(name, cx, y);
      } else if (!small || this.camera.zoom > 1.8) {
        ctx.font = 'italic 400 10.5px "Source Serif 4", serif';
        ctx.letterSpacing = '0px';
        ctx.fillStyle = ctx.strokeStyle = c.ink;
        ctx.globalAlpha = 0.75;
        ctx.beginPath();
        ctx.moveTo(x, y - 4);
        ctx.lineTo(x + 4, y + 3);
        ctx.lineTo(x - 4, y + 3);
        ctx.closePath();
        ctx.fill();
        ctx.globalAlpha = 1;
        const w = ctx.measureText(name).width;
        if (free(x, y + 10, w, 11)) this.text(name, x, y + 10, c, 3);
      }
    }
    for (const label of this.realmLabels()) {
      const name = world.realms[label.id].name.toUpperCase();
      const reach = label.wide * 1.25 * scale;
      const size = Math.min(30, reach / (name.length * 0.85), Math.sqrt(label.cells) * scale * 0.2);
      if (size < (small ? 7 : 8.5)) continue;
      const [x, y] = [(label.x - this.originX) * scale, (label.y - this.originY) * scale];
      if (!seen(x, y, 60)) continue;
      ctx.font = `650 ${size}px Archivo, sans-serif`;
      ctx.letterSpacing = `${size * 0.16}px`;
      const w = ctx.measureText(name).width;
      if (free(x, y, w * 0.96, size * 1.2)) this.text(name, x, y, c, Math.max(2.5, size * 0.24));
    }
    ctx.letterSpacing = '0px';
    const room = this.camera.zoom > 1.5 ? 60 : small ? 0 : 16;
    let shown = 0;
    for (const e of here.toReversed()) {
      if (shown >= room) break;
      const [x, y] = [X(e.t.cell), Y(e.t.cell)];
      if (!seen(x, y)) continue;
      const seat = seats.get(world.owner[e.t.cell]) === e;
      if (!seat && this.camera.zoom < 2.2) continue;
      const size = seat ? 11.5 : 10.5;
      ctx.font = `${seat ? 600 : 450} ${size}px Archivo, sans-serif`;
      const w = ctx.measureText(e.t.name).width;
      if (free(x, y - (e.r ?? 2) - 8, w, size)) {
        this.text(e.t.name, x, y - (e.r ?? 2) - 8, c, 3);
        shown++;
      }
    }
  }

  text(s, x, y, c, halo) {
    const { ctx } = this;
    ctx.strokeStyle = c.halo;
    ctx.lineWidth = halo;
    ctx.globalAlpha = 0.85;
    ctx.strokeText(s, x, y);
    ctx.globalAlpha = 1;
    ctx.fillStyle = c.ink;
    ctx.fillText(s, x, y);
  }

  /** The roomiest stretch of each realm, eased so names glide instead of jump. */
  realmLabels() {
    const { owner } = this.world;
    const rooms = new Map();
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; ) {
        const id = owner[y * W + x];
        let end = x + 1;
        while (end < W && owner[y * W + end] === id) end++;
        if (id !== NONE) {
          const mid = (x + end) >> 1;
          let up = 0, below = 0;
          while (up < 6 && y - up > 0 && owner[(y - up - 1) * W + mid] === id) up++;
          while (below < 6 && y + below < H - 1 && owner[(y + below + 1) * W + mid] === id) below++;
          const score = Math.min(end - x, 34) * (1 + Math.min(up, below));
          const best = rooms.get(id);
          if (!best) rooms.set(id, { id, score, x: (x + end) / 2, y: y + 0.5, wide: end - x, cells: end - x });
          else {
            best.cells += end - x;
            if (score > best.score) Object.assign(best, { score, x: (x + end) / 2, y: y + 0.5, wide: end - x });
          }
        }
        x = end;
      }
    }
    const out = [];
    for (const now of rooms.values()) {
      const old = this.labels.get(now.id);
      if (old && Math.hypot(old.x - now.x, old.y - now.y) < 18) {
        for (const k of ['x', 'y', 'wide', 'cells']) now[k] = old[k] + (now[k] - old[k]) * 0.2;
      }
      out.push(now);
    }
    this.labels = new Map(out.map((l) => [l.id, l]));
    return out.sort((a, b) => b.cells - a.cells);
  }
}

/** Sea cells near land borrow the nearest land cell's owner, so colour reaches the drawn coast. */
function shoreLenders(elev) {
  const lend = Uint16Array.from({ length: N }, (_, i) => i);
  let edge = [];
  const done = new Uint8Array(N);
  for (let i = 0; i < N; i++) if (elev[i] >= 0) (done[i] = 1), edge.push(i);
  for (let pass = 0; pass < 3; pass++) {
    const next = [];
    for (const i of edge) {
      const x = i % W, y = (i / W) | 0;
      for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1], [1, 1], [-1, -1], [1, -1], [-1, 1]]) {
        const nx = x + dx, ny = y + dy, n = ny * W + nx;
        if (nx < 0 || ny < 0 || nx >= W || ny >= H || done[n]) continue;
        done[n] = 1;
        lend[n] = lend[i];
        next.push(n);
      }
    }
    edge = next;
  }
  return lend;
}

/** Smooth river lines grouped by size, in map units. */
function riverPaths({ river, down }) {
  const groups = new Map();
  const at = (i) => {
    const a = Math.sin(i * 12.9898) * 43758.5453, b = Math.sin(i * 78.233) * 12543.123;
    return [(i % W) + 0.5 + (a - Math.floor(a) - 0.5) * 0.55, ((i / W) | 0) + 0.5 + (b - Math.floor(b) - 0.5) * 0.55];
  };
  for (let i = 0; i < N; i++) {
    if (!river[i] || down[i] === NONE) continue;
    const size = Math.min(12, river[i]);
    if (!groups.has(size)) groups.set(size, new Path2D());
    const path = groups.get(size);
    const [ax, ay] = at(i), [bx, by] = at(down[i]);
    const next = river[down[i]] ? down[down[i]] : NONE;
    const end = next === NONE ? [bx, by] : ((c) => [(bx + c[0]) / 2, (by + c[1]) / 2])(at(next));
    path.moveTo((ax + bx) / 2, (ay + by) / 2);
    path.quadraticCurveTo(bx, by, ...end);
    // The first reach of a river has nothing upstream to draw it.
    path.moveTo(ax, ay);
    path.lineTo((ax + bx) / 2, (ay + by) / 2);
  }
  return [...groups].sort((a, b) => a[0] - b[0]);
}
