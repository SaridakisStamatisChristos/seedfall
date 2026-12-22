import { World, drift, short, NONE } from './world.js';
import { MapView, Camera } from './map.js';
import { Timeline } from './timeline.js';
import { INKS, isNight, onSchemeChange } from './palette.js';

const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids);
  return e;
};
const VERSION = 1;
const BUTTERFLY = 12;
// Name, low end, high end, and what to call it when history changes.
const RULES = [
  ['l', 'Land', 'Islands', 'Continents'],
  ['p', 'Peoples', 'Two', 'Seventeen'],
  ['r', 'Rain', 'Drought', 'Deluge'],
  ['w', 'Warmth', 'Ice age', 'Hothouse'],
  ['v', 'Weather', 'Steady', 'Wild'],
  ['f', 'Fertility', 'Few children', 'Full cradles'],
  ['s', 'Sickness', 'None', 'Rife'],
  ['a', 'Ambition', 'Peaceable', 'Warlike'],
  ['c', 'Cohesion', 'Quarrelsome', 'Loyal'],
  ['i', 'Invention', 'Incurious', 'Restless'],
  ['t', 'Trade', 'Closed', 'Open'],
  ['e', 'Wanderlust', 'Rooted', 'Roaming'],
];
const WORDS = [
  'amber', 'harbour', 'lantern', 'meridian', 'thistle', 'saffron', 'northwind', 'pomegranate', 'cinder', 'halcyon', 'driftwood', 'marble',
  'juniper', 'tempest', 'obsidian', 'orchard', 'solstice', 'copper', 'willow', 'monsoon', 'quartz', 'heron', 'labyrinth', 'ember', 'tidewater',
  'cypress', 'aurora', 'granite', 'nightjar', 'olive', 'basalt', 'mistral', 'sparrow', 'indigo', 'caravan', 'estuary', 'falcon', 'hazel',
];

// ---- links -----------------------------------------------------------------

