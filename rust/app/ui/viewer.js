'use strict';
/* One photo, large. The thumbnail stands in until the real file is decoded, then they swap in place. */

const INSTANCES = { public: 'Public', 'friends+': 'Friends+', friends: 'Friends', 'invite+': 'Invite+', invite: 'Invite', group: 'Group', 'group+': 'Group+', 'group-members': 'Group members' };
const REGIONS = { eu: 'Europe', us: 'US East', use: 'US East', usw: 'US West', usx: 'US', jp: 'Japan' };
const SOURCES = { vrchat: "VRChat's own metadata", vrcx: 'VRCX metadata', log: 'VRChat log' };

function humanSize(n) {
  for (const u of ['B', 'KB', 'MB', 'GB', 'TB']) {
    if (n < 1024 || u === 'TB') return u === 'B' ? `${n} B` : `${n.toFixed(1)} ${u}`;
    n /= 1024;
  }
}
/** fmt.dt_label */
function whenLabel(iso) {
  const day = iso.slice(0, 10), [y, m, d] = day.split('-').map(Number);
  if (!m) return '';
  return `${DAYS[new Date(y, m - 1, d).getDay()]}, ${MONTHS[m - 1]} ${d}, ${y} · ${iso.slice(11, 16)}`;
}

class Viewer {
  constructor(el, { call, grid, onFilter, isMe }) {
    Object.assign(this, { el, call, grid, onFilter, isMe });
    const $ = id => el.querySelector('#' + id);
    this.stage = $('stage'); this.low = $('low'); this.full = $('full'); this.info = $('info'); this.when = $('when'); this.pos = $('pos');
    this.index = -1; this.turn = 0; this.ahead = new Map();
    this.w = this.h = 0; this.z = 1; this.x = this.y = 0;
    if (localStorage.info !== '0') el.classList.add('info');
    $('prev').onclick = () => this.go(-1);
    $('next').onclick = () => this.go(1);
    $('v-close').onclick = () => this.close();
    $('v-info').onclick = () => this.toggleInfo();
    $('v-reveal').onclick = () => call('reveal', { id: this.id });
    $('v-full').onclick = () => this.fullscreen();
    this.infoButton = $('v-info');
    this.infoButton.classList.toggle('on', el.classList.contains('info'));

    const s = this.stage;
    s.addEventListener('wheel', e => {
      e.preventDefault();
      if (e.target.tagName === 'VIDEO') return;
      if (e.ctrlKey || this.zoomed() || e.deltaY < 0) this.zoomAt(this.z * Math.exp(-e.deltaY * 0.0022), e.clientX, e.clientY);
    }, { passive: false });
    s.addEventListener('dblclick', e => {
      if (e.target.tagName === 'VIDEO') return;
      this.zoomAt(this.zoomed() ? this.fit : Math.max(this.fit * 2, 1 / devicePixelRatio), e.clientX, e.clientY, true);
    });
    let drag = null;
    s.addEventListener('pointerdown', e => {
      if (e.button || e.target.tagName === 'VIDEO') return;
      drag = { x: e.clientX - this.x, y: e.clientY - this.y, sx: e.clientX, sy: e.clientY };
      s.setPointerCapture(e.pointerId);
    });
    s.addEventListener('pointermove', e => {
      if (!drag || !this.zoomed()) return;
      s.classList.add('pan');
      this.x = e.clientX - drag.x; this.y = e.clientY - drag.y;
      this.apply();
    });
    for (const x of ['pointerup', 'pointercancel']) s.addEventListener(x, e => {
      // a plain click beside the photo closes it
      if (drag && x === 'pointerup' && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 4 && !this.inside(e.clientX, e.clientY)) this.close();
      drag = null; s.classList.remove('pan');
    });
    new ResizeObserver(() => { if (!this.closed()) this.refit(); }).observe(s);
    const wake = () => { el.classList.remove('idle'); clearTimeout(this.sleep); this.sleep = setTimeout(() => { if (!this.closed()) el.classList.add('idle'); }, 2500); };
    for (const x of ['pointermove', 'pointerdown', 'keydown']) el.addEventListener(x, wake);
    this.wake = wake;
  }

  closed() { return this.el.hidden; }
  zoomed() { return this.z > this.fit * 1.005; }
  inside(cx, cy) {
    const r = this.stage.getBoundingClientRect(), px = (cx - r.left - this.x) / this.z, py = (cy - r.top - this.y) / this.z;
    return px >= 0 && py >= 0 && px <= this.w && py <= this.h;
  }

