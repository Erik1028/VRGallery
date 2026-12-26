'use strict';
/* The pages beside the photos: home, worlds, people, avatars, moments, sessions, statistics, one person.
   Rust works out what is on them (core/src/pages.rs); names and worlds are only ever set as text. */

const short = day => { const [y, m, d] = day.slice(0, 10).split('-').map(Number); return m ? `${MONTHS[m - 1].slice(0, 3)} ${d}, ${y}` : ''; };
const clock = iso => iso.slice(11, 16);
const at = iso => new Date(iso.slice(0, 19));
const spell = min => { const m = Math.round(min); return m < 60 ? `${m}m` : `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, '0')}m`; };
/** The longest that still tells two people apart: homepage._gap_label */
const ago = days => days >= 730 ? `${Math.floor(days / 365)} years` : days >= 60 ? `${Math.round(days / 30.4)} months` : `${days} days`;

const pages = {
  el: document.getElementById('page'),
  now: null,            // {kind, arg}
  sort: { worlds: 'most', people: 'most', avatars: 'most' },
  names: { home: 'Home', worlds: 'Worlds', people: 'People', avatars: 'Avatars', moments: 'Moments', years: 'Photos', sessions: 'Sessions', stats: 'Statistics', settings: 'Settings', welcome: 'Welcome' },

  async open(kind, arg = '', top = 0, text = '') {
    this.now = { kind, arg };
    document.getElementById('search').value = text;
    mode('page');
    head();
    this.el.classList.add('come');       // only a page just opened slides in, not one brought up to date
    await this.fill(top);
    setTimeout(() => this.el.classList.remove('come'), 300);
  },
  /** The same page with what is known now. */
  async fill(top) {
    const p = this.now, { data, v } = ['settings', 'welcome'].includes(p.kind) ? { data: await invoke(p.kind) } : await invoke('page', { kind: p.kind, arg: p.arg });
    // not under the fingers of someone typing a setting
    if (this.now !== p || (p.kind === 'settings' && this.el.contains(document.activeElement) && document.activeElement.type === 'text' && !document.activeElement.readOnly)) return;
    if (p.kind === 'welcome') {
      // a photo taken now, a folder that turns up: seen without asking
      clearTimeout(this.again);
      this.again = setTimeout(() => { if (this.now === p) this.fill(); }, 4000);
      if (this.data && JSON.stringify(data) === JSON.stringify(this.data)) return;
    }
    this.v = v;
    this.data = data;
    top ??= this.el.scrollTop;            // where it is now, not where it was when we asked
    this.el.replaceChildren(...(data ? this[p.kind](data) : [this.none('Nobody by that name is in the library', '')]).filter(Boolean));
    this.el.scrollTop = top;
  },
  title() { return this.now.kind === 'person' ? this.now.arg : this.names[this.now.kind]; },
  /** Typing in the search box while a page is open. -> false: search the photos instead */
  find(text) {
    if (!['worlds', 'people', 'avatars'].includes(this.now?.kind)) return false;
    this.text = text.toLowerCase();
    this.cards();
    return true;
  },

  /* ---- pieces */
  none(title, text) { const n = make('div', 'none'); n.append(make('b', '', title), make('span', '', text)); return n; },
  pic(id, cls = '') {
    const i = make('img', cls);
    i.loading = 'lazy'; i.decoding = 'async'; i.alt = ''; i.draggable = false;
    i.onload = () => i.classList.add('in');
    if (id) i.src = `${PICS}/t/${id}?v=${this.v[id] ?? 0}`;
    return i;
  },
  section(title, note, ...nodes) {
    const s = make('section'), h = make('h2');
    h.append(make('span', '', title));
    if (note) h.append(make('em', '', note));
    s.append(h, ...nodes);
    return s;
  },
  tile(cover, name, sub, act) {
    const b = make('button', 'card'), t = make('span', 'txt');
    t.append(make('b', '', name), make('span', '', sub));
    b.append(this.pic(cover), t);
    b.title = name;
    b.onclick = act;
    return b;
  },
  figure(ic, value, label) {
    const f = make('div', 'fig');
    f.innerHTML = icon(ic);
    const t = make('div');
    t.append(make('b', '', value), make('span', '', label));
    f.append(t);
    return f;
  },
  /** Some of a set, evenly through it; a click opens that one among all of them. */
  strip(ids, label, most) {
    const s = make('div', 'strip'), n = Math.min(most, ids.length), left = ids.length - n;
    for (let k = 0; k < n; k++) {
      const id = ids[n < 2 ? 0 : Math.round(k * (ids.length - 1) / (n - 1))], b = make('button');
      b.append(this.pic(id));
      if (k === n - 1 && left > 0) b.append(make('em', '', `+${left.toLocaleString('en')}`));
      b.onclick = () => k === n - 1 && left > 0 ? go({ ids, label }) : look({ ids, label }, id);
      s.append(b);
    }
    return s;
  },
  chip(name, note, act = () => this.go('person', name)) {
    const b = make('button', 'chip', name);
    if (note) b.append(make('i', '', note));
    b.onclick = act;
    return b;
  },
  go(kind, arg) { leave(); this.open(kind, arg); },

  /* ---- cards: worlds, people, avatars */
  worlds(l) { return this.deck(l, 'No worlds yet', 'They come from VRCX metadata and from VRChat’s logs.'); },
  people(l) { return this.deck(l, 'Nobody yet', 'People come from VRCX metadata and from VRChat’s logs.'); },
  avatars(l) { return this.deck(l, 'No avatars yet', 'What you wore is read from VRChat’s logs, which only reach back a few sessions.'); },
  deck(l, title, text) {
    this.text = document.getElementById('search').value.trim().toLowerCase();
    if (!l.length) return [this.none(title, text)];
    const kind = this.now.kind, seg = make('div', 'seg sorts');
    seg.append(...[['most', 'Most photos'], ['last', 'Latest'], ['name', 'Name']].map(([k, t]) => {
      const b = make('button', this.sort[kind] === k ? 'on' : '', t);
      b.onclick = () => { this.sort[kind] = k; for (const x of seg.children) x.classList.toggle('on', x === b); this.cards(); };
      return b;
    }));
    this.count = make('span', 'dim');
    const row = make('div', 'tools');
    row.append(seg, this.count);
    this.board = make('div', 'deck');
    this.cards();
    return [row, this.board];
  },
  cards() {
    const kind = this.now.kind, how = this.sort[kind], one = { worlds: 'world', people: 'person', avatars: 'avatar' }[kind];
    const l = this.data.filter(c => !this.text || c.name.toLowerCase().includes(this.text));
    if (how === 'last') l.sort((a, b) => a.last < b.last ? 1 : -1);
    if (how === 'name') l.sort((a, b) => a.name.localeCompare(b.name));
    this.count.textContent = kind === 'people' && l.length !== 1 ? `${l.length.toLocaleString('en')} people` : many(l.length, one);
    const open = { worlds: c => go({ world_id: c.key, label: c.name }), people: c => this.go('person', c.name), avatars: c => go({ avatar: c.name, label: c.name }) }[kind];
    this.board.replaceChildren(...l.map(c => this.tile(c.cover, c.name, `${many(c.count)} · ${short(c.last)}`, () => open(c))));
  },

  /* ---- home */
  home(h) {
    if (!h.photos) return [this.none('No photos yet', 'Take one in VRChat and it shows up by itself.')];
    const figs = make('div', 'figs');
    figs.append(this.figure('photos', h.photos.toLocaleString('en'), 'photos'), this.figure('folder', humanSize(h.bytes), 'on disk'),
      this.figure('calendar', h.days.toLocaleString('en'), 'days you took one'), this.figure('globe', h.worlds.toLocaleString('en'), h.worlds === 1 ? 'world' : 'worlds'));
    const shelf = l => { const s = make('div', 'deck small'); s.append(...l); return s; };
    const rank = l => { const s = make('div', 'ranks'); s.append(...l); return s; };
    const row = (name, sub, value) => {
      const b = make('button'), t = make('span');
      t.append(make('b', '', name), make('small', '', sub));
      b.append(t, make('em', '', value));
      b.onclick = () => this.go('person', name);
      return b;
    };
    const cols = make('div', 'cols');
    if (h.people.length) cols.append(this.section('Most photographed', '', rank(h.people.map(c => row(c.name, `last seen ${short(c.last)}`, c.count.toLocaleString('en'))))));
    if (h.drifted.length) cols.append(this.section('You haven’t seen them in a while', h.drifted_total > h.drifted.length ? `${h.drifted_total} in all` : '',
      rank(h.drifted.map(d => row(d.name, `${many(d.photos)} over ${d.over.toLocaleString('en')} days`, ago(d.gone))))));
    const today = new Date(), some = make('button', 'btn some');
    some.innerHTML = icon('dice');
    some.append('Random day');
    some.title = 'Any day you took five photos or more';
    some.onclick = randomDay;
    figs.append(some);
    return [figs, h.sitting && this.sitting(h.sitting),
      h.memories.length && this.section('On this day', `${MONTHS[today.getMonth()]} ${today.getDate()}`, shelf(h.memories.map(m =>
        this.tile(m.cover, m.years === 1 ? '1 year ago' : `${m.years} years ago`, `${many(m.count)} · ${m.day.slice(0, 4)}`, () => go({ day: m.day, label: dayLabel(m.day) }))))),
      h.lately.length && this.section('Where you’ve been lately', '', shelf(h.lately.map(c => this.tile(c.cover, c.name, `${many(c.count)} · ${short(c.last)}`, () => go({ world_id: c.key, label: c.name }))))),
      cols.children.length && cols];
  },
  /** The words you would use for an evening: homepage.sitting_label */
  evening(s) {
    if (s.file) return 'Right now · in VRChat';
    const a = at(s.start), b = at(s.end), mid = new Date((+a + +b) / 2), h = mid.getHours(), now = new Date();
    const night = b.toDateString() !== a.toDateString() || h >= 18 || h < 6, part = night ? 'night' : h < 12 ? 'morning' : 'afternoon';
    // a night belongs to the day it began on, until six in the morning
    const day = t => { const x = new Date(+t - (night ? 6 * 36e5 : 0)); return new Date(x.getFullYear(), x.getMonth(), x.getDate()); };
    const gap = Math.round((day(now) - day(a)) / 864e5);
    if (gap <= 0) return night ? 'Tonight' : `This ${part}`;
    if (gap === 1) return night ? 'Last night' : `Yesterday ${part}`;
    return gap < 7 ? `${DAYS[day(a).getDay()]} ${part}` : `${MONTHS[a.getMonth()]} ${a.getDate()}`;
  },
  sitting(s) {
    const live = !!s.file, box = make('div', 'sit' + (live ? ' live' : '')), text = make('div'), a = at(s.start), b = at(s.end);
    text.append(make('small', '', this.evening(s)), make('h3', '', (live ? s.world : s.worlds[0]?.[1]) || 'Somewhere in VRChat'));
    const photos = s.ids.length ? many(s.ids.length) : 'no photos';
    const line = live
      ? [`since ${clock(s.start)}`, `${spell(s.minutes + Math.max(0, (Date.now() - b) / 6e4))} in-world so far`, INSTANCES[s.instance], s.avatar && `as ${s.avatar}`, photos]
      : [`${DAYS[a.getDay()]} · ${MONTHS[a.getMonth()]} ${a.getDate()}`, `${clock(s.start)} → ${clock(s.end)}${a.toDateString() === b.toDateString() ? '' : ' ' + DAYS[b.getDay()].slice(0, 3)}`,
        `${spell(s.minutes)} in-world`, s.worlds.length > 1 && `${s.worlds.length} worlds`, photos];
    text.append(make('p', '', line.filter(Boolean).map(x => x.replaceAll(' ', '\u00a0')).join('  · ')));
    // live: only the people in the room now; the rest are counted
    const who = live ? s.people.filter(p => p.present) : s.people, shown = who.slice(0, 6), more = s.people_total - shown.length;
    if (shown.length || more > 0) {
      const row = make('div', 'row');
      row.append(...shown.map(p => {
        const c = this.chip(p.name, spell(p.minutes), () => this.go('person', p.photo_name));
        if (!p.photo_name) { c.disabled = true; c.title = 'Not in any photo'; }
        return c;
      }));
      if (more > 0) row.append(make('span', 'dim', `+${more} ${live ? 'earlier' : 'more'}`));
      text.append(row);
    }
    box.append(text);
    if (s.ids.length) box.append(this.strip([...s.ids].reverse(), live ? 'This sitting' : this.evening(s), 6));
    return box;
  },

  /* ---- years: every month by its best photo */
  years(l) {
    if (!l.length) return [this.none('No photos yet', 'Take one in VRChat and it shows up by itself.')];
    return l.map(y => {
      const deck = make('div', 'deck months');
      deck.append(this.tile(y.cover, `All of ${y.key}`, many(y.count), () => go({ date_from: `${y.key}-01-01`, date_to: `${y.key}-12-31`, label: y.key, card: 'months' })),
        ...y.months.map(m => this.tile(m.cover, MONTHS[m.key.slice(5) - 1], many(m.count), () => go({ date_from: `${m.key}-01`, date_to: `${m.key}-31`, label: monthLabel(m.key), card: 'days' }))));
      return this.section(y.key, `${many(y.count)} · ${humanSize(y.bytes)}`, deck);
    });
  },

  /* ---- moments and sessions: a line of photos each */
  line(title, sub, ids, label, ...more) {
    const s = make('article'), top = make('div', 'top'), t = make('div'), name = make('button', 'big', title);
    name.onclick = () => go({ ids, label });
    t.append(name, make('p', '', sub));
    top.append(t, ...more.filter(m => m.tagName === 'BUTTON'));
    s.append(top, ...more.filter(m => m.tagName !== 'BUTTON'), this.strip(ids, label, 7));
    return s;
  },
  sheet(ids, title) {
    const b = make('button', 'btn', 'Contact sheet');
    b.onclick = () => act.sheet(ids, title);
    return b;
  },
  moments(l) {
    if (!l.length) return [this.none('No moments yet', 'Six photos or more without a four-hour break make one.')];
    return [make('div', 'tools dim', `${many(l.length, 'moment')}: runs of photos without a four-hour break`), ...l.map(m => {
      const when = `${dayLabel(m.start.slice(0, 10))} · ${clock(m.start)} → ${clock(m.end)}`, title = m.title || short(m.start), save = make('button', 'btn', 'Make an album');
      save.onclick = () => act.newAlbum(m.ids, `${title} · ${short(m.start)}`);
      return this.line(title, [when, many(m.ids.length), m.people.length && (m.people.length === 1 ? '1 person' : `${m.people.length} people`)].filter(Boolean).join('  ·  '), m.ids, `${title} · ${short(m.start)}`, this.sheet(m.ids, title), save);
    })];
  },
  sessions(l) {
    if (!l.length) return [this.none('No sessions yet', 'They come from VRChat’s logs, which only reach back a few sessions.')];
    return [make('div', 'tools dim', `${many(l.length, 'session')} with photos`), ...l.map(s => {
      const row = make('div', 'row');
      row.append(...s.people.slice(0, 10).map(n => this.chip(n)));
      if (s.people.length > 10) row.append(make('span', 'dim', `+${s.people.length - 10} more`));
      const sub = [dayLabel(s.start.slice(0, 10)), `${clock(s.start)} → ${clock(s.end)}`, INSTANCES[s.instance] && `${INSTANCES[s.instance]} instance`, REGIONS[s.region], many(s.count), humanSize(s.bytes)];
      return this.line(s.world, sub.filter(Boolean).join('  ·  '), s.ids, `${s.world} · ${short(s.start)}`, this.sheet(s.ids, s.world), row);
    })];
  },

  /* ---- one person */
  person(p) {
    const all = make('button', 'btn main', `Show ${many(p.photos)}`);
    all.onclick = () => go({ person: p.name, label: p.name });
    const top = make('div', 'who'), t = make('div');
    const met = p.met ? `First seen in the logs in ${p.met[0]}, ${short(p.met[1])}` : p.first ? `First photo together: ${short(p.first)}` : 'No photo yet';
    t.append(make('h3', '', p.name), make('p', '', met), all);
    top.append(this.pic(p.cover), t);
    if (!p.photos) { all.remove(); return [top]; }
    const figs = make('div', 'figs'), cols = make('div', 'cols');
    figs.append(this.figure('photos', p.photos.toLocaleString('en'), 'photos'), this.figure('globe', p.worlds.toLocaleString('en'), 'worlds'),
      this.figure('clock', p.sessions.toLocaleString('en'), 'sessions'), this.figure('calendar', short(p.last), 'last photo'));
    if (p.top_worlds.length) cols.append(this.section('Where', '', bars(p.top_worlds.map(c => [c.name, c.count, () => go({ world_id: c.key, person: p.name, label: `${p.name} in ${c.name}` })]))));
    if (p.together.length) cols.append(this.section('Together with', '', bars(p.together.map(([n, c]) => [n, c, () => this.go('person', n)]))));
    return [top, figs, this.section('Photos per month', '', columns(months(p.months.map(m => [m[0], m[1]])))), cols];
  },

  /* ---- statistics */
  stats(s) {
    if (!s.years.length) return [this.none('Nothing to count yet', '')];
    const seg = make('div', 'seg sorts'), tools = make('div', 'tools'), figs = make('div', 'figs'), year = this.now.arg;
    seg.append(...['', ...s.years].map(y => { const b = make('button', y === year ? 'on' : '', y || 'All years'); b.onclick = () => this.open('stats', y); return b; }));
    const poster = make('button', 'btn main', `${year || s.years[0]} in one picture`);
    poster.onclick = () => act.saved('poster', { year: year || s.years[0] }, `Your ${year || s.years[0]} is saved.`);
    tools.append(seg, make('span', 'grow'), poster);
    const num = n => n.toLocaleString('en');
    figs.append(this.figure('photos', num(s.photos), 'photos'), this.figure('folder', humanSize(s.bytes), 'on disk'), this.figure('globe', num(s.worlds), 'worlds'),
      this.figure('person', num(s.people), 'people'), this.figure('clock', num(s.sessions), 'sessions'),
      ...(s.busiest ? [this.figure('calendar', short(s.busiest[0]), `busiest day · ${s.busiest[1]}`)] : []));
    const month = m => () => go({ date_from: m + '-01', date_to: m + '-31', label: monthLabel(m) });
    const pair = (...x) => { const c = make('div', 'cols'); c.append(...x.filter(Boolean)); return c.children.length ? c : null; };
    const list = (title, l, open) => l.length ? this.section(title, '', bars(l.map(c => [c.name, c.count, () => open(c)]))) : null;
    const plain = (title, l, names) => {
      const by = new Map();                      // VRChat has two codes for US East
      for (const [k, n] of l) { const t = names[k] || k.toUpperCase(); by.set(t, (by.get(t) || 0) + n); }
      return l.length ? this.section(title, '', bars([...by].sort((a, b) => b[1] - a[1]))) : null;
    };
    return [tools, figs,
      this.section('Photos per month', '', columns(months(s.months.map(m => [m[0], m[1]]), month))),
      this.section('Hour of the day', '', columns(s.hours.map((n, h) => ({ n, name: `${h}:00 to ${h + 1}:00`, tick: h % 3 ? '' : `${h}h` })))),
      pair(list('Worlds', s.top_worlds, c => go({ world_id: c.key, label: c.name })), list('People', s.top_people, c => this.go('person', c.name))),
      pair(list('Avatars', s.top_avatars, c => go({ avatar: c.name, label: c.name })), plain('Instances', s.instances, INSTANCES), plain('Regions', s.regions, REGIONS)),
      !year && this.section('Storage', '', make('p', 'dim', this.pace(s)))];
  },
  /* ---- the first start: what will be read, from where, before any of it is */
  welcome(w) {
    const c = make('section', 'card-s hello'), top = make('div', 'top'), logo = make('img'), name = make('div'), foot = make('div', 'row');
    logo.src = 'logo.png'; logo.alt = '';
    name.append(make('b', '', 'Welcome to VR Gallery'), make('p', '', 'A photo album that remembers where you were and who was there.'));
    top.append(logo, name);
    const found = (ok, title, text) => {
      const r = make('div', `found${ok ? ' ok' : ''}`), t = make('div');
      r.innerHTML = icon(ok ? 'check' : 'info');
      t.append(make('b', '', title), make('p', '', text));
      r.append(t);
      return r;
    };
    const some = !w.there ? 'It is not there. Take a photo in VRChat once, or choose the folder yourself.' : w.error ? `It cannot be read: ${w.error}` : `${w.more ? 'Over ' : ''}${many(w.count)} in it.`;
    const other = make('button', 'btn', 'Another folder…'), start = make('button', 'btn main', 'Add my photos');
    other.onclick = async () => { const f = await run('pick_folder'); if (f) { await run('set', { key: 'folders', value: [f] }); this.fill(); } };
    start.disabled = !w.there || !!w.error;
    start.onclick = async () => {
      start.disabled = true;
      // the folder on the page is the one that is read, wherever Windows puts pictures tomorrow
      await run('set', { key: 'folders', value: [w.folder] });
      await run('set', { key: 'onboarded', value: true });
    };
    foot.append(other, start);
    c.append(top,
      make('p', '', 'For that it reads two things on this PC: your VRChat photos, and VRChat’s own logs. The logs say which world you were in, who was there, and which avatar you wore. VRChat deletes them after a few sessions, so what they say is kept in a library of your own.'),
      make('p', '', 'Your photos and your library stay on this PC. A photo only leaves it when you send it, and is only changed or removed when you ask for that. Once a day GitHub is asked whether there is a newer VR Gallery; Settings has the switch for it.'),
      found(w.there && !w.error, w.folder, some),
      found(!!w.logs, 'VRChat’s logs', w.logs ? `${w.logs} in ${w.log_dir}` : 'None yet. Worlds and people come in after your next session.'),
      found(w.vrcx, 'VRCX, if you use it', w.vrcx ? 'It is here. With its screenshot helper on, photos carry their world and names themselves.' : 'Not here, and not needed: the logs are enough.'),
      make('p', '', 'Closing the window leaves VR Gallery in the tray, so that no session is missed. Settings has a switch for that too.'),
      foot);
    return [c];
  },
  /* ---- settings: config.json is shared with the old app, which keeps its own copy while it runs */
  settings(s) {
    const set = async (key, value) => { await run('set', { key, value }); this.fill(); };
    const card = (title, ...rows) => { const c = make('section', 'card-s'), h = make('h2'); h.append(make('span', '', title)); c.append(h, ...rows.filter(Boolean)); return c; };
    const row = (name, note, ...on) => {
      const r = make('div', 'set'), t = make('div');
      t.append(make('b', '', name));
      if (note) t.append(make('p', '', note));
      r.append(t, ...on.filter(Boolean));
      return r;
    };
    const btn = (text, act) => { const b = make('button', 'btn', text); b.onclick = act; b.disabled = s.locked; return b; };
    const choice = (now, l, act) => {
      const seg = make('div', 'seg');
      seg.append(...l.map(([k, t]) => { const b = make('button', k === now ? 'on' : '', t); b.disabled = s.locked; b.onclick = () => act(k); return b; }));
      return seg;
    };
    const dots = (now, l, act) => {
      const d = make('div', 'dots');
      d.append(...l.map(([k, a, b, name]) => {
        const x = make('button', k === now ? 'on' : '');
        x.style.background = `linear-gradient(135deg, ${a} 50%, ${b} 50%)`;
        x.title = name; x.disabled = s.locked; x.onclick = () => act(k);
        return x;
      }));
      return d;
    };
    const sw = (on, act, locked = s.locked) => {
      const b = make('button', 'sw' + (on ? ' on' : ''));
      b.setAttribute('role', 'switch'); b.setAttribute('aria-checked', on); b.disabled = locked; b.onclick = () => act(!on);
      return b;
    };
    const flip = (name, note, on, key, locked) => { const b = sw(on, v => set(key, v), locked); b.dataset.k = key; b.title = name; return row(name, note, b); };
    /** An address to copy, and a new one for whoever should not have had it. */
    const link = (text, door, what) => {
      const f = make('input', 'field'), r = make('div', 'link'), copy = make('button', 'btn', 'Copy');
      Object.assign(f, { type: 'text', readOnly: true, value: text, spellcheck: false, onfocus: () => f.select() });
      copy.onclick = () => navigator.clipboard.writeText(text).then(() => say('Link copied.'), tell);
      r.append(f, copy, btn('New link', async () => {
        if (!await ask({ title: 'Make a new link?', text: what, ok: 'New link' })) return;
        await run('new_key', { door }); this.fill();
      }));
      return r;
    };
    const wide = (...on) => { const r = make('div', 'link'); r.append(...on); return r; };
    /** A line to fill in, kept when it is left. */
    const typed = (value, key, hint) => {
      const f = make('input', 'field');
      Object.assign(f, { type: 'text', value, placeholder: hint, spellcheck: false, disabled: s.locked, onchange: () => set(key, f.value), onkeydown: e => { if (e.key === 'Enter') f.blur(); } });
      f.dataset.k = key;
      return f;
    };
    /** The same, not for everybody who looks at the screen. */
    const secret = (...a) => {
      const f = typed(...a), eye = make('button', 'btn', 'Show');
      f.type = 'password'; f.autocomplete = 'off';
      eye.onclick = () => { f.type = f.type === 'password' ? 'text' : 'password'; eye.textContent = f.type === 'password' ? 'Show' : 'Hide'; };
      return wide(f, eye);
    };
    const paths = s.folders.map(f => f.path), { phone, api } = s.doors;
    const names = make('input', 'field'), quality = make('input'), q = make('em', '', s.jpeg_quality);
    names.type = 'text'; names.value = s.names.join(', '); names.spellcheck = false; names.disabled = s.locked; names.dataset.k = 'self_names';
    names.onchange = () => { names.blur(); set('self_names', names.value.split(',')); };
    names.onkeydown = e => { if (e.key === 'Enter') names.blur(); };
    Object.assign(quality, { type: 'range', min: 60, max: 100, value: s.jpeg_quality, disabled: s.locked, oninput: () => { q.textContent = quality.value; }, onchange: () => set('jpeg_quality', +quality.value) });
    const slider = make('div', 'slide');
    slider.append(quality, q);
    const { dir: safe } = s.backup, saved = row(safe || 'No folder yet', 'Best on another drive.',
      btn(safe ? 'Another folder…' : 'Choose a folder…', async () => { const f = await run('pick_folder'); if (f) set('backup_dir', f); }),
      safe && Object.assign(make('button', 'btn main', 'Back up now'), { onclick: () => act.backup(safe) }));
    if (safe) invoke('backup_last', { to: safe }).then(l => {
      saved.querySelector('p').textContent = l ? `Last backup: ${whenLabel(l[0])}${l[1] ? `. ${many(l[1])} could not be copied then.` : ''}` : 'No backup there yet.';
    });
    const locked = make('div', 'note', 'The old VR Gallery is open. The two share these settings, so they can only be changed here once it is closed, in the tray too.');
    return [s.locked && locked, ...skins.sheet([
      card('Photo folders', ...s.folders.map(f => {
        const x = make('button', 'icon');
        x.innerHTML = icon('close');
        x.title = 'Take it off the list. The files stay where they are.';
        x.disabled = s.locked;
        x.onclick = () => set('folders', paths.filter(p => p !== f.path));
        return row(f.path, f.there ? '' : 'Not there at the moment. Its photos stay in the library.', ...(paths.length > 1 ? [x] : []));
      }), btn('Add a folder…', async () => { const f = await run('pick_folder'); if (f) this.addFolder(f); })),
      card('Look',
        row('Style', skins.is('modern') ? '' : 'It has its own colors. The theme and the accent color wait for Modern.', choice(s.skin, skins.names, k => set('skin', k))),
        skins.is('modern') && row('Theme', '', dots(s.palette, [['midnight', '#0d0f15', '#3d8bff', 'Midnight'], ['ember', '#141010', '#ffb04a', 'Ember']], k => set('palette', k))),
        skins.is('modern') && row('Accent color', '', dots(s.accent, Object.entries(ACCENTS).map(([k, [a, b, , name]]) => [k, a, b, name]), k => set('accent', k)))),
      card('Photos',
        row('Copying one photo', 'What Ctrl+C puts on the clipboard.', choice(s.copy_mode, [['jpeg', 'Smaller, quick to paste'], ['original', 'Full size']], k => set('copy_mode', k))),
        row('JPG quality', 'For Convert to JPG.', slider)),
      card('Discord',
        row('Your channel’s webhook', 'In Discord: channel settings, Integrations, Webhooks, Copy Webhook URL. Photos go to that channel, and only when you send them.'),
        secret(s.webhook, 'webhook_url', 'https://discord.com/api/webhooks/…'),
        flip('Send photos with a caption', 'The world, the date and who was there, under the photo.', s.share_captioned, 'share_captioned')),
      card('Slideshow', row('Each photo stays for', '', choice(s.slideshow_secs, [...new Set([3, 5, 8, 15, 30, s.slideshow_secs])].sort((a, b) => a - b).map(n => [n, `${n} s`]), k => set('slideshow_secs', k)))),
      card('Frame in my world',
        row(s.frame.dir || 'No folder yet', 'The photo goes there as frame.jpg, with frame.json about it. Your world loads it from wherever that folder is online.',
          btn(s.frame.dir ? 'Another folder…' : 'Choose a folder…', async () => { const f = await run('pick_folder'); if (f) set('frame_dir', f); })),
        s.frame.dir && row('Then run', 'What puts the folder online, for example: git add -A && git commit -m frame && git push. Leave it empty if the folder syncs by itself.'),
        s.frame.dir && wide(typed(s.frame.cmd, 'frame_publish_cmd', 'Nothing')),
        s.frame.dir && flip('With a caption', '', s.frame.captioned, 'frame_captioned')),
      card('Backup',
        row('Copy the photos to another drive', 'What is missing there is added, with the albums, favorites and names. No photo there is ever deleted or replaced.'),
        saved,
        flip('Check every copy', 'Each one is read back from the drive and compared. Slower, and the surest.', s.backup.check, 'backup_verify_hash')),
      card('Headset', row('Photos taken on the headset itself', 'VRChat keeps them on it when it runs without a PC. Connect it with a USB cable, with USB debugging on, and the new ones are copied here.',
        Object.assign(make('button', 'btn', 'Look for photos'), { onclick: () => act.headset() }))),
      card('You', row('Your names in VRChat', 'Kept off the People page. New ones are learned from VRChat’s logs.', names)),
      card('Phone',
        flip('Let my phone browse the library over Wi‑Fi', 'On your home network, while VR Gallery runs. If Windows asks about private networks, allow it.', phone.on, 'phone_enabled'),
        phone.on && s.locked && make('div', 'note', 'The old VR Gallery answers the phone while it is open.'),
        phone.error && make('div', 'note', phone.error),
        phone.open && this.scan(phone.open, link(phone.open.link, 'phone', 'Every phone that used the old one has to scan the code again.')),
        flip('Let the phone change things too', 'Favorites, ratings, albums, and moving photos to the Recycle Bin. Without it the phone can only look and download.', phone.edit, 'phone_allow_changes')),
      card('Keys and scripts',
        flip('Let programs on this PC ask for the newest photo', 'For a stream dock key or a script. Nothing outside this PC can reach it.', api.on, 'api_enabled'),
        api.error && make('div', 'note', api.error),
        api.open && link(api.open.link, 'api', 'Keys and scripts that use the old one stop working until they get the new one.'),
        api.open && make('p', 'hint', 'Send a POST to it and the newest photo opens. /copy in place of /open puts it on the clipboard, /index looks for new photos.')),
      card('Start',
        flip('Stay in the tray when the window is closed', 'The phone and the keys go on working, and new photos are added.', s.tray, 'close_to_tray'),
        flip('Start with Windows', 'In the tray, without the window.', s.autostart, 'autostart', false),
        flip('Start in the tray', 'Also when you start it yourself.', s.hidden, 'start_minimized')),
      card('Updates',
        row(`This is VR Gallery ${s.version}`, info.update ? `${info.update} is out.` : '',
          info.update ? Object.assign(make('button', 'btn main', 'Open its page'), { onclick: () => invoke('open_release') })
            : Object.assign(make('button', 'btn', 'Look now'), { onclick: async e => { e.target.disabled = true; const r = await run('check_updates'); if (r && !r.new) say('This is the newest version.'); await refresh(true); this.fill(); } })),
        flip('Look for a newer version once a day', 'GitHub is asked for its number. Nothing about you or your photos goes with the question.', s.check_updates, 'check_updates')),
      card('Library', row(s.dir, `${s.thumbs.toLocaleString('en')} thumbnails, ${humanSize(s.thumb_bytes)}. Database, ${humanSize(s.db_bytes)}. Everything stays on this PC, and a copy of the database from each of the last 14 days of changes is in backups.`,
        Object.assign(btn('Open the folder', () => invoke('open_folder')), { disabled: false }))),
    ])];
  },
  /** The code for the phone's camera, black on white whatever the theme. */
  scan({ qr, address }, link) {
    const box = make('div', 'scan'), side = make('div'), ns = 'http://www.w3.org/2000/svg';
    if (qr) {
      const svg = document.createElementNS(ns, 'svg'), p = document.createElementNS(ns, 'path');
      svg.setAttribute('viewBox', `-3 -3 ${qr.n + 6} ${qr.n + 6}`); svg.setAttribute('shape-rendering', 'crispEdges');
      p.setAttribute('d', qr.d);
      svg.append(p);
      box.append(svg);
    }
    side.append(make('p', '', 'Point your phone’s camera at the code. The gallery opens in its browser, and the phone remembers it from then on.'), make('p', 'at', address), link);
    box.append(side);
    return box;
  },
  addFolder(f) {
    return run('set', { key: 'folders', value: [...this.data.folders.map(x => x.path), f] }).then(() => this.fill());
  },
  pace(s) {
    const l = s.months.slice(-6), nr = m => +m.slice(0, 4) * 12 + +m.slice(5, 7), out = [];
    if (l.length > 1) {
      const span = nr(l.at(-1)[0]) - nr(l[0][0]) + 1, bytes = l.reduce((a, m) => a + m[2], 0) / span, n = l.reduce((a, m) => a + m[1], 0) / span;
      out.push(`You are adding about ${humanSize(bytes)} and ${Math.round(n)} photos a month, roughly ${humanSize(bytes * 12)} a year at this pace.`);
    }
    if (s.png[0]) out.push(`${s.png[0].toLocaleString('en')} PNGs take ${humanSize(s.png[1])}; as JPG they would take roughly a tenth to a fifth of that.`);
    return out.join(' ') || 'Not enough history yet.';
  },
};
/** Every month from the first to the last, also the empty ones: a gap is part of the story. */
function months(l, open) {
  const have = new Map(l), out = [];
  if (!l.length) return out;
  let [y, m] = l[0][0].split('-').map(Number);
  for (const end = l.at(-1)[0]; ; m === 12 ? (y++, m = 1) : m++) {
    const key = `${y}-${String(m).padStart(2, '0')}`, n = have.get(key) || 0;
    out.push({ n, name: monthLabel(key), tick: m === 1 || !out.length ? String(y) : l.length < 25 ? MONTHS[m - 1].slice(0, 3) : '', act: n && open ? open(key) : null });
    if (key >= end || out.length > 600) return out;
  }
}