/** Split a link into settings, keeping `y` (a bookmark) out of the world. */
function readLink(hash) {
  const q = Object.fromEntries(hash.replace(/^#/, '').split('&').filter(Boolean).map((p) => [...p.split(/=(.*)/s, 2), ''].slice(0, 2)));
  const year = Number.parseInt(q.y, 10);
  delete q.y;
  return { q, year: Number.isFinite(year) ? year : null };
}
const writeLink = (q) => ['v', 's', 'r', 'e', 'f'].filter((k) => q[k]).map((k) => `${k}=${q[k]}`).join('&');
const extra = (q) => Object.keys(q).filter((k) => !'vsref'.includes(k)).map((k) => `&${k}=${q[k]}`).join('');
const joinEdicts = (q) => ({ ...q, e: [q.e, q.f].filter(Boolean).join('.'), f: '' });
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+/, '').slice(0, 24).replace(/-+$/, '');

// ---- state -----------------------------------------------------------------

const camera = new Camera();
let views = [];
const timeline = new Timeline($('streams'));
let q = {}; // the current link
let a = null; // the world
let b = null; // its fork, if any
let apart = null; // how much they differ, year by year
let year = 0;
let playing = false;
let job = 0;
let lastFrame = 0;
let dirty = false;
let picked = null; // { side, realm }

const workers = [];
function simulate(link, onProgress) {
  const slot = workers.length < 2 ? workers.push({ w: new Worker(new URL('./worker.js', import.meta.url), { type: 'module' }), jobs: 0 }) - 1 : 0;
  const worker = workers.toSorted((x, y) => x.jobs - y.jobs)[0] ?? workers[slot];
  worker.jobs++;
  const id = ++simulate.count;
  return new Promise((resolve, reject) => {
    const done = () => {
      worker.jobs--;
      worker.w.removeEventListener('message', hear);
      worker.w.removeEventListener('error', fail);
    };
    const fail = (e) => (done(), reject(new Error(e.message || 'The simulation stopped unexpectedly.')));
    const hear = ({ data }) => {
      if (data.id !== id) return;
      if (data.done !== undefined) return onProgress(data.done);
      done();
      if (data.error) reject(new Error(data.error));
      else resolve(new World(data.world));
    };
    worker.w.addEventListener('message', hear);
    worker.w.addEventListener('error', fail);
    worker.w.postMessage({ id, link });
  });
}
simulate.count = 0;

// ---- opening worlds --------------------------------------------------------

async function open(next, { at = null, keepA = false } = {}) {
  const mine = ++job;
  q = next;
  const link = writeLink(q) + extra(q);
  if (location.hash.slice(1).replace(/&y=\d+/, '') !== link) history.pushState(null, '', `#${link}`);
  pause();
  $('seed').value = q.s ?? '';
  $('go').hidden = true;
  document.title = `${q.s ?? 'Seedfall'} – Seedfall`;
  $('wait').className = keepA ? 'done' : '';
  $('wait').style.setProperty('--done', 0);
  $('wait-text').textContent = 'Twelve hundred years, one moment…';
  $('open-fork').disabled = true;
  const progress = [0, q.f ? 0 : 1];
  const report = (i) => (p) => {
    progress[i] = p;
    $('wait').style.setProperty('--done', (progress[0] + progress[1]) / 2);
  };
  if (keepA) $('open-fork').textContent = 'Working it out…';
  try {
    const [first, second] = await Promise.all([
      keepA ? a : simulate(writeLink({ ...q, f: '' }) + extra(q), report(0)),
      q.f ? simulate(writeLink(joinEdicts(q)) + extra(q), report(1)) : null,
    ]);
    if (mine !== job) return;
    a = first;
    b = second;
    apart = b && drift(a, b);
    picked = null;
    if (!keepA) camera.reset();
    layout();
    const start = at ?? (matchMedia('(prefers-reduced-motion: reduce)').matches ? 1200 : b ? firstFork() : 60);
    go(Math.min(1200, Math.max(0, start)));
    $('wait').className = 'done';
    if (at === null && start < 1200) play();
  } catch (e) {
    if (mine !== job) return;
    $('wait').className = 'failed';
    $('wait-text').textContent = `${e.message} Type any word above to start a world.`;
    a = b = null;
    q = { s: q.s }; // do not carry the broken settings into the next world
  } finally {
    if (mine === job) {
      $('open-fork').disabled = !a;
      $('open-fork').textContent = b ? 'Change something else' : 'Change history here';
    }
  }
}

const firstFork = () => Math.min(...parseEdicts(q.f).map((e) => e.year));

function parseEdicts(s = '') {
  return s.split('.').filter(Boolean).map((t) => {
    const [, y, letter, level] = t.match(/^(\d+)([a-z])(\d*)$/) ?? [null, 0, 'b', ''];
    return { year: Number(y), rule: letter === 'b' ? BUTTERFLY : RULES.findIndex((r) => r[0] === letter), level: Number(level) };
  });
}
const describe = (e) =>
  e.rule === BUTTERFLY ? `One more child in ${e.year}` : `${RULES[e.rule][1]} ${a.rulesAt(e.year)[e.rule]} → ${e.level} in ${e.year}`;

function layout() {
  const forked = Boolean(b);
  const mode = $('layout').value;
  $('stage').classList.toggle('wipe', forked && mode === 'wipe');
  $('stage').classList.toggle('split', forked && mode === 'split');
  $('view-b').hidden = !forked;
  $('wipe').hidden = !(forked && mode === 'wipe');
  for (const id of ['tag-a', 'tag-b', 'fork-actions']) $(id).hidden = !forked;
  $('line').classList.toggle('two', forked);
  $('controls').classList.toggle('forked', forked);
  if (forked && views.length < 2) views.push(new MapView($('view-b'), camera));
  if (views[0].world !== a) views[0].show(a);
  if (forked && views[1].world !== b) views[1].show(b);
  if (forked) {
    $('tag-a').textContent = 'As it was';
    $('tag-b').textContent = parseEdicts(q.f).map(describe).join(', ');
  }
  $('book-title').textContent = forked ? 'The new history' : 'Chronicle';
  timeline.draw(a, b, apart);
  refresh();
}

// ---- time ------------------------------------------------------------------

function go(y) {
  year = y;
  const whole = Math.floor(y);
  a.seek(whole);
  b?.seek(whole);
  refresh();
}

function refresh() {
  dirty = true;
  requestAnimationFrame(frame);
}

function frame(now) {
  if (playing) {
    const dt = Math.min(0.1, (now - lastFrame) / 1000);
    lastFrame = now;
    const before = Math.floor(year);
    year = Math.min(1200, year + dt * Number($('speed').value));
    const whole = Math.floor(year);
    if (whole !== before) {
      a.seek(whole);
      b?.seek(whole);
      announce(before + 1, whole);
      dirty = true;
    }
    if (year >= 1200) pause();
    else requestAnimationFrame(frame);
  }
  if (!dirty || !a) return;
  dirty = false;
  const trail = playing ? Math.max(6, Number($('speed').value) * 0.8) : 8;
  views.forEach((v, i) => {
    if (i && !b) return;
    v.trail = trail;
    v.draw();
  });
  tell();
}

function play() {
  if (!a) return;
  if (year >= 1200) go(0);
  playing = true;
  views.forEach((v) => (v.focus = null));
  $('play').classList.add('on');
  $('play').setAttribute('aria-label', 'Pause');
  lastFrame = performance.now();
  requestAnimationFrame(frame);
}
function pause() {
  playing = false;
  $('play').classList.remove('on');
  $('play').setAttribute('aria-label', 'Play');
}

/** Turning points appear over the map for as long as it takes to read them. */
let captionUntil = 0;
function announce(from, to) {
  const world = b ?? a;
  const now = performance.now();
  if (now < captionUntil) return;
  const event = world.eventsIn(from, to).find((e) => e.weight >= 3) ?? null;
  if (!event) {
    if (now > captionUntil + 1500) $('caption').classList.remove('on');
    return;
  }
  $('caption').textContent = event.text;
  $('caption').classList.add('on');
  captionUntil = now + 1400 + event.text.length * 32;
}

// ---- the page around the map -----------------------------------------------

let toldYear = -1;
function tell() {
  const whole = Math.floor(year);
  $('year').textContent = whole;
  $('people').textContent = b
    ? `${Math.round(apart[whole] * 100)}% of the world is different`
    : `${short(a.worldPop[whole])} people`;
  $('scrub').value = whole;
  $('scrub').setAttribute('aria-valuetext', `Year ${whole}`);
  $('head').style.transform = `translateX(${(whole / 1200) * $('line').clientWidth}px)`;
  if (whole === toldYear && !tell.stale) return;
  toldYear = whole;
  tell.stale = false;
  chronicle(whole);
  card();
}

const book = () => b ?? a;
let shown = { world: null, all: null, first: 0, last: 0 };
const PAGE = 80;

function entry(e) {
  const li = el('li', { className: e.weight >= 3 ? 'big' : '' });
  const button = el('button', { type: 'button' }, el('b', { textContent: e.year }), el('span', { textContent: e.text }));
  button.onclick = () => {
    pause();
    views.forEach((v) => (v.focus = e.cell === NONE ? null : e.cell));
    if (e.cell !== NONE && camera.zoom > 1) {
      [camera.x, camera.y] = [e.cell % 256, Math.floor(e.cell / 256)];
      camera.clamp();
    }
    go(e.year);
    if (matchMedia('(max-width: 860px)').matches) $('stage').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  };
  li.append(button);
  return li;
}

/** Newest first, up to the present year. Appends while time runs forward. */
function chronicle(y) {
  const world = book();
  const least = $('all').checked ? 1 : 2;
  const upto = world.eventAt[y + 1];
  const log = $('log');
  const forward = shown.world === world && shown.all === least && upto >= shown.last && upto - shown.last < PAGE;
  const fresh = [];
  for (let i = upto - 1; i >= (forward ? shown.last : 0) && fresh.length < PAGE; i--) {
    if (world.events[i].weight >= least) fresh.push(entry(world.events[i]));
  }
  log.querySelector('.end')?.remove();
  if (forward) {
    const pinned = log.scrollTop < 8;
    log.prepend(...fresh);
    while (log.children.length > PAGE * 2) log.lastChild.remove();
    if (pinned) log.scrollTop = 0;
  } else {
    log.replaceChildren(...fresh);
    log.scrollTop = 0;
  }
  shown = { world, all: least, last: upto };
  if (y >= 1200) log.prepend(summary(world));
}

function summary(world) {
  const dl = el('dl');
  for (const [label, value, detail] of world.facts()) {
    dl.append(el('dt', { textContent: label }), el('dd', {}, value, el('small', { textContent: detail })));
  }
  return el('li', { className: 'end' }, el('h3', { textContent: 'The world, summed up' }), dl);
}

function card() {
  const box = $('card');
  if (!picked) {
    box.hidden = true;
    return;
  }
  const world = picked.side ? b : a;
  const realm = world.realms[picked.realm];
  const y = Math.floor(year);
  const alive = world.alive(realm);
  const parent = realm.parent >= 0 ? world.realms[realm.parent] : null;
  const jump = (id, text) => el('button', { type: 'button', className: 'plain', textContent: text, onclick: () => pick(picked.side, id) });
  const close = el('button', { type: 'button', className: 'close', textContent: '×', ariaLabel: 'Close', onclick: () => pick(0, null) });
  const swatch = el('i', { className: 'ink' });
  swatch.style.background = INKS[realm.colour];
  const life = el('p');
  if (realm.born > y) life.append(`Not founded until year ${realm.born}.`);
  else {
    life.append(parent ? 'Broke from ' : 'One of the first peoples', ...(parent ? [jump(parent.id, parent.name), ` in year ${realm.born}`] : []));
    life.append(alive ? '.' : `. Gone since year ${realm.died}.`);
  }
  const parts = [el('header', {}, swatch, el('h2', { textContent: realm.name }), close), life];
  if (alive) {
    const [since, ruler, nature] = world.ruler(realm.id);
    const seat = world.seat(realm.id);
    const towns = world.towns.filter((t) => world.alive(t) && world.owner[t.cell] === realm.id).length;
    const ideas = realm.ideas.filter((i) => i[0] <= y).map((i) => world.meta.techNames[i[1]]);
    const rows = [
      ['Ruler', `${ruler}, ${world.meta.natures[nature]}, since ${since}`],
      ['Largest town', seat ? `${seat.name}, ${short(world.townPeople(seat.id))} people` : 'none'],
      ['People', `${short(world.realmPeople(realm.id))} in ${towns} ${towns === 1 ? 'town' : 'towns'}`],
      ['Knows', ideas.length ? ideas.join(', ') : 'fire and stone'],
    ];
    parts.push(el('dl', {}, ...rows.flatMap(([k, v]) => [el('dt', { textContent: k }), el('dd', { textContent: v })])));
  }
  const spark = el('canvas', { ariaLabel: `Population of ${realm.name} over time`, role: 'img' });
  box.replaceChildren(...parts, spark);
  box.hidden = false;
  sparkline(spark, world, realm, y);
}

function sparkline(canvas, world, realm, y) {
  const [w, h] = [canvas.clientWidth, canvas.clientHeight];
  [canvas.width, canvas.height] = [w * 2, h * 2];
  const ctx = canvas.getContext('2d');
  ctx.scale(2, 2);
  const end = realm.died < 0 ? 1200 : realm.died;
  const span = Math.max(1, end - realm.born - 1);
  const run = Array.from({ length: Math.max(2, end - realm.born) }, (_, i) => world.realmPeople(realm.id, realm.born + i));
  const top = Math.max(...run, 1);
  ctx.fillStyle = INKS[realm.colour];
  ctx.beginPath();
  ctx.moveTo(0, h);
  run.forEach((p, i) => ctx.lineTo((i / span) * w, h - (p / top) * (h - 3)));
  ctx.lineTo(w, h);
  ctx.fill();
  if (y >= realm.born && y < end) {
    ctx.fillStyle = getComputedStyle(document.body).color;
    ctx.fillRect(((y - realm.born) / span) * w - 1, 0, 2, h);
  }
}

function pick(side, realm) {
  picked = realm === null ? null : { side, realm };
  tell.stale = true;
  refresh();
}

// ---- looking around --------------------------------------------------------

const fingers = new Map();
let travelled = 0;
let pinch = 0;

function zoomAt(px, py, factor) {
  const v = views[0];
  const [x, y] = v.toCell(px, py);
  camera.zoom *= factor;
  camera.clamp();
  const [nx, ny] = v.toCell(px, py);
  camera.x += x - nx;
  camera.y += y - ny;
  camera.clamp();
  refresh();
}

function bindStage() {
  const stage = $('stage');
  const local = (e) => {
    const r = stage.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  /** Which history a point on the stage belongs to, and where within its view. */
  const side = (x, y) => {
    if (!b) return [0, x, y];
    if (stage.classList.contains('wipe')) return [x > (cut / 100) * stage.clientWidth ? 1 : 0, x, y];
    const host = $('view-b');
    const [ox, oy] = [host.offsetLeft, host.offsetTop];
    return x >= ox && y >= oy ? [1, x - ox, y - oy] : [0, x, y];
  };
  stage.addEventListener('pointerdown', (e) => {
    if (e.target.closest('button, #wipe') || !a) return;
    fingers.set(e.pointerId, local(e));
    travelled = 0;
    if (fingers.size === 2) stage.setPointerCapture(e.pointerId);
  });
  stage.addEventListener('pointermove', (e) => {
    const from = fingers.get(e.pointerId);
    if (!from) return;
    const to = local(e);
    travelled += Math.hypot(to[0] - from[0], to[1] - from[1]);
    fingers.set(e.pointerId, to);
    if (travelled > 5 && !stage.hasPointerCapture(e.pointerId)) stage.setPointerCapture(e.pointerId);
    if (fingers.size === 1) {
      camera.x -= (to[0] - from[0]) / views[0].scale;
      camera.y -= (to[1] - from[1]) / views[0].scale;
      camera.clamp();
      refresh();
    } else {
      const [p, r] = [...fingers.values()];
      const gap = Math.hypot(p[0] - r[0], p[1] - r[1]);
      if (pinch) zoomAt((p[0] + r[0]) / 2, (p[1] + r[1]) / 2, gap / pinch);
      pinch = gap;
    }
  });
  const lift = (e) => {
    if (!fingers.delete(e.pointerId)) return;
    pinch = 0;
    if (e.type === 'pointerup' && travelled < 6 && fingers.size === 0) {
      const [s, x, y] = side(...local(e));
      const realm = views[s].realmAt(x, y);
      pick(s, realm === NONE ? null : realm);
    }
  };
  stage.addEventListener('pointerup', lift);
  stage.addEventListener('pointercancel', lift);
  stage.addEventListener('wheel', (e) => {
    if (!a) return;
    e.preventDefault();
    const [, x, y] = side(...local(e));
    zoomAt(x, y, Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0016)));
  }, { passive: false });
  // One finger scrolls the page until the map is zoomed in; then it pans.
  stage.addEventListener('touchmove', (e) => {
    if (camera.zoom > 1.02 || e.touches.length > 1) e.preventDefault();
  }, { passive: false });
  for (const [id, f] of [['zoom-in', 1.6], ['zoom-out', 1 / 1.6]]) {
    $(id).onclick = () => zoomAt(views[0].width / 2, views[0].height / 2, f);
  }

  const wipe = $('wipe');
  const setCut = (v) => {
    cut = Math.min(98, Math.max(2, v));
    stage.style.setProperty('--cut', `${cut}%`);
    wipe.setAttribute('aria-valuenow', Math.round(cut));
  };
  wipe.addEventListener('pointerdown', (e) => wipe.setPointerCapture(e.pointerId));
  wipe.addEventListener('touchmove', (e) => e.preventDefault(), { passive: false });
  wipe.addEventListener('pointermove', (e) => {
    if (wipe.hasPointerCapture(e.pointerId)) setCut((local(e)[0] / stage.clientWidth) * 100);
  });
  wipe.addEventListener('keydown', (e) => {
    const step = { ArrowLeft: -4, ArrowRight: 4 }[e.key];
    if (step) {
      setCut(cut + step);
      e.stopPropagation();
      e.preventDefault();
    }
  });
}
let cut = 50;