  async open(i) {
    const first = this.closed(), from = first ? this.grid.rect(i) : null;
    const turn = ++this.turn;
    this.index = i;
    this.id = this.grid.rows.ids[i];
    const p = await this.call('photo', { id: this.id });
    if (turn !== this.turn || !p) return;
    this.el.hidden = false;
    this.wake();
    this.photo = p;
    this.pos.textContent = `${(i + 1).toLocaleString('en')} of ${this.grid.rows.ids.length.toLocaleString('en')}`;
    this.when.textContent = whenLabel(p.taken);
    this.details(p);
    this.dropVideo();
    this.w = p.width || 1920; this.h = p.height || 1080;
    this.full.style.visibility = 'hidden';
    this.low.style.visibility = p.video ? 'hidden' : '';
    if (p.video) this.playVideo();
    else {
      this.low.src = this.grid.src(i);
      this.refit(true);
      if (from && !matchMedia('(prefers-reduced-motion: reduce)').matches) this.grow(from);
      this.sharp(turn, i);
    }
  }

  /** The real file: decoded off to the side, then shown over the thumbnail. */
  async sharp(turn, i) {
    const pic = this.fetch(i);
    try { await pic.decode(); } catch { return; }
    if (turn !== this.turn) return;
    // the element that did the decoding goes on screen itself: a second one would decode again
    pic.id = 'full'; pic.alt = ''; pic.draggable = false;
    if (pic !== this.full) { this.full.replaceWith(pic); this.full = pic; }
    if (pic.naturalWidth !== this.w || pic.naturalHeight !== this.h) {
      this.w = pic.naturalWidth; this.h = pic.naturalHeight; this.refit();
    } else this.apply();
    pic.style.visibility = '';
    // the neighbours next, the way we are going first
    for (const k of [i + (this.dir || 1), i - (this.dir || 1)]) if (k >= 0 && k < this.grid.rows.ids.length && !(this.grid.rows.flags[k] & 2)) this.fetch(k).decode().catch(() => {});
    for (const [k, im] of this.ahead) if (Math.abs(k - i) > 1) { if (im !== this.full) im.src = ''; this.ahead.delete(k); }
  }
  fetch(i) {
    const src = `${PICS}/f/${this.grid.rows.ids[i]}?v=${this.grid.rows.v[i]}`;
    let im = this.ahead.get(i);
    if (!im || im.src !== src) { im = new Image(); im.src = src; this.ahead.set(i, im); }
    return im;
  }

  playVideo() {
    const v = document.createElement('video');
    v.controls = v.autoplay = true;
    v.src = `${PICS}/f/${this.id}`;
    v.onloadedmetadata = () => { this.w = v.videoWidth; this.h = v.videoHeight; this.refit(true); };
    this.video = v;
    this.stage.append(v);
    this.refit(true);
  }
  dropVideo() {
    if (!this.video) return;
    this.video.pause(); this.video.removeAttribute('src'); this.video.load(); this.video.remove();
    this.video = null;
  }

  refit(reset) {
    const was = this.zoomed(), r = this.stage.getBoundingClientRect();
    this.fit = Math.min(r.width / this.w, r.height / this.h, Math.max(1, 1 / devicePixelRatio));
    if (reset || !was) this.z = this.fit;
    this.apply();
  }
  apply() {
    const r = this.stage.getBoundingClientRect(), w = this.w * this.z, h = this.h * this.z;
    this.x = w <= r.width ? (r.width - w) / 2 : Math.min(0, Math.max(r.width - w, this.x));
    this.y = h <= r.height ? (r.height - h) / 2 : Math.min(0, Math.max(r.height - h, this.y));
    for (const im of [this.low, this.full]) {
      im.style.width = this.w + 'px'; im.style.height = this.h + 'px';
      im.style.transform = `translate(${this.x}px,${this.y}px) scale(${this.z})`;
    }
    if (this.video) Object.assign(this.video.style, { width: w + 'px', height: h + 'px', transform: `translate(${this.x}px,${this.y}px)` });
    this.stage.classList.toggle('zoomed', this.zoomed());
  }
  zoomAt(z, cx, cy, smooth) {
    const r = this.stage.getBoundingClientRect(), px = cx - r.left, py = cy - r.top;
    z = Math.min(Math.max(z, this.fit), Math.max(4, this.fit * 4));
    this.x = px - (px - this.x) * z / this.z;
    this.y = py - (py - this.y) * z / this.z;
    this.z = z;
    if (smooth) for (const im of [this.low, this.full]) {
      im.style.transition = 'transform .22s cubic-bezier(.22,.9,.3,1)';
      setTimeout(() => { im.style.transition = ''; }, 240);
    }
    this.apply();
  }
  /** Out of its tile. */
  grow(from) {
    const r = this.stage.getBoundingClientRect(), s = Math.max(from.width / this.w, from.height / this.h);
    const x = from.left - r.left + (from.width - this.w * s) / 2, y = from.top - r.top + (from.height - this.h * s) / 2;
    this.low.animate([{ transform: `translate(${x}px,${y}px) scale(${s})` }, { transform: this.low.style.transform }],
      { duration: 240, easing: 'cubic-bezier(.22,.9,.3,1)' });
  }

