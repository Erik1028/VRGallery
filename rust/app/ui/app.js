'use strict';
const { invoke } = window.__TAURI__.core;
const win = window.__TAURI__.window.getCurrentWindow();
const $ = id => document.getElementById(id);
const ACCENTS = { vrblue: ['#3d8bff', '#5ad4ff'], green: ['#34d97a', '#8ae05e'], mint: ['#3be0a0', '#2ac0e0'], orchid: ['#c064ff', '#ff6b9e'], amber: ['#ffb04a', '#ff7a59'] };

let info = null, filter = {}, asked = 0;
const isMe = name => !!info && info.self_names.includes(name);
const grid = new Grid($('scroll'), $('canvas'), {
  onOpen: i => { grid.select(i); viewer.open(i); }, onScroll: top => rail.follow(top), onPick: () => act.bar(),
  onHeart: i => act.favorite([grid.rows.ids[i]]), onDrag: ids => act.drag(ids), onMenu: (ids, x, y) => act.menu(ids, x, y),
});
const rail = new Rail($('rail'), grid, $('body'));
const viewer = new Viewer($('view'), { call: invoke, grid, isMe, onFilter: f => go(f) });

/** Look at something else. `label` is what the chip says. */
function go(f) {
  filter = { ...f };
  $('search').value = filter.text || '';
  load(false);
}

async function load(keep) {
  const turn = ++asked, { label, ...f } = filter;
  const rows = await invoke('query', { filter: { ...f, sort_asc: localStorage.sort === 'asc' } });
  if (turn !== asked) return;
  for (const [was, now] of rows.became) {     // new photos got their place in the library
    const i = grid.rows.ids.indexOf(was);
    if (i >= 0) grid.rows.ids[i] = now;
    if (grid.sel.delete(was)) grid.sel.add(now);
    if (viewer.id === was) viewer.id = now;
  }
  grid.pickOnly = !!filter.deleted;           // the files are in the bin: nothing to open
  $('canvas').classList.toggle('binned', !!filter.deleted);
  grid.show(rows, keep);
  rail.build();
  viewer.moved();
  head();
}

function head() {
  const a = info.albums.find(x => x.id === filter.album_id);
  const main = !filter.world_id && !filter.person && !filter.avatar;
  $('title').textContent = a ? a.name : filter.deleted ? 'Recently deleted' : filter.favorites ? 'Favorites' : filter.media === 'video' ? 'Videos' : 'Photos';
  for (const b of document.querySelectorAll('nav button')) b.classList.toggle('on', main && b.is());
  const c = $('chips');
  c.replaceChildren();
  c.hidden = main && !filter.text;
  if (!c.hidden) {
    const say = document.createElement('button');
    say.className = 'chip';
    say.textContent = (main ? `“${filter.text}”` : filter.label) + `  ·  ${grid.rows.ids.length.toLocaleString('en')}`;
    say.insertAdjacentHTML('beforeend', '<svg class="i" viewBox="0 0 24 24"><use href="#i-close"/></svg>');
    say.title = 'Back to all photos';
    say.onclick = () => go({});
    c.append(say);
  }
  const none = !grid.rows.ids.length, bad = info.status && info.status !== 'ok';
  $('empty').hidden = !none || !info.status;
  $('empty').children[0].textContent = bad ? 'The library could not be opened' : info.photos ? 'No photos here' : 'No photos yet';
  $('empty').children[1].textContent = bad ? info.status : info.photos ? 'Nothing matches what you are looking for.' : 'Take one in VRChat and it shows up by itself.';
}

function nav(box, items) {
  // the same list with other numbers: the buttons stay, one may be under the pointer
  const same = JSON.stringify(items.map(([icon, text, , f]) => [icon, text, f]));
  if (box.same === same) return items.forEach(([, , count], i) => { box.children[i].lastChild.textContent = count.toLocaleString('en'); });
  box.same = same;
  box.replaceChildren(...items.map(([icon, text, count, f, is, menu]) => {
    const b = document.createElement('button'), s = document.createElement('span'), n = document.createElement('em');
    b.innerHTML = `<svg class="i" viewBox="0 0 24 24"><use href="#i-${icon}"/></svg>`;
    s.textContent = text; n.textContent = count.toLocaleString('en');
    b.append(s, n);
    b.is = is;
    b.onclick = () => go(f);
    if (menu) b.oncontextmenu = e => menu(e.clientX, e.clientY);
    return b;
  }));
}

