'use strict';
/* Photos one after the other over the whole screen. Uses invoke, PICS, grid and viewer from app.js. */

const show = {
  el: document.getElementById('show'), on: false,
  get images() { return this.el.querySelectorAll('img'); },

  /** From a list as the grid has it; recordings are left out. */
  async start(rows, i = 0) {
    const l = rows.ids.map((id, k) => ({ id, src: `${PICS}/f/${id}?v=${rows.v[k]}`, k })).filter(p => !(rows.flags[p.k] & 2));
    if (!l.length) return say('There are no photos to show here.');
    this.photos = l; this.at = Math.max(0, l.findIndex(p => p.k >= i)); this.paused = false; this.bad = 0;
    this.secs = (await invoke('settings')).slideshow_secs;
    this.on = true;
    this.el.hidden = false;
    this.el.focus();
    this.full = !document.fullscreenElement;
    // started from the tray there was no click in the page, and only a click may fill the screen
    if (this.full) document.documentElement.requestFullscreen().catch(() => { if (this.on) { this.whole = true; win.setFullscreen(true); } });
    this.awake();
    this.turn(0);
  },
  /** The favorites, or everything when there are none. */
  async favorites() {
    let rows = await invoke('query', { filter: { favorites: true, sort_asc: false } });
    if (!rows.ids.length) rows = await invoke('query', { filter: { sort_asc: false } });
    this.start(rows);
  },
  stop() {
    if (!this.on) return;
    this.on = false;
    clearTimeout(this.next); clearTimeout(this.sleep);
    this.el.hidden = true;
    for (const im of this.images) { im.removeAttribute('src'); im.className = ''; }
    if (this.full && document.fullscreenElement) document.exitFullscreen();
    if (this.whole) { this.whole = false; win.setFullscreen(false); }
    if (!viewer.closed()) { const i = grid.rows.ids.indexOf(this.photos[this.at].id); if (i >= 0) viewer.open(i); }
  },

  /** The next one is decoded behind the one on screen, then fades in over it. */
  async turn(by) {
    clearTimeout(this.next);
    const n = this.photos.length, ask = this.asked = {};
    this.at = (this.at + by + n) % n;
    const p = this.photos[this.at], [back, front] = this.images, about = invoke('photo', { id: p.id });
    back.className = ''; back.src = p.src;
    const ok = await back.decode().then(() => true, () => false);
    if (!this.on || ask !== this.asked) return;
    if (!ok) {                                 // a file that is gone does not end the show, unless all are
      if (++this.bad < n) return this.turn(by || 1);
      this.stop();
      return say('The photos could not be read.', { bad: true });
    }
    this.bad = 0;
    front.after(back);                         // what comes last lies on top
    back.getBoundingClientRect();
    back.className = 'in';
    const x = await about;
    if (!this.on || ask !== this.asked) return;
    this.el.querySelector('p').textContent = x ? [x.world, x.taken && dayLabel(x.day)].filter(Boolean).join('  ·  ') : '';
    this.wait();
  },
  wait() {
    clearTimeout(this.next);
    this.el.querySelector('em').textContent = this.paused ? 'Paused' : '';
    if (!this.paused && this.photos.length > 1) this.next = setTimeout(() => this.turn(1), this.secs * 1000);
  },
  awake() {
    this.el.classList.remove('idle');
    clearTimeout(this.sleep);
    this.sleep = setTimeout(() => this.el.classList.add('idle'), 1800);
  },
  key(e) {
    const k = e.key;
    if (k === 'Escape' || k.toLowerCase() === 'q' || k === 'F11') this.stop();
    else if (k === ' ') { this.paused = !this.paused; this.wait(); }
    else if (k === 'ArrowRight' || k === 'ArrowDown') this.turn(1);
    else if (k === 'ArrowLeft' || k === 'ArrowUp') this.turn(-1);
    else return;
    e.preventDefault();
  },
};
show.el.addEventListener('pointermove', () => show.awake());
show.el.addEventListener('dblclick', () => show.stop());
show.el.addEventListener('contextmenu', () => show.stop());
// Esc in full screen belongs to the web view: it leaves, and we only hear about it
document.addEventListener('fullscreenchange', () => { if (show.on && show.full && !document.fullscreenElement) show.stop(); });