  go(by) {
    const i = this.index + by;
    if (i < 0 || i >= this.grid.rows.ids.length) return;
    this.dir = by;
    this.open(i);
  }
  /** The photos changed underneath: follow this one, or close if it is gone. */
  moved() {
    if (this.closed()) return;
    const i = this.grid.rows.ids.indexOf(this.id);
    if (i < 0) return this.close();
    this.index = i;
    this.ahead.clear();
    this.pos.textContent = `${(i + 1).toLocaleString('en')} of ${this.grid.rows.ids.length.toLocaleString('en')}`;
  }
  close() {
    if (this.closed()) return;
    this.turn++;
    this.dropVideo();
    this.el.hidden = true;
    if (document.fullscreenElement) document.exitFullscreen();
    for (const im of this.ahead.values()) if (im !== this.full) im.src = '';
    this.ahead.clear();
    this.full.removeAttribute('src');
    this.grid.select(this.index, true);
    this.grid.scroll.focus({ preventScroll: true });
  }
  toggleInfo() {
    const on = this.el.classList.toggle('info');
    localStorage.info = on ? '1' : '0';
    this.infoButton.classList.toggle('on', on);
  }
  fullscreen() { if (document.fullscreenElement) document.exitFullscreen(); else this.el.requestFullscreen(); }

  key(e) {
    const mid = this.stage.getBoundingClientRect(), cx = mid.left + mid.width / 2, cy = mid.top + mid.height / 2;
    const act = {
      Escape: () => this.close(), ArrowLeft: () => this.go(-1), ArrowRight: () => this.go(1),
      Home: () => this.open(0), End: () => this.open(this.grid.rows.ids.length - 1),
      i: () => this.toggleInfo(), f: () => this.fullscreen(),
      '+': () => this.zoomAt(this.z * 1.35, cx, cy, true), '-': () => this.zoomAt(this.z / 1.35, cx, cy, true), 0: () => this.zoomAt(this.fit, cx, cy, true),
      ' ': () => { if (this.video) this.video.paused ? this.video.play() : this.video.pause(); else this.go(1); },
    }[e.key.length === 1 ? e.key.toLowerCase() : e.key];
    if (act) { this.wake(); act(); }
    return !!act;
  }

  /** Names come from other people's profiles: only ever set as text. */
  details(p) {
    const out = [];
    const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text) n.textContent = text; return n; };
    const part = (title, ...nodes) => out.push(el('h2', '', title), ...nodes);
    const filter = f => () => { this.close(); this.onFilter(f); };
    const chips = (list, make) => { const row = el('div', 'row'); for (const x of list) { const b = el('button', 'chip', x.name || x); if (this.isMe(x)) { b.classList.add('me'); b.textContent = x + ' · you'; } b.onclick = filter(make(x)); row.append(b); } return row; };

    if (p.world) {
      const w = el('button', 'big', p.world);
      w.title = 'Every photo from this world';
      w.onclick = filter({ world_id: p.world_id, label: p.world });
      part('World', w);
      if (SOURCES[p.source]) out.push(el('p', '', 'source: ' + SOURCES[p.source]));
      if (INSTANCES[p.instance]) out.push(el('p', /public|^group$|^group\+$/.test(p.instance) ? '' : 'lock', `${INSTANCES[p.instance]} instance` + (p.region ? '  ·  ' + (REGIONS[p.region] || p.region.toUpperCase()) : '')));
      if (p.world_id) { const a = el('button', 'link', 'Open on vrchat.com'); a.onclick = () => this.call('open_world', { id: p.id }); out.push(a); }
    } else part('World', el('p', '', 'Not recorded for this photo'));
    part('Taken', el('p', '', whenLabel(p.taken)));
    if (p.author && !this.isMe(p.author)) out.push(el('p', '', 'by ' + p.author));
    if (p.rating || p.favorite) part('Rating', el('p', 'stars', '★'.repeat(p.rating) + (p.favorite ? ' ♥' : '')));
    if (p.avatar) part('Worn', chips([p.avatar], x => ({ avatar: x, label: x })));
    if (p.players.length) part(`Who was there · ${p.players.length}`, chips(p.players, x => ({ person: x, label: x })));
    if (p.tags.length) part('Tagged', chips(p.tags, x => ({ person: x, label: x })));
    if (p.albums.length) part('Albums', chips(p.albums, x => ({ album_id: x.id, label: x.name })));
    part('File', el('p', '', (p.width ? `${p.width}×${p.height}  ·  ` : '') + humanSize(p.size)), el('p', '', p.name));
    if (p.fresh) out.push(el('p', '', 'New on disk: VR Gallery has not indexed it yet.'));
    this.info.replaceChildren(...out);
    this.info.scrollTop = 0;
  }
}