// ---- dialogs ---------------------------------------------------------------

function slider(i, value, id) {
  const [, name, low, high] = RULES[i];
  const out = el('output', { textContent: value });
  const input = el('input', { type: 'range', min: 0, max: 31, value, id, oninput: () => (out.textContent = input.value) });
  input.dataset.rule = i;
  return el('div', { className: 'rule' }, el('label', { htmlFor: id, textContent: name }), out, input,
    el('span', { className: 'ends' }, el('span', { textContent: low }), el('span', { textContent: high })));
}
const levelsOf = (r = '') => RULES.map(([k]) => Number(r.match(new RegExp(`${k}(\\d+)`))?.[1] ?? 16));

function openRules() {
  $('rule-list').replaceChildren(...levelsOf(q.r).map((v, i) => slider(i, v, `rule-${i}`)));
  $('rules').returnValue = '';
  $('rules').showModal();
}
function closeRules() {
  if ($('rules').returnValue !== 'ok') return;
  const r = [...$('rule-list').querySelectorAll('input')].map((e, i) => (e.value === '16' ? '' : RULES[i][0] + e.value)).join('');
  open({ v: String(VERSION), s: q.s, r });
}

function openFork() {
  if (!a) return;
  pause();
  const from = Math.min(1199, Math.floor(year) + 1);
  const count = parseEdicts(q.e).length + parseEdicts(q.f).length;
  const now = (b ?? a).rulesAt(from);
  $('fork-title').textContent = `Change history from year ${from}`;
  $('fork').dataset.year = from;
  const full = count >= 8;
  const level = $('fork-level');
  const choose = (i) => {
    if (i === BUTTERFLY) {
      level.replaceChildren(el('p', { textContent: 'One child is born who otherwise would not have been. Nothing else changes. See how far it carries.' }));
    } else level.replaceChildren(slider(i, now[i] >= 16 ? 3 : 28, 'fork-value'));
  };
  const options = [[BUTTERFLY, 'One more child'], ...RULES.slice(2).map((r, i) => [i + 2, r[1]])];
  $('fork-list').replaceChildren(...options.map(([i, name], n) => {
    const input = el('input', { type: 'radio', name: 'what', value: i, checked: n === 0, onchange: () => choose(i) });
    return el('label', {}, input, name);
  }));
  choose(BUTTERFLY);
  if (full) level.replaceChildren(el('p', { textContent: 'This world already carries eight changes, which is as many as a link can hold.' }));
  $('fork').querySelector('[value=ok]').disabled = full;
  $('fork').returnValue = '';
  $('fork').showModal();
}
function closeFork() {
  if ($('fork').returnValue !== 'ok') return;
  const rule = Number($('fork-list').querySelector(':checked').value);
  const from = $('fork').dataset.year;
  const edict = rule === BUTTERFLY ? `${from}b` : `${from}${RULES[rule][0]}${$('fork-value').value}`;
  open({ ...q, f: [q.f, edict].filter(Boolean).join('.') }, { keepA: true });
}

