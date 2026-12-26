'use strict';
const { invoke } = window.__TAURI__.core;
const win = window.__TAURI__.window.getCurrentWindow();
const $ = id => document.getElementById(id);
/** Two colours, and the one for text on them. */
const ACCENTS = { vrblue: ['#3d8bff', '#5ad4ff', '#fff', 'VR Blue'], green: ['#34d97a', '#8ae05e', '#0b1410', 'Green'], mint: ['#3be0a0', '#2ac0e0', '#0b1410', 'Mint'], orchid: ['#c064ff', '#ff6b9e', '#fff', 'Orchid'], amber: ['#ffb04a', '#ff7a59', '#1a1206', 'Amber'] };

/* `base`: what the view was opened with. The row of filters narrows that down. */
let info = null, filter = {}, base = {}, asked = 0;
const isMe = name => !!info && info.self_names.includes(name);
const grid = new Grid($('scroll'), $('canvas'), {
  onOpen: i => { grid.select(i); viewer.open(i); }, onScroll: top => rail.follow(top), onPick: () => act.bar(),
  onHeart: i => act.favorite([grid.rows.ids[i]]), onDrag: ids => act.drag(ids), onMenu: (ids, x, y) => act.menu(ids, x, y),
});
const rail = new Rail($('rail'), grid, $('body'));
const viewer = new Viewer($('view'), { call: invoke, grid, isMe, onFilter: f => go(f) });

/** Where we came from: [{page, filter, top, text}], for the back button. */
let trail = [];
function leave() {
  trail.push({ page: pages.now, filter, base, top: (pages.now ? pages.el : grid.scroll).scrollTop, text: $('search').value });
  if (trail.length > 30) trail.shift();
}
async function back() {
  const p = trail.pop();
  if (!p) return go({}, true);
  if (p.page) return pages.open(p.page.kind, p.page.arg, p.top, p.text);
  pages.now = null;
  filter = p.filter;
  base = p.base;
  $('search').value = filter.text || '';
  await load(false);
  grid.scroll.scrollTop = p.top;
}

/** Look at other photos. `label` is what the chip says; `fresh`: from the sidebar, so there is no way back. */
function go(f, fresh) {
  if (fresh && localStorage.years && !Object.keys(f).length) return side('years');
  if (fresh) trail = []; else leave();
  pages.now = null;
  filter = { ...f };
  base = f;
  narrow.on = false;
  $('search').value = filter.text || '';
  return load(false);
}
/** Other photos, and one of them large. */
async function look(f, id) {
  await go(f);
  const i = grid.rows.ids.indexOf(id);
  if (i >= 0) { grid.select(i, true); viewer.open(i); }
}
function side(kind) { trail = []; return pages.open(kind); }

/** What the middle of the window is: photos, a page, or cleanup. */
function mode(m) {
  document.body.dataset.mode = m;
  $('page').hidden = m !== 'page';
  $('scroll').hidden = $('rail').hidden = m === 'page';
  $('levels').hidden = m !== 'photos' && pages.now?.kind !== 'years';
  $('sort').hidden = m !== 'photos' || !!filter.deleted;
  $('size').hidden = m === 'page';
  $('play').hidden = $('narrow').hidden = m !== 'photos' || !!filter.deleted;
  $('cleans').hidden = m !== 'clean';
  if (m === 'page') { grid.clear(); $('empty').hidden = true; $('chips').hidden = true; asked++; }
}

async function load(keep) {
  const turn = ++asked, { label, card, ...f } = filter;
  const rows = f.clean ? cleaning(await invoke('cleanup', { what: f.clean })) : await invoke('query', { filter: { ...f, sort_asc: localStorage.sort === 'asc' } });
  if (turn !== asked) return;
  mode(f.clean ? 'clean' : 'photos');
  for (const [was, now] of rows.became) {     // new photos got their place in the library
    const i = grid.rows.ids.indexOf(was);
    if (i >= 0) grid.rows.ids[i] = now;
    if (grid.sel.delete(was)) grid.sel.add(now);
    if (viewer.id === was) viewer.id = now;
  }
  grid.pickOnly = !!filter.deleted;           // the files are in the bin: nothing to open
  $('canvas').classList.toggle('binned', !!filter.deleted);
  grid.level = card || localStorage.level || 'all';
  grid.show(rows, keep);
  rail.build();
  viewer.moved();
  head();
}

