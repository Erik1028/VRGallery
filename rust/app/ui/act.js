'use strict';
/* What can be done to photos: one place for the buttons, the keys and the right-click menu.
   Uses invoke, grid, viewer, info, filter, go and refresh from app.js. */

const icon = n => `<svg class="i" viewBox="0 0 24 24"><use href="#i-${n}"/></svg>`;
const many = (n, one = 'photo') => `${n.toLocaleString('en')} ${one}${n === 1 ? '' : 's'}`;
function make(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text !== undefined) n.textContent = text;
  return n;
}

/** A line at the bottom of the window; `undo` puts a button on it. */
function say(text, { bad, undo, long, label = 'Undo' } = {}) {
  const box = document.getElementById('toasts'), t = make('div', 'toast' + (bad ? ' bad' : ''));
  t.append(make('span', '', text));
  if (undo) { const b = make('button', '', label); b.onclick = () => { t.remove(); undo(); }; t.append(b); }
  box.append(t);
  while (box.children.length > 3) box.firstChild.remove();
  setTimeout(() => t.remove(), undo || long ? 10000 : bad ? 7000 : 3200);
  return t;
}
const tell = e => { say(String(e), { bad: true }); };
/** Do it, and say what went wrong if something did. -> undefined then */
const run = (command, args) => invoke(command, args).catch(tell);

/** A question in the middle of the window. -> the text typed, true, or null when cancelled */
function ask({ title, text = '', value, ok = 'OK', danger }) {
  return new Promise(done => {
    const d = make('dialog'), form = make('form'), row = make('div', 'row'), no = make('button', 'btn', 'Cancel'), yes = make('button', 'btn main' + (danger ? ' danger' : ''), ok);
    form.method = 'dialog';
    no.type = 'button';
    form.append(make('h3', '', title));
    if (text) form.append(make('p', '', text));
    const input = value === undefined ? null : make('input');
    if (input) { input.value = value; input.maxLength = 80; input.spellcheck = false; form.append(input); }
    row.append(no, yes);
    form.append(row);
    d.append(form);
    let answer = null;
    no.onclick = () => d.close();
    form.onsubmit = e => {
      e.preventDefault();
      answer = input ? input.value.trim() : true;
      if (answer) d.close(); else input.focus();
    };
    d.onclose = () => { d.remove(); done(answer || null); };
    document.body.append(d);
    d.showModal();
    (input || yes).focus();
    if (input) input.select();
  });
}

/** Items: {icon, text, key, act, on, off, strong, danger}, {head}, {stars, act}, or null for a line. */
const pop = {
  el: document.getElementById('menu'),
  open(x, y, items) {
    this.close();
    const m = this.el;
    m.replaceChildren(...items.map(it => {
      if (!it) return make('hr');
      if (it.head) return make('p', '', it.head);
      if (it.stars !== undefined) {
        const row = stars(it.stars, n => { this.close(); it.act(n); });
        row.className = 'stars';
        return row;
      }
      const b = make('button', (it.danger ? 'danger' : '') + (it.strong ? ' strong' : ''));
      b.innerHTML = it.icon ? icon(it.icon) : '';
      b.append(make('span', '', it.text));
      if (it.key) b.append(make('kbd', '', it.key));
      if (it.on) b.insertAdjacentHTML('beforeend', icon('check'));
      b.disabled = !!it.off;
      b.onclick = () => { this.close(); it.act(); };
      return b;
    }));
    m.hidden = false;
    const r = m.getBoundingClientRect();
    m.style.left = Math.max(8, Math.min(x, innerWidth - r.width - 8)) + 'px';
    m.style.top = Math.max(8, y + r.height > innerHeight - 8 ? Math.min(y, innerHeight - 8) - r.height : y) + 'px';
    (m.querySelector('.strong') || m).focus({ preventScroll: true });
  },
  get shown() { return !this.el.hidden; },
  close() {
    // which button of the menu bar it hung from, and when it went: skins.js
    if (this.shown) { this.closed = performance.now(); this.last = this.from; }
    this.from?.classList.remove('on');
    this.from = null;
    this.el.hidden = true; this.el.replaceChildren();
  },
  key(e) {
    const l = [...this.el.querySelectorAll('button:enabled')], at = l.indexOf(document.activeElement);
    if (e.key === 'Escape') this.close();
    else if (e.key === 'ArrowDown') l[(at + 1) % l.length]?.focus();
    else if (e.key === 'ArrowUp') l[(at - 1 + l.length) % l.length]?.focus();
    else if ((e.key === 'Enter' || e.key === ' ') && at >= 0) return;
    e.preventDefault();
  },
};
addEventListener('pointerdown', e => { if (pop.shown && !pop.el.contains(e.target)) { pop.close(); e.stopPropagation(); } }, true);
addEventListener('blur', () => pop.close());