function openShare() {
  if (!a) return;
  pause();
  $('link-year').checked = false;
  $('link-year-n').textContent = Math.floor(year);
  $('copy').textContent = 'Copy link';
  shareLink();
  $('share').showModal();
}
function shareLink() {
  const base = location.href.split('#')[0];
  $('link').value = `${base}#${writeLink(q)}${$('link-year').checked ? `&y=${Math.floor(year)}` : ''}`;
}

// ---- wiring ----------------------------------------------------------------

function bind() {
  bindStage();
  $('seed').addEventListener('input', () => ($('go').hidden = slug($('seed').value) === (q.s ?? '')));
  $('seed').addEventListener('focus', () => $('seed').select());
  $('seed-form').addEventListener('submit', (e) => {
    e.preventDefault();
    const s = slug($('seed').value);
    if (!s) {
      $('seed').setCustomValidity('Use at least one letter from a to z, or a digit.');
      $('seed').reportValidity();
      $('seed').setCustomValidity('');
      return;
    }
    $('seed').blur();
    open({ v: String(VERSION), s, r: q.r });
  });
  $('another').onclick = () => {
    const any = () => WORDS[Math.floor(Math.random() * WORDS.length)];
    open({ v: String(VERSION), s: `${any()}-${any()}`.slice(0, 24), r: q.r });
  };
  $('play').onclick = () => (playing ? pause() : play());
  $('scrub').addEventListener('input', () => {
    pause();
    $('caption').classList.remove('on');
    if (a) go(Number($('scrub').value));
  });
  $('all').onchange = () => ((tell.stale = true), refresh());
  $('open-rules').onclick = openRules;
  $('rules').onclose = closeRules;
  $('rules-reset').onclick = () => $('rule-list').querySelectorAll('input').forEach((i) => ((i.value = 16), i.oninput()));
  $('open-fork').onclick = openFork;
  $('fork').onclose = closeFork;
  $('layout').onchange = layout;
  $('keep').onclick = () => open(joinEdicts(q), { at: Math.floor(year) });
  $('drop').onclick = () => open({ ...q, f: '' }, { at: Math.floor(year), keepA: true });
  $('open-share').onclick = openShare;
  $('link-year').onchange = shareLink;
  $('copy').onclick = async () => {
    try {
      await navigator.clipboard.writeText($('link').value);
    } catch {
      $('link').select();
      document.execCommand('copy');
    }
    $('copy').textContent = 'Copied';
  };
  $('poster').onclick = async () => {
    $('poster').disabled = true;
    try {
      const { poster } = await import('./poster.js');
      const world = b ?? a;
      const blob = await poster(world, `The world in year ${Math.floor(year)}, and every realm’s share of humanity from first to last.`, $('link').value.replace(/^https?:\/\//, ''));
      const url = URL.createObjectURL(blob);
      el('a', { href: url, download: `seedfall-${world.meta.seed}.png` }).click();
      setTimeout(() => URL.revokeObjectURL(url), 10_000);
    } finally {
      $('poster').disabled = false;
    }
  };
  const repaint = () => {
    views.forEach((v) => v.palette());
    if (a) timeline.draw(a, b, apart);
    tell.stale = true;
    refresh();
  };
  $('night').onclick = () => {
    const theme = isNight() ? 'day' : 'night';
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem('seedfall-theme', theme);
    } catch { /* private windows may refuse; the choice just will not persist */ }
    repaint();
  };
  onSchemeChange(repaint);
  document.addEventListener('keydown', (e) => {
    if (e.target.closest('input:not([type=range]), select, dialog, button') || !a) return;
    if (e.key === ' ') {
      e.preventDefault();
      playing ? pause() : play();
    } else if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && e.target !== $('scrub')) {
      pause();
      go(Math.min(1200, Math.max(0, Math.floor(year) + (e.key === 'ArrowRight' ? 1 : -1) * (e.shiftKey ? 25 : 1))));
    }
  });
  new ResizeObserver(() => {
    if (a) timeline.draw(a, b, apart), refresh();
  }).observe($('stage'));
  addEventListener('popstate', () => {
    const { q: next, year: at } = readLink(location.hash);
    if (next.s) open(next, { at });
  });
  document.fonts.ready.then(() => a && (timeline.draw(a, b, apart), refresh()));
}

try {
  const saved = localStorage.getItem('seedfall-theme');
  if (saved) document.documentElement.dataset.theme = saved;
} catch { /* no stored theme */ }

try {
  views.push(new MapView($('view-a'), camera));
  bind();
  const { q: first, year: at } = readLink(location.hash);
  open(location.hash.length > 1 ? first : { v: String(VERSION), s: 'seedfall' }, { at });
} catch (e) {
  $('wait').className = 'failed';
  $('wait-text').textContent = e.message;
}

// For the browser tests.
window.seedfall = {
  get state() {
    return { ready: Boolean(a) && $('wait').className === 'done' && !$('open-fork').disabled, failed: $('wait').className === 'failed', year: Math.floor(year), playing, hash: a?.meta.hash, forkHash: b?.meta.hash, apart: apart && [...apart], zoom: camera.zoom, picked };
  },
  get world() {
    return a;
  },
  eventsIn: (from, to) => a.eventsIn(from, to),
};