function head() {
  const a = info.albums.find(x => x.id === filter.album_id), page = pages.now;
  const main = !page && !filter.label;
  $('back').hidden = !trail.length;
  const title = page ? pages.title() : a ? a.name : filter.clean ? 'Clean up' : filter.deleted ? 'Recently deleted' : filter.favorites ? 'Favorites' : filter.media === 'video' ? 'Videos' : 'Photos';
  skins.title($('title'), title);
  $('title').classList.toggle('long', title.length > 12);
  document.body.dataset.page = page ? page.kind : '';
  document.querySelector('.brand b').dataset.on = title;
  for (const b of document.querySelectorAll('nav button')) b.classList.toggle('on', b.page ? !!page && (page.kind === b.page || (page.kind === 'person' && b.page === 'people')) : page ? page.kind === 'years' && b.all : main && b.is());
  marks();
  const best = ['bursts', 'doubles'].includes(filter.clean);
  $('best').hidden = page || !filter.clean || !grid.rows.ids.length;
  $('best').textContent = best ? 'Keep the best' : 'Select all';
  $('best').title = best ? 'Selects everything but the first of each group' : '';
  if (page) return;
  narrow.show();
  const c = $('said'), told = !main || filter.text;
  c.replaceChildren();
  $('chips').hidden = !told && !narrow.on;
  if (told) {
    const say = document.createElement('button');
    say.className = 'chip';
    say.textContent = (main ? `“${filter.text}”` : filter.label) + `  ·  ${grid.rows.ids.length.toLocaleString('en')}`;
    say.insertAdjacentHTML('beforeend', '<svg class="i" viewBox="0 0 24 24"><use href="#i-close"/></svg>');
    say.title = 'Back to all photos';
    say.onclick = () => go({}, true);
    c.append(say);
  }
  if (!told && narrow.on) c.append(make('em', '', many(grid.rows.ids.length)));
  const none = !grid.rows.ids.length, bad = info.status && info.status !== 'ok';
  $('empty').hidden = !none || !info.status;
  $('empty').children[0].textContent = bad ? 'The library could not be opened' : filter.clean ? 'Nothing to clean up here' : info.photos ? 'No photos here' : 'No photos yet';
  $('empty').children[1].textContent = bad ? info.status : filter.clean ? CLEAN[filter.clean][1] : info.photos ? 'Nothing matches what you are looking for.' : 'Take one in VRChat and it shows up by itself.';
}

function nav(box, items) {
  // the same list with other numbers: the buttons stay, one may be under the pointer
  const same = JSON.stringify(items.map(([icon, text, , f]) => [icon, text, f])), number = n => n === null ? '' : n.toLocaleString('en');
  if (box.same === same) return items.forEach(([, , count], i) => { box.children[i].lastChild.textContent = number(count); });
  box.same = same;
  box.replaceChildren(...items.map(([icon, text, count, f, is, menu]) => {
    const b = document.createElement('button'), s = document.createElement('span'), n = document.createElement('em');
    b.innerHTML = `<svg class="i" viewBox="0 0 24 24"><use href="#i-${icon}"/></svg>`;
    s.textContent = text; n.textContent = number(count);
    b.append(s, n);
    b.is = is;
    if (typeof f === 'string') b.page = f; else b.all = !Object.keys(f).length;
    b.onclick = () => b.page ? side(f) : go(f, true);
    if (menu) b.oncontextmenu = e => menu(e.clientX, e.clientY);
    return b;
  }));
}

/** Something outside the window asked for a place in it. */
async function called(where) {
  if (where === 'home') return side('home');
  show.stop();
  await refresh(true);
  if (where === 'slides') return show.favorites();
  if (!info.latest) return;
  if (!viewer.closed()) viewer.close();
  await look({}, info.latest);
  if (where === 'discord') act.discord(await invoke('photo', { id: info.latest }));
}

