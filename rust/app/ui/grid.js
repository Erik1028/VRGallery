'use strict';
/* The photo grid. Only the tiles near the screen exist; a tile that scrolls out is handed to the
   next photo that scrolls in, so a library of any size costs the same few dozen elements. */

const PICS = 'http://vrg.localhost';
const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

/** fmt.day_label: "2026-08-21" -> "Friday · August 21, 2026" */
function dayLabel(day) {
  const [y, m, d] = day.split('-').map(Number);
  if (!y || !m || !d) return day || 'Unknown day';
  const date = new Date(y, m - 1, d), now = new Date();
  const ago = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - date) / 864e5);
  const base = `${DAYS[date.getDay()]} · ${MONTHS[m - 1]} ${d}, ${y}`;
  return ago === 0 ? 'Today · ' + base : ago === 1 ? 'Yesterday · ' + base : base;
}
function monthLabel(day) {
  const [y, m] = day.split('-').map(Number);
  return m ? `${MONTHS[m - 1]} ${y}` : 'Unknown';
}

class Grid {
  constructor(scroll, canvas, { onOpen, onScroll }) {
    Object.assign(this, { scroll, canvas, onOpen, onScroll });
    this.rows = { ids: [], v: [], flags: [], rating: [], days: [] };
    this.level = 'all';
    this.want = 176;
    this.at = -1;              // the photo the keyboard is on
    this.live = new Map();     // index -> tile
    this.spare = [];
    this.heads = new Map();
    this.sections = [];
    this.lastTop = 0; this.lastTime = 0; this.speed = 0;
    scroll.addEventListener('scroll', () => this.queue(), { passive: true });
    new ResizeObserver(() => this.resize()).observe(scroll);
    canvas.addEventListener('click', e => {
      const t = e.target.closest('.tile');
      if (t) this.onOpen(t.index);
    });
  }

  /** New photos to show. `keep`: the same view changed underneath, so stay with the photo on top. */
  show(rows, keep) {
    const anchor = keep ? this.anchor() : null;
    const at = keep && this.at >= 0 ? this.rows.ids[this.at] : null;
    this.rows = rows;
    this.at = at === null ? -1 : rows.ids.indexOf(at);
    this.layout();
    if (anchor) this.restore(anchor); else this.scroll.scrollTop = 0;
    this.draw(true);
  }

  setLevel(level) { this.around(() => { this.level = level; }); }
  setSize(px) { this.around(() => { this.want = px; }); }
  resize() {
    if (this.scroll.clientWidth !== this.width || this.scroll.clientHeight !== this.height) this.around(() => {});
  }

  around(change) {
    const anchor = this.anchor();
    change();
    this.layout();
    this.restore(anchor);
    this.draw(true);
  }

  anchor() {
    const top = this.scroll.scrollTop;
    if (!this.rows.ids.length || top < 4) return null;
    const i = this.indexAt(top);
    return { id: this.rows.ids[i], index: i, off: top - this.place(i).y };
  }

  restore(a) {
    if (!a) return;
    let i = this.rows.ids.indexOf(a.id);
    if (i < 0) i = Math.min(a.index, this.rows.ids.length - 1);
    if (i >= 0) this.scroll.scrollTop = this.place(i).y + a.off;
  }

  layout() {
    const PAD = 16, GAP = 5, HEAD = this.level === 'all' ? 0 : 46;
    this.width = this.scroll.clientWidth;
    this.height = this.scroll.clientHeight;
    const w = Math.max(80, this.width - PAD * 2);
    this.cols = Math.max(1, Math.floor((w + GAP) / (this.want + GAP)));
    this.tw = (w - GAP * (this.cols - 1)) / this.cols;
    this.th = Math.round(this.tw * 9 / 16);
    this.step = this.th + GAP;
    this.pad = PAD; this.gap = GAP; this.headH = HEAD;

    const sections = [];
    let first = 0, y = this.level === 'all' ? PAD : 4;
    const add = (label, day, n) => {
      const rows = Math.ceil(n / this.cols);
      sections.push({ label, day, first, n, y, body: y + HEAD, end: y + HEAD + rows * this.step });
      y += HEAD + rows * this.step + (HEAD ? 6 : 0);
      first += n;
    };
    if (this.level === 'all') {
      if (this.rows.ids.length) add('', '', this.rows.ids.length);
    } else {
      const cut = this.level === 'months' ? 7 : 10;
      let key = null, n = 0, day = '';
      const flush = () => { if (n) add(cut === 7 ? monthLabel(day) : dayLabel(day), day, n); };
      for (const [d, c] of this.rows.days) {
        if (d.slice(0, cut) !== key) { flush(); key = d.slice(0, cut); n = 0; day = d; }
        n += c;
      }
      flush();
    }
    this.sections = sections;
    this.total = y + PAD;
    this.canvas.style.height = this.total + 'px';

    // the first photo of every day, for the timeline
    let i = 0;
    this.dayStarts = this.rows.days.map(([d, c]) => { const at = i; i += c; return [d, at]; });
  }

