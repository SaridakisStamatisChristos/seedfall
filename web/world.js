// A finished history, and a cursor that can stand in any year of it.

export const W = 256;
export const H = 144;
export const N = W * H;
export const NONE = 65535;

export const KIND = {
  DAWN: 0, TOWN: 1, IDEA: 2, WAR: 3, CAPTURE: 4, RAZE: 5, PEACE: 6, FALL: 7, SPLIT: 8, CRISIS: 9,
  PLAGUE: 10, FAMINE: 11, RUIN: 12, WONDER: 13, EMPIRE: 14, RULER: 15, EDICT: 16, SICK: 17,
};

export class World {
  constructor(raw) {
    Object.assign(this, raw);
    const { meta } = raw;
    this.years = meta.years;
    const lay = (items, born, died) => {
      let at = 0;
      return items.map((it) => {
        const start = at;
        at += (died(it) < 0 ? this.years + 1 : died(it)) - born(it);
        return start;
      });
    };
    this.towns = meta.towns.map(([name, cell, born, died], id) => ({ id, name, cell, born, died }));
    this.realms = meta.realms.map((r, id) => ({ id, ...r }));
    this.townAt = lay(this.towns, (t) => t.born, (t) => t.died);
    this.realmAt = lay(this.realms, (r) => r.born, (r) => r.died);
    this.events = meta.events.map(([year, kind, weight, cell, realm, other, text], id) => ({
      id, year, kind, weight, cell, realm, other, text,
    }));
    // First event of each year, so any year's events are a slice.
    this.eventAt = new Uint32Array(this.years + 2).fill(this.events.length);
    for (let i = this.events.length - 1; i >= 0; i--) this.eventAt[this.events[i].year] = i;
    for (let y = this.years; y >= 0; y--) this.eventAt[y] = Math.min(this.eventAt[y], this.eventAt[y + 1]);
    this.owner = new Uint16Array(N).fill(NONE);
    this.changed = new Int16Array(N).fill(-999);
    this.year = -1;
    this.seek(0);
  }

  /** Walk the territory log, forwards or backwards, to the given year. */
  seek(year) {
    const { yearAt, delta, owner, changed } = this;
    while (this.year < year) {
      this.year++;
      for (let i = yearAt[this.year] * 3; i < yearAt[this.year + 1] * 3; i += 3) {
        owner[delta[i]] = delta[i + 2];
        changed[delta[i]] = this.year;
      }
    }
    while (this.year > year) {
      for (let i = yearAt[this.year + 1] * 3 - 3; i >= yearAt[this.year] * 3; i -= 3) {
        owner[delta[i]] = delta[i + 1];
        changed[delta[i]] = -999;
      }
      this.year--;
    }
  }

  alive(thing, year = this.year) {
    return thing.born <= year && (thing.died < 0 || thing.died > year);
  }
  townPeople(id, year = this.year) {
    const t = this.towns[id];
    return this.alive(t, year) ? this.townPop[this.townAt[id] + year - t.born] : 0;
  }
  realmPeople(id, year = this.year) {
    const r = this.realms[id];
    return this.alive(r, year) ? this.realmPop[this.realmAt[id] + year - r.born] : 0;
  }
  eventsIn(from, to) {
    const [first, last] = [Math.max(0, Math.ceil(from)), Math.min(this.years, Math.floor(to))];
    return this.events.slice(this.eventAt[first], this.eventAt[last + 1]);
  }
  /** The seat of a realm in a given year: its largest town. */
  seat(realm) {
    let best = null;
    let most = -1;
    for (const t of this.towns) {
      if (!this.alive(t) || this.owner[t.cell] !== realm) continue;
      const people = this.townPeople(t.id);
      if (people > most) [best, most] = [t, people];
    }
    return best;
  }
  ruler(realm, year = this.year) {
    return this.realms[realm].reigns.findLast((r) => r[0] <= year) ?? this.realms[realm].reigns[0];
  }
  /** Rule levels in force in a year, edicts included. */
  rulesAt(year) {
    const rules = [...this.meta.rules];
    for (const [y, rule, level] of this.meta.edicts) if (y <= year && rule < rules.length) rules[rule] = level;
    return rules;
  }

  /** The handful of facts that sum a world up. */
  facts() {
    const life = (r) => (r.died < 0 ? this.years : r.died) - r.born;
    const oldest = this.realms.reduce((a, b) => (life(b) > life(a) ? b : a));
    const peak = this.worldPop.reduce((best, p, y) => (p > this.worldPop[best] ? y : best), 0);
    const [, widest, widestYear] = this.meta.facts.widest;
    const { wars, feverDead } = this.meta.facts;
    return [
      ['Longest-lived realm', this.realms[oldest.id].name, `${life(oldest).toLocaleString('en')} years`],
      ['Widest realm', this.realms[widest]?.name ?? 'none', `in year ${widestYear}`],
      ['Most people alive', short(this.worldPop[peak]), `in year ${peak}`],
      ['Realms that rose', this.realms.length.toLocaleString('en'), `${this.realms.filter((r) => r.died < 0).length} still stand`],
      ['Wars', wars.toLocaleString('en'), `${short(feverDead)} died of plague`],
    ];
  }
}

export function short(n) {
  if (n >= 1e6) return `${(n / 1e6).toFixed(1)} million`;
  if (n >= 1e4) return `${Math.round(n / 1e3).toLocaleString('en')},000`;
  return Math.round(n).toLocaleString('en');
}

/** For two worlds, the share of held land that differs in every year (0..1). */
export function drift(a, b) {
  const out = new Float32Array(a.years + 1);
  const [ma, mb] = [new Uint16Array(N).fill(NONE), new Uint16Array(N).fill(NONE)];
  const [ka, kb] = [a, b].map((w) => w.realms.map((r) => r.key));
  const differs = new Uint8Array(N);
  const held = new Uint8Array(N);
  let [nDiffer, nHeld] = [0, 0];
  const recount = (i) => {
    const h = ma[i] !== NONE || mb[i] !== NONE ? 1 : 0;
    const d = h && ka[ma[i]] !== kb[mb[i]] ? 1 : 0;
    nHeld += h - held[i];
    nDiffer += d - differs[i];
    held[i] = h;
    differs[i] = d;
  };
  for (let y = 0; y <= a.years; y++) {
    for (const [w, map] of [[a, ma], [b, mb]]) {
      for (let i = w.yearAt[y] * 3; i < w.yearAt[y + 1] * 3; i += 3) {
        map[w.delta[i]] = w.delta[i + 2];
        recount(w.delta[i]);
      }
    }
    out[y] = nHeld ? nDiffer / nHeld : 0;
  }
  return out;
}