let first = '', started = false;
async function refresh(keep) {
  info = await invoke('boot');
  first ||= info.go;
  skins.wear(info.skin);
  // the other looks have colours of their own
  const root = document.documentElement, own = skins.is('modern') ? ACCENTS[info.accent] || ACCENTS.vrblue : [];
  ['--a', '--b', '--on'].forEach((k, i) => own[i] ? root.style.setProperty(k, own[i]) : root.style.removeProperty(k));
  root.dataset.palette = own.length ? info.palette : '';
  nav($('nav'), [
    ['home', 'Home', null, 'home'],
    ['photos', 'Photos', info.photos, {}, () => !filter.favorites && !filter.album_id && !filter.media && !filter.deleted && !filter.clean],
    ['heart', 'Favorites', info.favorites, { favorites: true }, () => !!filter.favorites],
    ...(info.videos ? [['video', 'Videos', info.videos, { media: 'video' }, () => filter.media === 'video']] : []),
  ]);
  nav($('browse'), [['globe', 'Worlds', info.worlds, 'worlds'], ['people', 'People', info.people, 'people'], ['mask', 'Avatars', info.avatars, 'avatars'],
    ['spark', 'Moments', null, 'moments'], ['clock', 'Sessions', null, 'sessions'], ['chart', 'Statistics', null, 'stats']]);
  nav($('tidy'), [['broom', 'Clean up', null, { clean: 'doubles' }, () => !!filter.clean],
    ...(info.deleted ? [['trash', 'Recently deleted', info.deleted, { deleted: true }, () => !!filter.deleted]] : [])]);
  nav($('more'), [['gear', 'Settings', null, 'settings']]);
  nav($('albums'), info.albums.map(x => ['album', x.name, x.count, { album_id: x.id }, () => filter.album_id === x.id, (px, py) => act.albumMenu(x, px, py)]));
  // looking at an album that is gone, or at the last thing in the bin
  if ((filter.album_id && !info.albums.some(x => x.id === filter.album_id)) || (filter.deleted && !info.deleted)) filter = {};
  $('total').textContent = `${info.photos.toLocaleString('en')} photos · ${humanSize(info.bytes)}`;
  $('version').textContent = `VR Gallery ${info.version}`;
  $('news').textContent = `${info.update} is out`; $('news').hidden = !info.update;
  busy(info.busy); job(info.job);
  if (info.status === 'ok') pill.look();
  if (!keep) {
    grid.want = +localStorage.size || info.thumb_px;
    $('size').value = grid.want;
    localStorage.sort ??= info.sort_desc ? 'desc' : 'asc';
    sortButton();
  }
  if (info.welcome && info.status === 'ok') {
    if (pages.now?.kind !== 'welcome') await pages.open('welcome');
    return;
  }
  if (pages.now?.kind === 'welcome') return go({}, true);
  if (!started && info.status === 'ok') {
    started = true;
    if (localStorage.years && !pages.now && !info.bench) return side('years');
  }
  if (!pages.now) await load(keep);
  else { pages.fill(); head(); }
}

const CLEAN = { doubles: ['Doubles', 'No two photos are nearly the same.'], bursts: ['Bursts', 'No three photos within a few seconds.'], dark: ['Dark', 'No photo is nearly black.'], large: ['Large', 'No file is over 4 MB.'] };
/** Groups for the grid, with a line on each. */
function cleaning(r) {
  r.raw = true;
  r.days = r.groups.map(g => [{
    double: () => `${g.n} nearly the same · ${humanSize(g.spare)} to gain · ${short(g.taken)}`,
    burst: () => `Burst of ${g.n} · ${whenLabel(g.taken)} · ${humanSize(g.bytes)}`,
    dark: () => `Nearly black · ${humanSize(g.bytes)} · usually misfires and loading screens`,
    large: () => `The largest files · ${humanSize(g.bytes)}`,
  }[g.kind](), g.n]);
  for (const b of $('cleans').children) b.classList.toggle('on', b.dataset.c === filter.clean);
  return r;
}
/** The row of filters. What the view itself is about cannot be changed there, so its name stays true. */
const narrow = {
  on: false,
  fields: [...document.querySelectorAll('#narrows [data-f]')],
  used() { return this.fields.some(e => (filter[e.dataset.f] || '') !== (base[e.dataset.f] || '')); },
  show() {
    const can = !filter.clean && !filter.deleted;
    this.on = can && (this.on || this.used());
    $('narrow').classList.toggle('on', this.on);
    $('narrows').hidden = !this.on;
    $('narrow-off').hidden = !this.used();
    for (const e of this.fields) {
      const k = e.dataset.f;
      e.parentNode.hidden = !!base[k] || (k === 'media' && !info.videos) || (k.startsWith('date') && !!(base.day || base.date_from || base.session_id));
      if (document.activeElement !== e) e.value = filter[k] || '';
    }
  },
  set(k, v) { filter = { ...filter, [k]: v }; if (!v) delete filter[k]; load(false); },
  off() { for (const e of this.fields) { const k = e.dataset.f; if (base[k]) filter[k] = base[k]; else delete filter[k]; } },
};
for (const e of narrow.fields) e.onchange = () => {
  const k = e.dataset.f, v = e.value;
  // a year still being typed is 0002
  if (k.startsWith('date') && v && v < '2000') return;
  narrow.set(k, k === 'min_rating' ? +v : v);
};
narrow.fields[2].append(...[['', 'Any'], ...Object.entries(INSTANCES).filter(([k]) => k)].map(([k, t]) => new Option(t, k)));
narrow.fields[3].append(...[0, 1, 2, 3, 4, 5].map(n => new Option(n ? '★'.repeat(n) + (n < 5 ? ' and up' : '') : 'Any', n || '')));
$('narrow').onclick = () => {
  narrow.on = !narrow.on;
  if (!narrow.on && narrow.used()) { narrow.off(); return load(false); }
  head();
  grid.resize();
};
$('narrow-off').onclick = () => { narrow.off(); load(false); };