  /** The section a height falls in (binary search). */
  sectionAt(y) {
    let lo = 0, hi = this.sections.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.sections[mid].y <= y) lo = mid; else hi = mid - 1;
    }
    return lo;
  }
  sectionOf(i) {
    let lo = 0, hi = this.sections.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.sections[mid].first <= i) lo = mid; else hi = mid - 1;
    }
    return this.sections[lo];
  }
  place(i) {
    const s = this.sectionOf(i), k = i - s.first;
    return { x: this.pad + (k % this.cols) * (this.tw + this.gap), y: s.body + Math.floor(k / this.cols) * this.step };
  }
  /** The first photo of the row at a height. */
  indexAt(y) {
    const s = this.sections[this.sectionAt(y)];
    if (!s) return -1;
    const row = Math.max(0, Math.floor((y - s.body) / this.step));
    return s.first + Math.min(row * this.cols, s.n - 1);
  }
  dayOf(i) {
    let lo = 0, hi = this.dayStarts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (this.dayStarts[mid][1] <= i) lo = mid; else hi = mid - 1;
    }
    return this.dayStarts[lo] ? this.dayStarts[lo][0] : '';
  }

  queue() {
    if (!this.frame) this.frame = requestAnimationFrame(() => { this.frame = 0; this.draw(false); });
  }

  draw(all) {
    const top = this.scroll.scrollTop, now = performance.now();
    const moved = top - this.lastTop;
    this.speed = moved / Math.max(1, now - this.lastTime);
    this.lastTop = top; this.lastTime = now;
    // more is kept ready on the side we are heading to
    const ahead = this.height * 0.9, behind = this.height * 0.35;
    const from = top - (moved < 0 ? ahead : behind), to = top + this.height + (moved < 0 ? behind : ahead);

    const keep = new Set(), heads = new Set();
    for (let s = this.sectionAt(from); s < this.sections.length && this.sections[s].y < to; s++) {
      const sec = this.sections[s];
      if (sec.label) heads.add(s);
      const r0 = Math.max(0, Math.floor((from - sec.body) / this.step));
      const r1 = Math.min(Math.ceil(sec.n / this.cols) - 1, Math.floor((to - sec.body) / this.step));
      for (let k = r0 * this.cols; k < Math.min(sec.n, (r1 + 1) * this.cols); k++) keep.add(sec.first + k);
    }
    for (const [i, t] of this.live) if (all || !keep.has(i)) { this.live.delete(i); this.spare.push(t); }
    if (all) {
      // put every photo back on the tile that already shows it: nothing blinks on a refresh
      const by = new Map();
      this.spare = this.spare.filter(t => { if (t.isConnected && !by.has(t.src)) { by.set(t.src, t); return false; } return true; });
      for (const i of keep) {
        const t = by.get(this.src(i));
        if (t) { by.delete(t.src); this.fill(t, i); }
      }
      this.spare.push(...by.values());
    }
    for (const i of keep) if (!this.live.has(i)) this.fill(this.spare.pop() || this.make(), i);
    // unused tiles wait out of sight, a few of them; the rest go
    for (const t of this.spare) t.style.display = 'none';
    while (this.spare.length > 60) this.spare.pop().remove();

    for (const [s, h] of this.heads) if (all || !heads.has(s)) { h.remove(); this.heads.delete(s); }
    for (const s of heads) if (!this.heads.has(s)) {
      const sec = this.sections[s], h = document.createElement('div'), n = document.createElement('em');
      h.className = 'head';
      h.style.cssText = `transform:translateY(${sec.y}px);height:${this.headH}px;left:${this.pad + 4}px;right:${this.pad}px`;
      h.append(sec.label, n);
      n.textContent = sec.n.toLocaleString('en');
      this.canvas.append(h);
      this.heads.set(s, h);
    }
    this.onScroll(top);
  }

  src(i) { return `${PICS}/t/${this.rows.ids[i]}?v=${this.rows.v[i]}`; }

  make() {
    const t = document.createElement('div'), img = document.createElement('img');
    t.className = 'tile';
    img.decoding = 'async';
    img.alt = '';
    img.onload = () => img.classList.add('in');
    t.img = img;
    t.append(img);
    for (const c of ['f', 'p', 'n']) { const b = document.createElement('i'); b.className = c; t.append(b); }
    this.canvas.append(t);
    return t;
  }

  fill(t, i) {
    const { x, y } = this.place(i), f = this.rows.flags[i], src = this.src(i);
    t.index = i;
    t.style.cssText = `transform:translate(${x}px,${y}px);width:${this.tw}px;height:${this.th}px`;
    t.className = 'tile' + (f & 1 ? ' fav' : '') + (f & 2 ? ' vid' : '') + (f & 4 ? ' new' : '') + (i === this.at ? ' at' : '');
    if (t.src !== src) {
      t.src = src;
      t.img.classList.remove('in');
      if (f & 2) t.img.removeAttribute('src'); else t.img.src = src;
    }
    this.live.set(i, t);
  }

  /** Put the keyboard on a photo and bring it into view. */
  select(i, centre) {
    if (i < 0 || i >= this.rows.ids.length) return;
    const old = this.live.get(this.at);
    if (old) old.classList.remove('at');
    this.at = i;
    const y = this.place(i).y, top = this.scroll.scrollTop;
    if (centre && (y < top || y + this.th > top + this.height)) this.scroll.scrollTop = y - (this.height - this.th) / 2;
    else if (y - this.headH < top) this.scroll.scrollTop = Math.max(0, y - this.headH - this.pad);
    else if (y + this.th > top + this.height) this.scroll.scrollTop = y + this.th - this.height + this.pad;
    this.draw(false);
    const t = this.live.get(i);
    if (t) t.classList.add('at');
  }

  key(k) {
    const n = this.rows.ids.length;
    if (!n) return false;
    const page = Math.max(1, Math.floor(this.height / this.step)) * this.cols;
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -this.cols, ArrowDown: this.cols, PageUp: -page, PageDown: page }[k];
    if (k === 'Home') this.select(0);
    else if (k === 'End') this.select(n - 1);
    else if (by) this.select(this.at < 0 ? Math.max(0, this.indexAt(this.scroll.scrollTop)) : Math.min(n - 1, Math.max(0, this.at + by)));
    else if (k === 'Enter' && this.at >= 0) this.onOpen(this.at);
    else return false;
    return true;
  }

  /** Where a photo is on screen, for the viewer to grow out of. */
  rect(i) {
    const t = this.live.get(i);
    return t ? t.getBoundingClientRect() : null;
  }
}