async function refresh(keep) {
  info = await invoke('boot');
  const root = document.documentElement, [a, b] = ACCENTS[info.accent] || ACCENTS.vrblue;
  root.style.setProperty('--a', a); root.style.setProperty('--b', b);
  root.dataset.palette = info.palette;
  nav($('nav'), [
    ['photos', 'Photos', info.photos, {}, () => !filter.favorites && !filter.album_id && !filter.media && !filter.deleted],
    ['heart', 'Favorites', info.favorites, { favorites: true }, () => !!filter.favorites],
    ...(info.videos ? [['video', 'Videos', info.videos, { media: 'video' }, () => filter.media === 'video']] : []),
    ...(info.deleted ? [['trash', 'Recently deleted', info.deleted, { deleted: true }, () => !!filter.deleted]] : []),
  ]);
  nav($('albums'), info.albums.map(x => ['album', x.name, x.count, { album_id: x.id }, () => filter.album_id === x.id, (px, py) => act.albumMenu(x, px, py)]));
  // looking at an album that is gone, or at the last thing in the bin
  if ((filter.album_id && !info.albums.some(x => x.id === filter.album_id)) || (filter.deleted && !info.deleted)) filter = {};
  $('total').textContent = `${info.photos.toLocaleString('en')} photos · ${humanSize(info.bytes)}`;
  $('version').textContent = `Rust preview ${info.version}`;
  busy(info.busy);
  if (!keep) {
    grid.want = +localStorage.size || info.thumb_px;
    $('size').value = grid.want;
    localStorage.sort ??= info.sort_desc ? 'desc' : 'asc';
    sortButton();
  }
  await load(keep);
}

/** What the library is being brought up to date with. */
function busy(text) { $('busy').textContent = text; $('busy').hidden = !text; }

function sortButton() {
  const up = localStorage.sort === 'asc';
  $('sort').classList.toggle('up', up);
  $('sort').title = up ? 'Oldest first' : 'Newest first';
}
$('sort').onclick = () => { localStorage.sort = localStorage.sort === 'asc' ? 'desc' : 'asc'; sortButton(); load(false); };
$('size').oninput = e => { grid.setSize(+e.target.value); rail.build(); localStorage.size = e.target.value; };

const LEVELS = [['months', 'Months'], ['days', 'Days'], ['all', 'All']];
function level(l) {
  localStorage.level = l;
  grid.setLevel(l);
  rail.build();
  for (const b of $('levels').children) b.classList.toggle('on', b.dataset.l === l);
}
$('levels').replaceChildren(...LEVELS.map(([l, text]) => {
  const b = document.createElement('button');
  b.dataset.l = l; b.textContent = text; b.onclick = () => level(l);
  return b;
}));

let typing;
$('search').oninput = e => {
  clearTimeout(typing);
  const text = e.target.value.trim();
  typing = setTimeout(() => { filter = { ...filter, text }; load(false); }, 110);
};
$('album-new').onclick = () => act.newAlbum(grid.selected());
$('sel-off').onclick = () => grid.clear();
$('w-min').onclick = () => win.minimize();
$('w-max').onclick = () => win.toggleMaximize();
$('w-close').onclick = () => win.close();