async function randomDay() {
  const day = await invoke('random_day');
  if (day) go({ day, label: dayLabel(day) }); else say('No day has five photos yet.');
}
$('cleans').replaceChildren(...Object.entries(CLEAN).map(([k, [text]]) => {
  const b = make('button', '', text);
  b.dataset.c = k; b.onclick = () => { filter = { clean: k }; load(false); };
  return b;
}));
/** All but the first of every group, which is the favorite or the biggest file. */
$('best').onclick = () => {
  if (!['bursts', 'doubles'].includes(filter.clean)) return grid.all();
  const l = [];
  let i = 0;
  for (const [, n] of grid.rows.days) { l.push(...grid.rows.ids.slice(i + 1, i + n)); i += n; }
  grid.sel = new Set(l);
  grid.picked();
};
$('back').onclick = back;
$('news').onclick = () => invoke('open_release');

/** What the library is being brought up to date with. */
function busy(text) {
  $('busy').textContent = text; $('busy').hidden = !text;
  // whether the old app is open decides if the settings can be changed
  if (pages.now?.kind === 'settings' && pages.data?.locked !== text.includes('old VR Gallery')) pages.fill();
}

/** A long copy: how far it is, and a way to end it. */
function job(j) {
  const box = $('job'), was = box.hidden;
  box.hidden = !j;
  if (j) {
    const left = j.left === null ? '' : j.left < 50 ? 'under a minute left' : `about ${Math.round(j.left / 60) || 1} min left`;
    box.querySelector('b').textContent = j.title;
    box.querySelector('i').style.width = `${j.part * 100}%`;
    box.querySelector('p').textContent = j.of ? `${j.done.toLocaleString('en')} of ${j.of.toLocaleString('en')}${left && ', ' + left}` : 'Looking at what is there…';
  }
  // when the last backup was
  if (was !== box.hidden && pages.now?.kind === 'settings') pages.fill();
}
/** Where you are in VRChat, or last were, on every page. It says what Home's card says, and opens it. */
const pill = {
  el: $('pill'),
  async look() {
    const s = await invoke('whereabouts');
    this.el.hidden = !s;
    if (!s) return;
    const live = !!s.file, [name, tag, facts] = ['b', 'em', 'small span'].map(q => this.el.querySelector(q));
    const when = pages.evening(s), time = spell(s.minutes + (live ? Math.max(0, (Date.now() - at(s.end)) / 6e4) : 0));
    this.el.classList.toggle('live', live);
    name.textContent = s.world || 'Somewhere in VRChat';
    tag.textContent = live ? 'In VRChat' : 'Last in VRChat';
    facts.textContent = [live ? INSTANCES[s.instance] : when, `${time} in-world`, s.photos && many(s.photos)].filter(Boolean).join(' · ');
    this.el.title = `${live ? 'In VRChat now' : 'Last in VRChat'}: ${name.textContent}\n${facts.textContent}`;
  },
};
pill.el.onclick = () => side('home');

$('job').querySelector('button').onclick = () => invoke('stop_job');

function sortButton() {
  const up = localStorage.sort === 'asc';
  $('sort').classList.toggle('up', up);
  $('sort').title = up ? 'Oldest first' : 'Newest first';
}
$('sort').onclick = () => { localStorage.sort = localStorage.sort === 'asc' ? 'desc' : 'asc'; sortButton(); load(false); };
$('play').onclick = () => {
  const { ids, v, flags } = grid.rows, l = grid.sel.size > 1 ? ids.map((_, i) => i).filter(i => grid.sel.has(ids[i])) : null;
  show.start(l ? { ids: l.map(i => ids[i]), v: l.map(i => v[i]), flags: l.map(i => flags[i]) } : grid.rows, l ? 0 : Math.max(0, grid.at));
};
$('size').oninput = e => { grid.setSize(+e.target.value); rail.build(); localStorage.size = e.target.value; };

/** How far out: the years are a page of cards, the rest is the grid. A year or month opened from its card
    (filter.card) has a level of its own, and Photos comes back as it was left. */
