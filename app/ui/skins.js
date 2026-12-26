'use strict';
/* The looks beside the modern one: Cyber, after OrbitOverlay's, and Windows 95. Each has its own
   style sheet; here is what a style sheet cannot do. Runs in the head, so the first line drawn is right. */

/** 16 x 16 in the sixteen VGA colours. Many are Mixtape's own. Rows are cut off after their last pixel. */
const VGA = { k: '#000', w: '#fff', s: '#c0c0c0', g: '#808080', n: '#000080', b: '#0000ff', t: '#008080', c: '#00ffff', r: '#ff0000', m: '#800000', y: '#ffff00', o: '#808000', e: '#008000', l: '#00ff00', p: '#800080', f: '#ff00ff' };
const PIXELS = {
  home: '/.......kk/......kmmk/.....kmrrmk/....kmrrrrmk/...kmrrrrrrmk/..kmrrrrrrrrmk/.kkkkkkkkkkkkkk/..kwwwwwwwwwwk/..kwbbwwkkkkwk/..kwbbwwkmmkwk/..kwwwwwkmmkwk/..kwwwwwkmykwk/..kwwwwwkmmkwk/..kkkkkkkkkkkk',
  photos: '/kkkkkkkkkkkkkkkk/kssssssssssssssk/kskkkkkkkkkkkksk/kskccccccccyycsk/kskccccccccyycsk/kskcccccccccccsk/kskcccccecccccsk/kskccceeeeccccsk/kskceeeeeeeeccsk/kskeeeeeeeeeeesk/kskeeeeeeeeeeesk/kskkkkkkkkkkkksk/kssssssssssssssk/kkkkkkkkkkkkkkkk',
  folder: '//..kkkkk/.kwyyyyk/.kyyyyyykkkkkkk/.kwwwwwwwwwwwwok/.kwyyyyyyyyyyyok/.kwyyyyyyyyyyyok/.kwyyyyyyyyyyyok/.kwyyyyyyyyyyyok/.kwyyyyyyyyyyyok/.kwyyyyyyyyyyyok/.koooooooooooooo/.kkkkkkkkkkkkkkk',
  video: '//kkkkkkkkkkkkkkkk/kwkkwkkwkkwkkwkk/kkkkkkkkkkkkkkkk/kkcccckkcccckkkk/kkcbbckkcbbckkkk/kkcbbckkcbbckkkk/kkcccckkcccckkkk/kkkkkkkkkkkkkkkk/kwkkwkkwkkwkkwkk/kkkkkkkkkkkkkkkk',
  person: '/......kkkk/.....kkkkkk/.....kwwwwk/.....kwwwwk/.....kwwwwk/......kwwk/.....kkwwkk/....knnwwnnk/...knnnnnnnnk/..knnnnnnnnnnk/..knnnnnnnnnnk/..knnnnnnnnnnk/..kkkkkkkkkkkk',
  chart: '/.kkkkkkkkkkkkkk/.kwwwwwwwwwwwwk/.kwwwwwwwwrrwwk/.kwwwwwwwwrrwwk/.kwwwwwwwwrrwwk/.kwwwwwbbwrrwwk/.kwwwwwbbwrrwwk/.kwwwwwbbwrrwwk/.kwwllwbbwrrwwk/.kwwllwbbwrrwwk/.kwwllwbbwrrwwk/.kwkkkkkkkkkkwk/.kwwwwwwwwwwwwk/.kkkkkkkkkkkkkk',
  desk: '/..kkkkkkkkkkkk/..kssssssssssk/..kskkkkkkkksk/..ksktttttcksk/..kskttttttksk/..kskttttttksk/..kskttttttksk/..kskkkkkkkksk/..kssssssssesk/..kkkkkkkkkkkk/.....kssssk/...kkkkkkkkkk/...kssssssssk/...kkkkkkkkkk',
  gear: '/..k....k....k/..k....k....k/..k..kkkkk..k/..k..kwwwk..k/kkkkkkkkkk..k/kwwwk..k....k/kkkkk..k..kkkkk/..k....k..kwwwk/..k....k..kkkkk/..k....k....k/..k....k....k/..k....k....k/..k....k....k',
  heart: '/..kkkk....kkkk/.krrrrk..krrrrk/krwwrrrkkrrrrrmk/krwrrrrrrrrrrrmk/krrrrrrrrrrrrrmk/krrrrrrrrrrrrrmk/.krrrrrrrrrrrmk/..krrrrrrrrrmk/...krrrrrrrmk/....krrrrrmk/.....krrrmk/......krmk/.......kk',
  clock: '/.....kkkkkk/...kkwwkkwwkk/..k.wwwwwwww.k/..kwwwwkwwwwwk/.kwwwwwkwwwwwwk/.kwwwwwkwwwwwwk/.kkwwwwkwwwwwkk/.kkwwwwknnnnwkk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/..kwwwwwwwwwwk/..kkwwwwwwwwkk/...kkwwkkwwkk/.....kkkkkk',
  star: '.......kk/.......kk/......kyyk/......kyyk/.....kyyyyk/kkkkkkywyyykkkkk/kyyyyywyyyyyyyok/.kyyyyyyyyyyyok/..kyyyyyyyyyok/...kyyyyyyyok/...kyyyyyyyyk/..kyyyykkyyyok/..kyyykk.kkyyk/.kyyk......kyok/.kkk........kkk',
  spark: '=star',
  album: '/.kkkkkkkkkkkkkk/.kpmmmmmmmmmmmk/.kpmkkkkkkkkkmk/.kpmkcccccyykmk/.kpmkcccccyykmk/.kpmkccccccckmk/.kpmkceeeecckmk/.kpmkeeeeeeekmk/.kpmkkkkkkkkkmk/.kpmmmmmmmmmmmk/.kpmmmwwwwwmmmk/.kpmmmwwwwwmmmk/.kpmmmmmmmmmmmk/.kkkkkkkkkkkkkk',
  globe: '/.....kkkkkk/...kkbbbbcbkk/..kkbeeebbcbkk/..kbeeeeebbebk/.kbeeeebbbbbebk/.kbeeebbbbbbbbk/.kbbeebbbbbbbbk/.kbbbbbbbeeeebk/.kbbbbbbeeeeebk/.kbbbbbbeeeebbk/..kbbbbbbeebbk/..kkbbbbbbbbkk/...kkbbbbbbkk/.....kkkkkk',
  people: '/..kkkk/.kkkkkk..kkkk/.kwwwwk.kkkkkk/.kwwwwk.kwwwwk/..kwwk..kwwwwk/.kkwwkk.kwwwwk/kttwwttkkkwwkk/kttttttkknwwnnk/ktttttkknnnnnnnk/kttttknnnnnnnnnk/kttttknnnnnnnnnk/kkkkkknnnnnnnnnk/.....kkkkkkkkkkk',
  trash: '/...kkkkkkkkkk/..kwwwwwwwwwwk/..kkkkkkkkkkkk/..kswgswgswgsk/..kswgswgswgsk/...kwgswgswgk/...kwgseeswgk/...kwgeeeewgk/...kwgseeswgk/...kwgswgswgk/...kwgswgswgk/....kgswgswk/....kgswgswk/....kkkkkkkk',
  mask: '/.kk..........kk/.kykkkkkkkkkkyk/.kyyyyyyyyyyyok/.kyyyyyyyyyyyok/.kyykkyyyykkyok/.kyykkyyyykkyok/.kyyyyyyyyyyyok/.kyykyyyyyykyok/..kyykkkkkkyok/..kyyykrrkyyok/...kyyykkyyok/....kkyyyyok/......kkkk',
  broom: '.............kk/............kok/...........kok/..........kok/.........kok/........kok/.....kkkkk/....kyykyk/...kyyyykk/..kyykyyyk/.kyyykyyk/.kyykyyyk/kyyykyyk/kyykyyk/kkkkkk',
  search: '/.....kkkk/...kkwwwwkk/...kwccwwwk/..kwcwwwwwwk/..kwcwwwwwwk/..kwwwwwwwwk/..kwwwwwwwwk/...kwwwwwwk/...kkwwwwkkk/.....kkkk.kyk/...........kyk/............kyk/.............kk',
  sort: '//....k/....k...nnnnnn/....k/....k...nnnnn/....k/....k...nnnn/....k/..k.k.k.nnn/...kkk/....k...nn',
  funnel: '//.kkkkkkkkkkkkkk/.kwwssssssssgk/..kwwssssssgk/...kwwssssgk/....kwwssgk/.....kwsgk/.....kwsgk/.....kwsgk/.....kwsgk/.....kwsgk/.....kwkk/.....kk',
  dice: '//..kkkkkkkkkkkk/..kwwwwwwwwwwk/..kwkkwwwwkkwk/..kwkkwwwwkkwk/..kwwwwwwwwwwk/..kwwwwkkwwwwk/..kwwwwkkwwwwk/..kwwwwwwwwwwk/..kwkkwwwwkkwk/..kwkkwwwwkkwk/..kwwwwwwwwwwk/..kkkkkkkkkkkk',
  info: '/.....kkkkkk/...kkwwwwwwkk/..kwwwwbbwwwwk/.kwwwwwbbwwwwwk/.kwwwwwwwwwwwwk/.kwwwwbbbwwwwwk/.kwwwwwbbwwwwwk/.kwwwwwbbwwwwwk/..kwwwbbbbwwwk/...kkwwwwwwkk/.....kkkwwk/........kwk/.........kk',
  close: '////....kk....kk/.....kk..kk/......kkkk/.......kk/......kkkk/.....kk..kk/....kk....kk',
  min: '/////////....kkkkkk/....kkkkkk',
  max: '///...kkkkkkkkk/...kkkkkkkkk/...k.......k/...k.......k/...k.......k/...k.......k/...k.......k/...k.......k/...kkkkkkkkk',
  restore: '///.....kkkkkk/.....kkkkkk/.....k....k/...kkkkkk.k/...kkkkkk.k/...k....kkk/...k....k/...k....k/...kkkkkk',
  left: '///.........k/........kk/.......kkk/......kkkk/.....kkkkk/......kkkk/.......kkk/........kk/.........k',
  right: '///......k/......kk/......kkk/......kkkk/......kkkkk/......kkkk/......kkk/......kk/......k',
  play: '///.....k/.....kkk/.....kkkkk/.....kkkkkkk/.....kkkkkkk/.....kkkkk/.....kkk/.....k',
  plus: '////.......kk/.......kk/.......kk/....kkkkkkkk/....kkkkkkkk/.......kk/.......kk/.......kk',
  minus: '///////...rrrrrrrrrr/...rrrrrrrrrr',
  check: '////...........k/..........kk/....k....kkk/....kk..kkk/....kkkkkk/.....kkkk/......kk',
  back: '//.....n/....nn/...nnnnnnnn/..nnnnnnnnnnn/...nnnnnnnnnnn/....nn.....nnn/.....n......nn/............nn/...........nnn/..........nnn/........nnn',
  full: '/.kkkkkkkkkkkkkk/.knnnnnnnnnnnnk/.knnnnnnnnnnnnk/.kkkkkkkkkkkkkk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kwwwwwwwwwwwwk/.kkkkkkkkkkkkkk',
  copy: '/.kkkkkkk/.kwwwwwkk/.kwkkkwkwk/.kwwwwwkkkk/.kwkkkkkkkkkk/.kwwwwkwwwwwkk/.kwkkkkwkkkwkwk/.kwwwwkwwwwwkkkk/.kwkkkkwkkkkkkwk/.kwwwwkwwwwwwwwk/.kkkkkkwkkkkkkwk/......kwwwwwwwwk/......kwkkkkkkwk/......kwwwwwwwwk/......kkkkkkkkkk',
  tag: 'rr.rr.rrrr.rr.rr/r..............r/......kkkk/r....kwwwwk....r/r....kwwwwk....r/.....kwwwwk/r.....kwwk.....r/r...kkkkkkkk...r/...knnnnnnnnk/r..knnnnnnnnk..r/r..knnnnnnnnk..r/...kkkkkkkkkk/r..............r/rr.rr.rrrr.rr.rr',
  calendar: '/...kk....kk/.kkkkkkkkkkkkkk/.krrkkrrrrkkrrk/.krrrrrrrrrrrrk/.kkkkkkkkkkkkkk/.kwwwwwwwwwwwwk/.kwkkwkkwkkwkwk/.kwwwwwwwwwwwwk/.kwkkwkkwbbwkwk/.kwwwwwwwbbwwwk/.kwkkwkkwkkwkwk/.kwwwwwwwwwwwwk/.kkkkkkkkkkkkkk',
  shrink: '.......kk/.......kk/.....kkkkkk/......kkkk/.......kk//..kkkkkkkkkkkk/..kwwwwwwwwwwk/..kkkkkkkkkkkk//.......kk/......kkkk/.....kkkkkk/.......kk/.......kk',
  send: '///kkkkkkkkkkkkkkkk/kwwwwwwwwwwwwwwk/kwkwwwwwwwwwwkwk/kwwkkwwwwwwkkwwk/kwwwwkkwwkkwwwwk/kwwwwwwkkwwwwwwk/kwwwwkwwwwkwwwwk/kwwkkwwwwwwkkwwk/kwkwwwwwwwwwwkwk/kwwwwwwwwwwwwwwk/kkkkkkkkkkkkkkkk',
};
/** One picture as squares, a path for each colour, in the box of the line icons (24 x 24). */
function pixels(name) {
  let art = PIXELS[name];
  if (art[0] === '=') art = PIXELS[art.slice(1)];
  const by = {};
  art.split('/').forEach((row, y) => {
    for (const m of row.matchAll(/([a-z])\1*/g)) by[m[1]] = (by[m[1]] || '') + `M${m.index} ${y}h${m[0].length}v1h-${m[0].length}z`;
  });
  return `<g transform="scale(1.5)" stroke="none" shape-rendering="crispEdges">${Object.entries(by).map(([c, d]) => `<path d="${d}" fill="${VGA[c]}"/>`).join('')}</g>`;
}

