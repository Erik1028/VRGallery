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
    this.boxes = $('names'); this.naming = false; this.draft = null; this.redraw = '';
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
    const under = (b, fn) => { const r = b.getBoundingClientRect(); fn(r.left, r.bottom + 6); };
    $('v-heart').onclick = () => act.favorite([this.id]);
    $('v-tag').onclick = () => this.name(!this.naming);
    $('v-album').onclick = e => under(e.currentTarget, (x, y) => act.albums([this.id], x, y));
    $('v-copy').onclick = () => act.copy([this.id]);
    $('v-trash').onclick = () => act.recycle([this.id]);
    $('v-send').onclick = e => under(e.currentTarget, (x, y) => act.sending(this.photo, x, y));
    $('v-play').onclick = () => show.start(this.grid.rows, this.index);
    this.heartButton = $('v-heart'); this.tagButton = $('v-tag');
    this.infoButton = $('v-info');
    this.infoButton.classList.toggle('on', el.classList.contains('info'));

    const s = this.stage;
    s.addEventListener('wheel', e => {
      e.preventDefault();
      if (e.target.tagName === 'VIDEO') return;
      if (e.ctrlKey || this.zoomed() || e.deltaY < 0) this.zoomAt(this.z * Math.exp(-e.deltaY * 0.0022), e.clientX, e.clientY);
    }, { passive: false });
    s.addEventListener('dblclick', e => {
      if (e.target.tagName === 'VIDEO' || this.naming) return;
      this.zoomAt(this.zoomed() ? this.fit : Math.max(this.fit * 2, 1 / devicePixelRatio), e.clientX, e.clientY, true);
    });
    let drag = null;
    s.addEventListener('pointerdown', e => {
      if (e.button || e.target.tagName === 'VIDEO') return;
      drag = { x: e.clientX - this.x, y: e.clientY - this.y, sx: e.clientX, sy: e.clientY, naming: this.naming && this.inside(e.clientX, e.clientY) };
      s.setPointerCapture(e.pointerId);
    });
    s.addEventListener('pointermove', e => {
      if (!drag) { const t = this.hit(e.clientX, e.clientY); for (const b of this.boxes.children) b.classList.toggle('near', b === t); s.classList.toggle('named', !!t); return; }
      if (drag.naming) return this.sketch(drag, e);
      if (!this.zoomed()) return;
      s.classList.add('pan');
      this.x = e.clientX - drag.x; this.y = e.clientY - drag.y;
      this.apply();
    });
    for (const x of ['pointerup', 'pointercancel']) s.addEventListener(x, e => {
      const still = drag && x === 'pointerup' && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) < 4, named = still && this.hit(e.clientX, e.clientY);
      if (named) this.nameMenu(named.tag, e.clientX, e.clientY);
      else if (this.draft) this.sketched(x === 'pointerup' && !still);
      // a plain click beside the photo closes it
      else if (still && !this.naming && !this.inside(e.clientX, e.clientY)) this.close();
      drag = null; s.classList.remove('pan');
    });
    s.addEventListener('contextmenu', e => { if (!this.closed()) act.menu([this.id], e.clientX, e.clientY); });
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
    this.heart(p.favorite);
    for (const b of ['v-send', 'v-play']) document.getElementById(b).hidden = p.video;
    this.name(false);
    this.names(p);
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
    Object.assign(this.boxes.style, { width: w + 'px', height: h + 'px', transform: `translate(${this.x}px,${this.y}px)` });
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
    this.renew();
  }
  /** The same photo, with whatever is known about it now. */
  async renew() {
    const turn = this.turn, p = await this.call('photo', { id: this.id });
    if (!p || turn !== this.turn || this.closed()) return;
    const y = this.info.scrollTop;
    this.photo = p;
    this.details(p);
    this.info.scrollTop = y;
    this.heart(p.favorite);
    if (!this.draft) this.names(p);
  }
  heart(on) { this.heartButton.classList.toggle('on', !!on); }

  /* ---- names in the frame: boxes in fractions of the picture */
  names(p) {
    this.boxes.replaceChildren(...p.tags.map(t => {
      let [x, y, w, h] = t.frame;
      if (!w || !h) { w = .08; h = w * this.w / this.h; x -= w / 2; y -= h / 2; }       // the oldest names are only a point
      const b = this.box([x, y, w, h], t.name);
      b.tag = t;
      return b;
    }));
  }
  box([x, y, w, h], name) {
    const b = document.createElement('div'), s = document.createElement('span');
    b.className = 'box';
    b.frame = [x, y, w, h];
    b.style.cssText = `left:${x * 100}%;top:${y * 100}%;width:${w * 100}%;height:${h * 100}%`;
    s.textContent = name;
    b.append(s);
    return b;
  }
  at(cx, cy) {
    const r = this.stage.getBoundingClientRect(), one = v => Math.min(1, Math.max(0, v));
    return [one((cx - r.left - this.x) / this.z / this.w), one((cy - r.top - this.y) / this.z / this.h)];
  }
  /** The smallest box under the pointer. */
  hit(cx, cy) {
    if (!this.boxes.children.length || !this.inside(cx, cy)) return null;
    const [x, y] = this.at(cx, cy), size = b => b.frame[2] * b.frame[3];
    return [...this.boxes.children].filter(b => b.tag && x >= b.frame[0] && y >= b.frame[1] && x <= b.frame[0] + b.frame[2] && y <= b.frame[1] + b.frame[3])
      .sort((a, b) => size(a) - size(b))[0] || null;
  }
  /** Draw a box around somebody. `redraw`: whose box it replaces. */
  name(on, redraw = '') {
    this.naming = on && !this.video && !(this.photo && this.photo.video);
    this.redraw = this.naming ? redraw : '';
    this.stage.classList.toggle('naming', this.naming);
    this.tagButton.classList.toggle('on', this.naming);
    if (this.draft) { this.draft.remove(); this.draft = null; }
    if (this.naming) say(redraw ? `Draw the new box for ${redraw}.` : 'Draw a box around somebody. T or Esc when done.');
  }
  sketch(from, e) {
    const [ax, ay] = this.at(from.sx, from.sy), [bx, by] = this.at(e.clientX, e.clientY);
    const next = this.box([Math.min(ax, bx), Math.min(ay, by), Math.abs(ax - bx), Math.abs(ay - by)], this.redraw);
    next.classList.add('draft');
    if (this.draft) this.draft.replaceWith(next); else this.boxes.append(next);
    this.draft = next;
  }
  async sketched(good) {
    const b = this.draft, id = this.id, r = b.getBoundingClientRect();
    const drop = () => { b.remove(); if (this.draft === b) this.draft = null; };
    if (!good || r.width < 12 || r.height < 12) return drop();
    const put = async name => {
      if (name) await this.call('tag', { id, name, frame: b.frame }).then(() => { if (this.redraw) this.name(false); }, tell);
      drop();
      if (this.id === id) this.renew();
    };
    if (this.redraw) return put(this.redraw);
    const w = await this.call('who', { id, frame: b.frame });
    if (this.draft !== b) return;
    const first = l => w.guess && l.includes(w.guess) ? [w.guess, ...l.filter(n => n !== w.guess)] : l;
    const row = n => ({ icon: 'person', text: n, strong: n === w.guess, act: () => { chosen = true; put(n); } });
    let chosen = false;
    pop.open(r.left, r.bottom + 6, [
      { head: w.guess ? `Looks like ${w.guess}` : 'Who is this?' },
      ...first(w.there).map(row), ...(w.there.length && w.often.length ? [null] : []), ...first(w.often).slice(0, 8).map(row), null,
      { icon: 'plus', text: 'Someone else…', act: async () => { chosen = true; put(await ask({ title: 'Who is this?', value: '', ok: 'Name' })); } },
    ]);
    // closed without a choice: the box goes too
    new MutationObserver((_, o) => { if (!pop.shown) { o.disconnect(); setTimeout(() => { if (!chosen) drop(); }); } }).observe(pop.el, { attributes: true, attributeFilter: ['hidden'] });
  }
  nameMenu(t, x, y) {
    const id = this.id;
    pop.open(x, y, [
      { head: t.name },
      { icon: 'photos', text: `Photos with ${t.name}`, act: () => { this.close(); this.onFilter({ person: t.name, label: t.name }); } },
      { icon: 'pen', text: 'Redraw the box', act: () => this.name(true, t.name) },
      { icon: 'trash', text: 'Remove the name', danger: true, act: () => this.call('untag', { id, name: t.name })
        .then(() => say(`${t.name} is no longer named here.`, { undo: () => this.call('tag', { id, name: t.name, frame: t.frame }).catch(tell) }), tell) },
    ]);
  }

  close() {
    if (this.closed()) return;
    this.name(false);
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
  fullscreen() { if (document.fullscreenElement) document.exitFullscreen(); else document.documentElement.requestFullscreen(); }

  key(e) {
    const mid = this.stage.getBoundingClientRect(), cx = mid.left + mid.width / 2, cy = mid.top + mid.height / 2;
    const act = {
      Escape: () => this.naming ? this.name(false) : this.close(), ArrowLeft: () => this.go(-1), ArrowRight: () => this.go(1),
      Home: () => this.open(0), End: () => this.open(this.grid.rows.ids.length - 1),
      i: () => this.toggleInfo(), t: () => this.name(!this.naming), F11: () => this.fullscreen(),
      '+': () => this.zoomAt(this.z * 1.35, cx, cy, true), '-': () => this.zoomAt(this.z / 1.35, cx, cy, true), '*': () => this.zoomAt(this.fit, cx, cy, true),
      ' ': () => { if (this.video) this.video.paused ? this.video.play() : this.video.pause(); else this.go(1); },
    }[e.key.length === 1 ? e.key.toLowerCase() : e.key];
    if (act) { this.wake(); act(); }
    return !!act;
  }

  /** Names come from other people's profiles: only ever set as text. */
  details(p) {
    const out = [];
    const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text) n.textContent = text; return n; };
    const part = (title, ...nodes) => { const h = el('h2'); h.append(el('span', '', title)); out.push(h, ...nodes); };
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
    part('Rating', stars(p.rating, n => act.rate([p.id], n)));
    if (p.avatar) part('Worn', chips([p.avatar], x => ({ avatar: x, label: x })));
    if (p.players.length) part(`Who was there · ${p.players.length}`, chips(p.players, x => ({ person: x, label: x })));
    if (p.tags.length) {
      const row = chips(p.tags.map(t => t.name), x => ({ person: x, label: x }));
      [...row.children].forEach((c, i) => { for (const [on, ev] of [[true, 'pointerenter'], [false, 'pointerleave']]) c.addEventListener(ev, () => this.boxes.children[i]?.classList.toggle('near', on)); });
      part('Named in the photo', row);
    }
    if (p.albums.length) part('Albums', chips(p.albums, x => ({ album_id: x.id, label: x.name })));
    part('File', el('p', '', (p.width ? `${p.width}×${p.height}  ·  ` : '') + humanSize(p.size)), el('p', '', p.name));
    if (p.fresh) out.push(el('p', '', 'New on disk: VR Gallery has not indexed it yet.'));
    this.info.replaceChildren(...out);
    this.info.scrollTop = 0;
  }
}