/** The dates down the right edge: where you are, and a way to jump. */
class Rail {
  constructor(el, grid, body) {
    Object.assign(this, { el, grid, body });
    this.ticks = el.querySelector('#ticks'); this.now = el.querySelector('#now'); this.bubble = el.querySelector('#bubble');
    const jump = e => {
      const y = this.clampY(e.clientY);
      grid.scroll.scrollTop = y / this.h * this.range();
      this.point(y);
    };
    el.addEventListener('pointerdown', e => { el.setPointerCapture(e.pointerId); el.classList.add('drag'); jump(e); });
    el.addEventListener('pointermove', e => { if (el.classList.contains('drag')) jump(e); else this.point(this.clampY(e.clientY)); });
    for (const x of ['pointerup', 'pointercancel']) el.addEventListener(x, () => el.classList.remove('drag'));
    el.addEventListener('wheel', e => { grid.scroll.scrollTop += e.deltaY; }, { passive: true });
    new ResizeObserver(() => this.build()).observe(el);
  }
  get h() { return Math.max(1, this.el.clientHeight); }
  range() { return Math.max(1, this.grid.total - this.grid.height); }
  clampY(y) { return Math.min(this.h, Math.max(0, y - this.el.getBoundingClientRect().top)); }

  build() {
    const g = this.grid, out = [];
    let year = '', month = '', last = -99;
    this.el.style.visibility = g.total > g.height ? '' : 'hidden';
    for (const [day, i] of g.dayStarts || []) {
      const ym = day.slice(0, 7);
      if (ym === month || !g.sections.length) continue;
      month = ym;
      const y = Math.min(this.h - 9, Math.max(9, g.place(i).y / this.range() * this.h)), isYear = day.slice(0, 4) !== year;
      // a year may push out the month before it; a month only takes free room
      if (y - last < 17) { if (!isYear || !out.length || out[out.length - 1].y) continue; out.pop(); }
      year = day.slice(0, 4); last = y;
      out.push({ at: y, y: isYear, text: isYear ? year : (MONTHS[+day.slice(5, 7) - 1] || '').slice(0, 3) });
    }
    this.ticks.replaceChildren(...out.map(t => {
      const s = document.createElement('span');
      s.textContent = t.text; s.style.top = t.at + 'px';
      if (t.y) s.className = 'y';
      return s;
    }));
    this.follow(g.scroll.scrollTop);
  }
  follow(top) {
    const y = Math.min(1, top / this.range()) * this.h;
    this.now.style.transform = `translateY(${y}px)`;
    // flying through the years: say where we are
    const fast = Math.abs(this.grid.speed) > 6;
    if (fast) { this.body.classList.add('fast'); clearTimeout(this.calm); this.calm = setTimeout(() => this.body.classList.remove('fast'), 500); }
    if (this.body.classList.contains('fast') && !this.el.matches(':hover')) this.point(y);
  }
  point(y) {
    const g = this.grid;
    if (!g.rows.ids.length) return;
    const i = g.indexAt(y / this.h * this.range() + g.height * y / this.h);
    this.bubble.textContent = monthLabel(g.dayOf(Math.max(0, i)));
    this.bubble.style.transform = `translateY(${Math.min(this.h - 16, Math.max(16, y))}px)`;
  }
}