const skins = {
  names: [['modern', 'Modern'], ['cyber', 'Cyber'], ['win95', 'Windows 95']],
  now: '',
  is(name) { return this.now === name; },

  /** Change into a look. In the head there is no page yet: `furnish` does the rest. */
  wear(name) {
    if (!this.names.some(([k]) => k === name)) name = 'modern';
    if (name === this.now) return;
    this.now = name;
    document.documentElement.dataset.skin = name;
    for (const l of document.querySelectorAll('link[data-skin]')) l.media = l.dataset.skin === name ? 'all' : 'not all';
    if (document.body) this.furnish();
  },
  furnish() {
    const old = this.is('win95');
    for (const name of Object.keys(PIXELS)) {
      const g = document.getElementById('i-' + name);
      if (!g) continue;
      g.lines ??= g.innerHTML;
      g.innerHTML = old ? pixels(name) : g.lines;
    }
    if (old) this.type();
    document.getElementById('mbar').hidden = !old;
    // in the tree Settings is the last leaf, not a thing apart
    const more = document.getElementById('more');
    if (old) document.getElementById('lists').append(more); else document.getElementById('foot').before(more);
    // where you are is a field of the status bar there
    const pill = document.getElementById('pill');
    if (old) document.getElementById('version').before(pill); else document.querySelector('header .win').before(pill);
    this.size();
    if (typeof grid === 'object') { grid.resize(); rail.build(); }
  },
  /** The type of 1995, made by Windows from its own font (pixels.rs). Until it is there, the smooth one stands in. */
  async type() {
    if (this.typed) return;
    this.typed = true;
    const make = async (family, px, bold) => {
      const face = new FontFace(family, await invoke('pixel_font', { px, bold }), { weight: bold ? '700' : '400' });
      document.fonts.add(await face.load());
    };
    try { await Promise.all([make('W95', 11, false), make('W95', 11, true), make('W95 Large', 16, true)]); }
    catch (e) { this.typed = false; console.warn('no pixel font:', e); }
  },
  /** A window that fills the screen has no frame, and its button a second picture. */
  size() {
    const full = innerWidth >= screen.availWidth && innerHeight >= screen.availHeight - 1;
    document.body.classList.toggle('maxed', full);
    document.querySelector('#w-max use').setAttribute('href', full ? '#i-restore' : '#i-max');
    document.getElementById('w-max').title = full ? 'Restore' : 'Maximize';
  },

  /* ---- Cyber: a title comes up in other signs and settles, left to right */
  title(el, text) {
    if (el.goal === text) return;
    el.goal = text;
    cancelAnimationFrame(el.run);
    el.textContent = text;
    if (!this.is('cyber') || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const SIGNS = '#$%&*+<>/=0123456789ABCDEFXZ', t0 = performance.now(), n = text.length;
    const step = now => {
      const p = (now - t0) / 380;
      if (el.goal !== text) return;
      el.textContent = p >= 1 ? text : [...text].map((c, i) => c === ' ' || p >= .2 + .8 * (i + 1) / n ? c : SIGNS[Math.random() * SIGNS.length | 0]).join('');
      if (p < 1) el.run = requestAnimationFrame(step);
    };
    el.run = requestAnimationFrame(step);
  },
  /** The window coming up: a line of light runs down it once. */
  boot() {
    if (!this.is('cyber') || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const b = document.createElement('div');
    b.id = 'boot';
    b.innerHTML = '<i></i><b>VR GALLERY // SYSTEM ONLINE</b>';
    b.firstChild.onanimationend = () => b.remove();
    document.body.append(b);
  },

  /* ---- Windows 95 */
  /** A long page of settings is a sheet with tabs. */
  TABS: [['General', ['Photo folders', 'Look', 'Photos', 'You']], ['Sharing', ['Discord', 'Slideshow', 'Frame in my world']], ['Copies', ['Backup', 'Headset']], ['Phone', ['Phone', 'Keys and scripts']], ['System', ['Start', 'Updates', 'Library']]],
  tab: 'General',
  sheet(cards) {
    if (!this.is('win95')) return cards;
    const box = make('div', 'sheet'), tabs = make('div', 'tabs'), leaf = make('div', 'leaf');
    const show = name => {
      this.tab = name;
      for (const b of tabs.children) b.classList.toggle('on', b.textContent === name);
      const l = this.TABS.find(([t]) => t === name)[1];
      for (const c of leaf.children) c.hidden = !l.includes(c.querySelector('h2').textContent);
    };
    tabs.append(...this.TABS.map(([t]) => { const b = make('button', '', t); b.onclick = () => { show(t); pages.el.scrollTop = 0; }; return b; }));
    leaf.append(...cards);
    box.append(tabs, leaf);
    show(this.tab);
    return [box];
  },
  menus: {
    File: () => [
      { text: 'New album…', act: () => act.newAlbum(grid.selected()) },
      { text: 'Settings…', act: () => side('settings') }, null,
      { text: 'Close', act: () => win.close() }],
    Edit: () => {
      const ids = pages.now && viewer.closed() ? [] : act.ids(), off = !ids.length || !!filter.deleted, photos = !pages.now && viewer.closed();
      return [
        { text: 'Copy', key: 'Ctrl+C', off, act: () => act.copy(ids) },
        { text: 'Favorite', key: 'F', off, act: () => act.favorite(ids) },
        { text: 'Add to album…', off, act: () => act.albums(ids, 60, 40) },
        { text: 'Move to Recycle Bin…', key: 'Del', off, act: () => act.recycle(ids) }, null,
        { text: 'Select all', key: 'Ctrl+A', off: !photos, act: () => grid.all() },
        { text: 'Clear the selection', key: 'Esc', off: !grid.sel.size, act: () => grid.clear() }, null,
        { text: 'Find', key: 'Ctrl+F', act: () => $('search').select() }];
    },
    View: () => {
      const photos = !pages.now && !filter.clean, years = pages.now?.kind === 'years', up = localStorage.sort === 'asc';
      return [
        ...LEVELS.map(([l, text]) => ({ text, on: levelNow() === l, off: !photos && !years, act: () => level(l) })), null,
        { text: 'Newest first', on: !up, off: !photos, act: () => up && $('sort').click() },
        { text: 'Oldest first', on: up, off: !photos, act: () => up || $('sort').click() }, null,
        { text: 'Narrow down', on: narrow.on, off: $('narrow').hidden, act: () => $('narrow').click() },
        { text: 'Slideshow', off: $('play').hidden, act: () => $('play').click() }];
    },
    Go: () => [
      { text: 'Back', key: 'Esc', off: !trail.length, act: () => back() }, null,
      { text: 'Home', act: () => side('home') }, { text: 'Random day', act: () => randomDay() }, { text: 'Photos', act: () => go({}, true) }, { text: 'Favorites', act: () => go({ favorites: true }, true) }, null,
      ...['worlds', 'people', 'avatars', 'moments', 'sessions', 'stats'].map(k => ({ text: pages.names[k], act: () => side(k) }))],
    Help: () => [{ text: 'Look for a newer version', act: async () => { const r = await run('check_updates'); if (r) { await refresh(true); say(r.new ? `VR Gallery ${r.new} is out.` : 'This is the newest version.'); } } }, null, { text: 'About VR Gallery…', act: () => ask({ title: 'About VR Gallery', text: `VR Gallery ${info.version}. ${many(info.photos)}, ${humanSize(info.bytes)}. Everything stays on this PC.` }) }],
  },
  bar() {
    const bar = document.getElementById('mbar');
    const open = b => {
      const r = b.getBoundingClientRect();
      if (!viewer.closed()) viewer.close();
      pop.open(r.left, r.bottom, this.menus[b.textContent]());
      pop.from = b;
      b.classList.add('on');
    };
    bar.append(...Object.keys(this.menus).map(name => {
      const b = make('button', '', name);
      b.tabIndex = -1;
      // the press that closed this very menu does not open it again
      b.onclick = () => { if (pop.last !== b || performance.now() - pop.closed > 300) open(b); };
      b.onpointerenter = () => { if (pop.shown && pop.from && pop.from !== b) open(b); };
      return b;
    }));
    // a branch of the tree opens and closes
    for (const c of document.querySelectorAll('.cap')) c.onclick = e => { if (this.is('win95') && !e.target.closest('button')) c.classList.toggle('shut'); };
  },
};
skins.wear(window.SKIN);
addEventListener('resize', () => skins.size());