addEventListener('keydown', e => {
  if (document.querySelector('dialog[open]')) return;
  if (pop.shown) return pop.key(e);
  if (!viewer.closed()) { if (act.key(e) || (!e.ctrlKey && !e.altKey && viewer.key(e))) e.preventDefault(); return; }
  if (e.ctrlKey && e.key === 'f') { e.preventDefault(); $('search').select(); return; }
  if (e.target === $('search')) {
    if (e.key === 'Escape') { if (filter.text) go({ ...filter, text: '' }); $('scroll').focus(); }
    if (e.key === 'ArrowDown' || e.key === 'Enter') { e.preventDefault(); $('scroll').focus(); grid.select(Math.max(0, grid.at)); }
    return;
  }
  if (e.key === 'Escape' && grid.sel.size) return grid.clear();
  if (e.key === 'Escape' && (filter.label || filter.text)) return go({});
  if (e.target.tagName === 'INPUT' || (e.key === 'Enter' && e.target.tagName === 'BUTTON')) return;
  if (e.key === ' ' && e.target.tagName === 'BUTTON') return;
  if (e.ctrlKey && e.key === 'a') { e.preventDefault(); return grid.all(); }
  if (act.key(e) || (!e.ctrlKey && !e.altKey && grid.key(e.key, e.shiftKey))) e.preventDefault();
});
addEventListener('wheel', e => {
  if (!e.ctrlKey) return;
  e.preventDefault();                       // Ctrl + wheel sizes the photos, not the page
  if (viewer.closed()) { const s = $('size'); s.value = +s.value * Math.exp(-e.deltaY * 0.0012); s.oninput({ target: s }); }
}, { passive: false });
addEventListener('contextmenu', e => { if (e.target.tagName !== 'INPUT') e.preventDefault(); });
// a photo dropped back on the window must not replace the page
for (const x of ['dragover', 'drop']) addEventListener(x, e => { e.preventDefault(); if (e.dataTransfer) e.dataTransfer.dropEffect = 'none'; });

/** --bench: a steady scroll, then a fast one; how long each frame took. */
async function bench() {
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const run = (pxPerMs, ms) => new Promise(done => {
    const times = [], t0 = performance.now();
    let last = t0;
    grid.scroll.scrollTop = 0;
    const tick = now => {
      times.push(now - last); last = now;
      const y = (now - t0) * pxPerMs, end = grid.total - grid.height;
      grid.scroll.scrollTop = Math.abs((y + end) % (2 * end) - end);
      if (now - t0 < ms) return requestAnimationFrame(tick);
      times.shift(); times.sort((a, b) => a - b);
      const at = q => +times[Math.floor((times.length - 1) * q)].toFixed(2);
      const seen = [...grid.live.values()].filter(t => { const r = t.getBoundingClientRect(); return r.bottom > 64 && r.top < innerHeight; });
      done({ px_per_ms: pxPerMs, frames: times.length, fps: +(times.length / ms * 1000).toFixed(1), median: at(.5), p95: at(.95), p99: at(.99), worst: at(1),
        loaded_at_the_end: `${seen.filter(t => t.img.classList.contains('in')).length} of ${seen.length}` });
    };
    requestAnimationFrame(tick);
  });
  await wait(1500);
  const report = { photos: grid.rows.ids.length, columns: grid.cols, window: `${innerWidth}x${innerHeight}@${devicePixelRatio}`, ready_ms: Math.round(window.readyAt || 0) };
  report.slow = await run(2, 5000);
  report.fast = await run(14, 5000);
  const open = [];
  for (let i = 0; i < Math.min(8, grid.rows.ids.length); i++) {
    const t = performance.now();
    await viewer.open(i * 7 % grid.rows.ids.length);
    const shown = performance.now() - t;
    while (viewer.full.style.visibility === 'hidden' && performance.now() - t < 4000) await new Promise(requestAnimationFrame);
    open.push([Math.round(shown), Math.round(performance.now() - t)]);
  }
  viewer.close();
  report.open_ms_thumb_then_full = open;
  await invoke('bench_done', { report });
}

level(localStorage.level || 'all');
window.__TAURI__.event.listen('busy', e => busy(e.payload));
window.__TAURI__.event.listen('library', () => refresh(!!(info && info.status === 'ok')));
refresh(false).then(async function ready() {
  // the news may have come before we were listening: ask again until the library is there
  if (info.status !== 'ok') return setTimeout(async () => { if (info.status !== 'ok') await refresh(false); ready(); }, info.status ? 1500 : 60);
  if (!grid.rows.ids.length && info.photos) await load(false);
  requestAnimationFrame(() => { window.readyAt ??= performance.now(); });
  if (info.bench) bench();
});