const LEVELS = [['years', 'Years'], ['months', 'Months'], ['days', 'Days'], ['all', 'All']];
const levelNow = () => pages.now?.kind === 'years' ? 'years' : grid.level;
function marks() { for (const b of $('levels').children) b.classList.toggle('on', b.dataset.l === levelNow()); }
function level(l) {
  const years = pages.now?.kind === 'years', part = !pages.now && !!Object.keys(filter).length;
  if (l === 'years') {
    if (years) return;
    if (part) return pages.go('years');
    localStorage.years = '1';
    return side('years');
  }
  if (part && filter.card) filter = { ...filter, card: l }; else localStorage.level = l;
  if (!part) localStorage.years = '';
  grid.setLevel(l);
  if (years) return go({}, true);
  rail.build();
  marks();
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
  typing = setTimeout(() => {
    if (pages.now) { if (pages.find(text) || !text) return; return go({ text }); }
    if (filter.clean) base = {};
    filter = filter.clean ? { text } : { ...filter, text };
    load(false);
  }, 110);
};
$('album-new').onclick = () => act.newAlbum(grid.selected());
$('sel-off').onclick = () => grid.clear();
$('w-min').onclick = () => win.minimize();
$('w-max').onclick = () => win.toggleMaximize();
$('w-close').onclick = () => win.close();

addEventListener('keydown', e => {
  if (document.querySelector('dialog[open]') || pages.now?.kind === 'welcome') return;
  if (pop.shown) return pop.key(e);
  if (show.on) return show.key(e);
  if (!viewer.closed()) { if (act.key(e) || (!e.ctrlKey && !e.altKey && viewer.key(e))) e.preventDefault(); return; }
  if (e.ctrlKey && e.key === 'f') { e.preventDefault(); $('search').select(); return; }
  if (e.target === $('search')) {
    if (e.key === 'Escape') { if (e.target.value) { e.target.value = ''; e.target.oninput({ target: e.target }); } (pages.now ? pages.el : $('scroll')).focus(); return; }
    if (pages.now) return;
    if (e.key === 'ArrowDown' || e.key === 'Enter') { e.preventDefault(); $('scroll').focus(); grid.select(Math.max(0, grid.at)); }
    return;
  }
  if (e.key === 'Escape' && grid.sel.size) return grid.clear();
  if (e.key === 'Escape' && trail.length) return back();
  if (pages.now) return;
  if (e.key === 'Escape' && (filter.label || filter.text)) return go({}, true);
  if (e.target.tagName === 'INPUT' || (e.key === 'Enter' && e.target.tagName === 'BUTTON')) return;
  if (e.key === ' ' && e.target.tagName === 'BUTTON') return;
  if (e.ctrlKey && e.key === 'a') { e.preventDefault(); return grid.all(); }
  if (act.key(e) || (!e.ctrlKey && !e.altKey && grid.key(e.key, e.shiftKey))) e.preventDefault();
});
addEventListener('wheel', e => {
  if (!e.ctrlKey) return;
  e.preventDefault();                       // Ctrl + wheel sizes the photos, not the page
  if (viewer.closed() && !pages.now) { const s = $('size'); s.value = +s.value * Math.exp(-e.deltaY * 0.0012); s.oninput({ target: s }); }
}, { passive: false });
addEventListener('mouseup', e => { if (e.button === 3 && viewer.closed() && trail.length) back(); });   // the mouse's own back button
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

skins.bar();
skins.furnish();
skins.boot();
grid.setLevel(localStorage.level || 'all');
marks();
// while VRChat runs, home tells the time of the evening
setInterval(() => { if (document.hidden) return; pill.look(); if (pages.now?.kind === 'home' && viewer.closed()) pages.fill(); }, 60000);
document.addEventListener('visibilitychange', () => { if (!document.hidden) pill.look(); });
window.__TAURI__.event.listen('busy', e => busy(e.payload));
window.__TAURI__.event.listen('say', ({ payload: p }) => p.text ? say(p.text, { bad: p.bad, long: true }) : say(p));
window.__TAURI__.event.listen('job', e => job(e.payload));
window.__TAURI__.event.listen('go', e => called(e.payload));
window.__TAURI__.event.listen('library', () => refresh(!!(info && info.status === 'ok')));
refresh(false).then(async function ready() {
  // the news may have come before we were listening: ask again until the library is there
  if (info.status !== 'ok') return setTimeout(async () => { if (info.status !== 'ok') await refresh(false); ready(); }, info.status ? 1500 : 60);
  if (!grid.rows.ids.length && info.photos && !pages.now) await load(false);
  requestAnimationFrame(() => { window.readyAt ??= performance.now(); });
  if (first) { called(first); first = ''; }
  if (info.bench) bench();
});