/** Columns from one baseline; the numbers show on hover, the highest one always. */
function columns(l) {
  const box = make('div', 'columns'), top = Math.max(1, ...l.map(x => x.n)), best = l.findIndex(x => x.n === top);
  l.forEach((x, i) => {
    const c = make(x.act ? 'button' : 'div', 'col'), bar = make('i');
    bar.style.height = x.n ? `max(3px, ${x.n / top * 100}%)` : '0';
    const plot = make('span', 'plot');
    plot.append(bar);
    if (i === best) { const t = make('b', '', x.n.toLocaleString('en')); t.style.bottom = `${x.n / top * 100}%`; plot.append(t); }
    c.append(plot, make('small', '', x.tick));
    c.dataset.tip = `${x.name}\n${many(x.n)}`;
    if (x.act) c.onclick = x.act;
    box.append(c);
  });
  return box;
}
/** Lying bars with their names and numbers. */
function bars(l) {
  const box = make('div', 'bars'), top = Math.max(1, ...l.map(x => x[1]));
  for (const [name, n, act] of l) {
    const r = make(act ? 'button' : 'div'), track = make('span', 'track'), bar = make('i');
    bar.style.width = `${n / top * 100}%`;
    track.append(bar);
    r.append(make('span', 'name', name), track, make('em', '', n.toLocaleString('en')));
    r.dataset.tip = `${name}\n${many(n)}`;
    if (act) r.onclick = act;
    box.append(r);
  }
  return box;
}
{
  const tip = make('div', 'tip');
  tip.hidden = true;
  document.body.append(tip);
  pages.el.addEventListener('pointermove', e => {
    const on = e.target.closest('[data-tip]');
    tip.hidden = !on;
    if (!on) return;
    const [name, value] = on.dataset.tip.split('\n');
    tip.replaceChildren(make('b', '', value), make('span', '', name));
    tip.style.left = Math.min(innerWidth - tip.offsetWidth - 8, Math.max(8, e.clientX - tip.offsetWidth / 2)) + 'px';
    tip.style.top = Math.max(8, e.clientY - tip.offsetHeight - 14) + 'px';
  });
  for (const x of ['pointerleave', 'scroll', 'click']) pages.el.addEventListener(x, () => { tip.hidden = true; });
}