/** Five stars to click; the one already set takes the rating away. */
function stars(now, act) {
  const row = make('div', 'rate');
  for (let n = 1; n <= 5; n++) {
    const b = make('button', n <= now ? 'on' : '', '★');
    b.title = n === now ? 'No rating' : many(n, 'star');
    b.onclick = () => act(n === now ? 0 : n);
    row.append(b);
  }
  return row;
}

const act = {
  /** What a key or a button is about: the open photo, the selection, or the one the keyboard is on. */
  ids() {
    if (!viewer.closed()) return [viewer.id];
    return grid.sel.size ? grid.selected() : grid.at >= 0 ? [grid.rows.ids[grid.at]] : [];
  },

  async favorite(ids) {
    const { all_favorite: all } = await invoke('about', { ids });
    grid.mark(ids, f => all ? f & ~1 : f | 1);
    viewer.heart(!all);
    try { await invoke('favorite', { ids, on: !all }); }
    catch (e) { tell(e); return refresh(true); }
    if (ids.length > 1) say(all ? `${many(ids.length)} no longer favorites.` : `${many(ids.length)} added to favorites.`);
  },
  async rate(ids, n) {
    try { await invoke('rate', { ids, stars: n }); } catch (e) { return tell(e); }
    if (ids.length > 1 || viewer.closed()) say(n ? `${'★'.repeat(n)}  ${many(ids.length)}` : `Rating removed from ${many(ids.length)}.`);
  },

  async albums(ids, x, y) {
    const { albums } = await invoke('about', { ids });
    pop.open(x, y, [
      { head: `Album for ${ids.length === 1 ? 'this photo' : many(ids.length)}` },
      ...info.albums.map(a => {
        const on = albums.includes(a.id);
        return { icon: 'album', text: a.name, on, act: () => on ? act.leave(ids, a) : act.join(ids, a) };
      }),
      info.albums.length ? null : undefined,
      { icon: 'plus', text: 'New album…', act: () => act.newAlbum(ids) },
    ].filter(i => i !== undefined));
  },
  async join(ids, a) {
    if (await run('album_add', { album: a.id, ids }) !== undefined) say(`Added ${many(ids.length)} to ${a.name}.`);
  },
  async leave(ids, a) {
    if (await run('album_remove', { album: a.id, ids }) !== undefined) say(`Took ${many(ids.length)} out of ${a.name}.`, { undo: () => act.join(ids, a) });
  },
  async newAlbum(ids, called = '') {
    const name = await ask({ title: 'New album', text: ids.length ? `${many(ids.length)} will go into it.` : '', value: called.slice(0, 80), ok: 'Create' });
    if (!name) return;
    const there = info.albums.some(a => a.name === name), id = await run('album_new', { name, ids });
    if (id) say(ids.length ? `Added ${many(ids.length)} to ${name}.` : there ? `${name} is already there.` : `${name} is ready.`);
  },
  albumMenu(a, x, y) {
    pop.open(x, y, [
      { head: a.name },
      { icon: 'pen', text: 'Rename…', act: async () => {
        const name = await ask({ title: 'Rename album', value: a.name, ok: 'Rename' });
        if (name && name !== a.name) run('album_rename', { album: a.id, name });
      } },
      { icon: 'trash', text: 'Delete album…', danger: true, act: async () => {
        if (!await ask({ title: `Delete ${a.name}?`, text: 'Only the album goes. The photos stay in the library.', ok: 'Delete album', danger: true })) return;
        const had = await run('album_delete', { album: a.id });
        if (!had) return;
        if (filter.album_id === a.id) go({});
        say(`${a.name} is deleted.`, { undo: () => run('album_new', { name: a.name, ids: had }) });
      } },
    ]);
  },

  async copy(ids) { const text = await run('copy', { ids }); if (text) say(text); },
  drag(ids) { invoke('drag', { ids }); },

  async recycle(ids) {
    const { count, bytes } = await invoke('about', { ids });
    if (!count) return;
    if (!await ask({ title: `Move ${count === 1 ? 'this photo' : many(count)} to the Recycle Bin?`, text: `${humanSize(bytes)}. You can bring ${count === 1 ? 'it' : 'them'} back from Recently deleted.`, ok: 'Move to Recycle Bin', danger: true })) return;
    const out = await run('recycle', { ids });
    if (!out) return;
    const n = out.done.length, at = viewer.index;
    if (n) {
      grid.drop(out.done);
      if (!viewer.closed()) { if (grid.rows.ids.length) viewer.open(Math.min(at, grid.rows.ids.length - 1)); else viewer.close(); }
    }
    const undo = n ? () => act.restore(out.done) : undefined;
    if (out.error || n < count) say(`${n} of ${count} moved to the Recycle Bin${out.error ? ': ' + out.error : ''}`, { bad: true, undo });
    else say(`${many(n)} moved to the Recycle Bin.`, { undo });
  },
  async restore(ids) {
    say(ids.length === 1 ? 'Bringing it back…' : `Bringing ${many(ids.length)} back…`);
    const out = await run('restore', { ids });
    if (!out) return;
    if (out.missing) say(`${out.done.length} restored, ${out.missing} not found in the Recycle Bin.`, { bad: true, undo: () => invoke('open_bin'), label: 'Open Recycle Bin' });
    else say(`${many(out.done.length)} restored.`);
  },

  async convert(ids) {
    const { count, pngs, png_bytes: bytes } = await invoke('about', { ids });
    if (!pngs) return say('Only PNGs can be converted.');
    const { jpeg_quality: q } = await invoke('settings');
    const text = `${humanSize(bytes)} now, usually a tenth to a fifth of that as JPG (quality ${q}). The originals go to the Recycle Bin. Favorites, albums and names stay.` + (pngs < count ? ` ${count - pngs} of the selected are not PNGs and stay as they are.` : '');
    if (!await ask({ title: `Convert ${many(pngs)} to JPG?`, text, ok: 'Convert' })) return;
    const out = await run('convert', { ids });
    if (!out) return;
    grid.clear();
    const freed = `${many(out.done)} converted, ${humanSize(Math.max(0, out.saved))} freed.`;
    if (out.errors.length) say(`${out.done ? freed + ' ' : ''}${many(out.errors.length)} could not be: ${out.errors[0]}`, { bad: true });
    else say(freed);
  },

  /* ---- to other people and other places */
  /** Everything one photo can be sent to or made into. */
  sending(p, x, y) {
    pop.open(x, y, [
      { icon: 'send', text: 'Send to Discord', act: () => act.discord(p) },
      { icon: 'card', text: 'Save with a caption', act: () => act.saved('card', { id: p.id }, 'Saved with its caption.') },
      { icon: 'desk', text: 'Put it on the desktop', act: async () => { const t = await run('wallpaper', { id: p.id }); if (t) say(t); } },
      { icon: 'frame', text: 'Send to the frame in my world…', act: () => act.frame(p) },
      { icon: 'ipod', text: 'Send to iPod', act: () => act.ipod([p.id], x, y) },
      { icon: 'note', text: 'Write an XMP file…', act: () => act.xmp([p.id]) },
    ]);
  },
  /** Taken where not everybody could come in. */
  closed: p => ['friends+', 'friends', 'invite+', 'invite', 'group-members'].includes(p.instance)
    ? `It was taken in a ${INSTANCES[p.instance] || p.instance} instance: the people in it may not expect to see it elsewhere.` : '',
  async discord(p) {
    const { webhook } = await invoke('settings');
    if (!webhook) return say('Set up your Discord channel in Settings first.', { bad: true, undo: () => { viewer.close(); side('settings'); }, label: 'Settings' });
    const note = act.closed(p);
    if (note && !await ask({ title: 'Send this photo to Discord?', text: note, ok: 'Send' })) return;
    const wait = say('Sending to Discord…'), text = await run('discord', { id: p.id });
    wait.remove();
    if (text) say(text);
  },
  async frame(p) {
    const { frame } = await invoke('settings');
    if (!frame.dir) return say('Choose a folder for the frame in Settings first.', { bad: true, undo: () => { viewer.close(); side('settings'); }, label: 'Settings' });
    if (!await ask({ title: 'Put this photo in the frame?', text: `Everyone who visits the world can see it. It goes to ${frame.dir}${frame.cmd ? ', and your command sends it on' : ''}. ${act.closed(p)}`, ok: 'Put it there' })) return;
    const wait = frame.cmd && say('Sending it to the frame…'), text = await run('frame', { id: p.id });
    if (wait) wait.remove();
    if (text) say(text);
  },
  /** Something for the exports folder. `text`: what to say, or how to say it from the answer. */
  async saved(what, args, text) {
    const wait = setTimeout(() => say('Drawing it…'), 700), out = await run(what, args);
    clearTimeout(wait);
    if (!out) return;
    const [name, n] = [].concat(out);
    say(typeof text === 'function' ? text(n) : text, { undo: () => invoke('show_export', { name }), label: 'Show in folder' });
  },
  sheet(ids, title, sub = '') {
    act.saved('sheet', { ids, title, sub }, n => n < ids.length ? `Contact sheet saved, with ${n} of the ${ids.length.toLocaleString('en')} on it.` : 'Contact sheet saved.');
  },
  async xmp(ids) {
    const about = await run('sidecars', { ids, write: false });
    if (!about || !about.count) return;
    const text = `Bridge, Lightroom and darktable read the world, the people and the avatar from it. The photos themselves stay as they are.`
      + (about.foreign ? ` ${about.foreign} already ${about.foreign === 1 ? 'has' : 'have'} one from another program; that is kept as a .bak copy.` : '')
      + (about.twice ? ` ${about.twice} share a name with another one here and are left out.` : '');
    if (!await ask({ title: `Write an XMP file beside ${many(about.count)}?`, text, ok: 'Write' })) return;
    const out = await run('sidecars', { ids, write: true });
    if (out) say(out.error ? `${out.done} of ${out.count} written: ${out.error}` : `${many(out.done, 'XMP file')} written.`, { bad: !!out.error });
  },

  /* ---- long copies: how far they are is in the corner of the window */
  async ipod(ids, x, y) {
    const l = await invoke('ipods'), send = drive => run('to_ipod', { ids, drive });
    if (l.length > 1) return pop.open(x, y, [{ head: 'Which iPod?' }, ...l.map(d => ({ icon: 'ipod', text: d, act: () => send(d) }))]);
    if (l.length) return send(l[0]);
    say('No iPod found. It has to be connected in disk mode.', { bad: true, label: 'Choose its drive…', undo: async () => { const d = await run('pick_folder'); if (d) send(d); } });
  },
  async backup(to) {
    const p = await run('backup_plan', { to });
    if (!p) return;
    if (p.free !== null && p.free < p.bytes * 1.01) return say(`It needs ${humanSize(p.bytes)}, and there is ${humanSize(p.free)} free on that drive.`, { bad: true });
    const text = (p.count ? `${humanSize(p.bytes)} to ${to}. ` : `Only the library itself goes to ${to}: albums, favorites and names. `)
      + (p.there ? `${many(p.there)} ${p.there === 1 ? 'is' : 'are'} there already. ` : '')
      + (p.gone ? `${many(p.gone)} cannot be reached at the moment and ${p.gone === 1 ? 'is' : 'are'} left out. ` : '')
      + 'No photo there is ever deleted or replaced.'
      + (p.same_drive ? ' This folder is on the same drive as your photos: it does not help if that drive fails.' : '');
    if (await ask({ title: p.count ? `Back up ${many(p.count)}?` : 'All photos are backed up', text, ok: 'Back up' })) run('backup_run', { to });
  },
  async headset() {
    const wait = say('Looking for a headset…', { long: true });
    let p;
    try { p = await invoke('headset_look'); }
    catch (e) {
      if (e !== 'no adb') return tell(e);
      return say('adb is needed to talk to a headset. It comes with SideQuest and with Android’s platform-tools.', { bad: true, label: 'It is in this folder…', undo: async () => {
        const f = await run('pick_folder');
        if (f && await run('set', { key: 'adb_path', value: f.replace(/[\\/]$/, '') + '\\adb.exe' }) !== undefined) act.headset();
      } });
    } finally { wait.remove(); }
    if (!p.count) return say(p.old ? `Nothing new on the ${p.model}: all ${many(p.old)} were here before.` : `No VRChat photos on the ${p.model}.`, { long: true });
    const text = `${humanSize(p.bytes)}, to ${p.to}. ${p.old ? `${many(p.old)} on it were here before and are left out. ` : ''}Nothing on the headset changes. Keep it awake until it is done.`;
    if (await ask({ title: `Copy ${many(p.count)} from the ${p.model}?`, text, ok: 'Copy' })) run('headset_run');
  },

  /** The right-click menu of one photo or a selection. */
  async menu(ids, x, y) {
    if (filter.deleted) return pop.open(x, y, [
      { icon: 'back', text: 'Restore', act: () => act.restore(ids) },
      { icon: 'trash', text: 'Open Recycle Bin', act: () => invoke('open_bin') },
    ]);
    const one = ids.length === 1 ? await invoke('photo', { id: ids[0] }) : null, all = await invoke('about', { ids });
    const list = [];
    if (one && viewer.closed()) list.push({ icon: 'full', text: 'Open', act: () => { const i = grid.rows.ids.indexOf(one.id); if (i >= 0) { grid.select(i); viewer.open(i); } } });
    if (!one) list.push({ head: many(ids.length) });
    list.push({ icon: 'heart', text: all.all_favorite ? 'Remove from favorites' : 'Add to favorites', act: () => act.favorite(ids) },
      { stars: all.rating || 0, act: n => act.rate(ids, n) },
      { icon: 'album', text: 'Add to album…', act: () => act.albums(ids, x, y) });
    const inAlbum = info.albums.find(a => a.id === filter.album_id);
    if (inAlbum) list.push({ icon: 'close', text: `Remove from ${inAlbum.name}`, act: () => act.leave(ids, inAlbum) });
    list.push(null, { icon: 'copy', text: one ? 'Copy' : 'Copy files', act: () => act.copy(ids) });
    if (one && !one.video) list.push({ icon: 'send', text: 'Send and save…', act: () => act.sending(one, x, y) });
    if (!one) list.push({ icon: 'ipod', text: 'Send to iPod', act: () => act.ipod(ids, x, y) }, { icon: 'sheet', text: 'Make a contact sheet', act: async () => { const first = await invoke('photo', { id: ids[0] }); act.sheet(ids, first?.world || 'VRChat', many(ids.length)); } },
      { icon: 'note', text: 'Write XMP files…', act: () => act.xmp(ids) });
    if (all.pngs) list.push({ icon: 'shrink', text: 'Convert to JPG…', act: () => act.convert(ids) });
    if (one) {
      list.push({ icon: 'folder', text: 'Show in folder', act: () => invoke('reveal', { id: one.id }) });
      const look = f => () => { viewer.close(); go(f); };
      if (one.world_id) list.push({ icon: 'globe', text: `All photos in ${one.world || 'this world'}`, act: look({ world_id: one.world_id, label: one.world }) });
      if (one.avatar) list.push({ icon: 'person', text: `All photos wearing ${one.avatar}`, act: look({ avatar: one.avatar, label: one.avatar }) });
    }
    list.push(null, { icon: 'trash', text: 'Move to Recycle Bin…', danger: true, act: () => act.recycle(ids) });
    pop.open(x, y, list);
  },

  /** Keys that mean the same in the grid and on a large photo. */
  key(e) {
    const ids = pages.now && viewer.closed() ? [] : act.ids(), k = e.key.toLowerCase();
    if (!ids.length || e.altKey) return false;
    if (e.ctrlKey) { if (k !== 'c' || String(getSelection())) return false; act.copy(ids); return true; }
    if (filter.deleted) return false;
    if (k === 'f') act.favorite(ids);
    else if (k === 'delete') act.recycle(ids);
    else if (/^[0-5]$/.test(k)) act.rate(ids, +k);
    else return false;
    return true;
  },

  /** The bar that appears with a selection. Its buttons stay put while the numbers change: they may be under a finger. */
  async bar() {
    const bar = document.getElementById('selbar'), n = grid.sel.size;
    if (!n) { bar.hidden = true; return; }
    const ids = grid.selected(), all = await invoke('about', { ids }), album = info.albums.find(a => a.id === filter.album_id);
    if (grid.sel.size !== n) return;
    bar.querySelector('b').textContent = `${n.toLocaleString('en')} selected  ·  ${humanSize(all.bytes)}`;
    const kind = `${!!filter.deleted} ${!!filter.clean} ${album ? album.name : ''}`;
    if (bar.kind !== kind) {
      bar.kind = kind;
      const button = (ic, title, fn) => { const b = make('button', 'icon ' + ic); b.innerHTML = icon(ic); b.title = title; b.onclick = fn; return b; };
      const above = fn => e => { const r = e.currentTarget.getBoundingClientRect(); fn(r.left, r.top - 8); };
      bar.querySelector('div').replaceChildren(...(filter.deleted ? [button('back', 'Restore', () => act.restore(grid.selected()))] : [
        button('heart', 'Favorite (F)', () => act.favorite(grid.selected())),
        button('star', 'Rate (0 to 5)', above(async (x, y) => {
          const { rating } = await invoke('about', { ids: grid.selected() });
          pop.open(x, y, [{ stars: rating || 0, act: s => act.rate(grid.selected(), s) }]);
        })),
        button('album', 'Add to album', above((x, y) => act.albums(grid.selected(), x, y))),
        ...(album ? [button('minus', `Remove from ${album.name}`, () => act.leave(grid.selected(), album))] : []),
        button('copy', 'Copy files (Ctrl+C)', () => act.copy(grid.selected())),
        ...(filter.clean ? [button('shrink', 'Convert to JPG', () => act.convert(grid.selected()))] : []),
        button('trash', 'Move to Recycle Bin (Del)', () => act.recycle(grid.selected())),
      ]));
    }
    bar.querySelector('.heart')?.classList.toggle('on', all.all_favorite);
    bar.hidden = false;
  },
};
