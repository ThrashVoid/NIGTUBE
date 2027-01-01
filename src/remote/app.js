'use strict';
// SkewPlay's phone remote. It waits for news from the PC, and moves the time on by itself between them.
const $ = id => document.getElementById(id);
const body = document.body;
const draw = inner => `<svg viewBox="0 0 24 24" aria-hidden="true">${inner}</svg>`;
const icons = {
  like: draw('<path d="M12 20.3C7 16.6 3.5 13.400 3.500 9.500a4.600 4.600 0 0 1 8.500-2.500 4.600 4.600 0 0 1 8.500 2.500c0 3.900-3.500 7.100-8.500 10.800z"/>'),
  shuffle: draw('<path d="M3 7h3.500c5 0 6 10 11 10H21M18 14l3 3-3 3M3 17h3.500c1.600 0 2.700-1 3.600-2.400M14 9.400C14.900 8 16 7 17.500 7H21M18 4l3 3-3 3"/>'),
  repeat: draw('<path d="M4 11V9.500A3.500 3.500 0 0 1 7.500 6H20M17 3l3 3-3 3M20 13v1.500a3.500 3.500 0 0 1-3.500 3.500H4M7 21l-3-3 3-3"/>'),
  previous: draw('<path d="M18 6v12l-9-6zM6.500 6v12"/>'), next: draw('<path d="M6 6v12l9-6zM17.500 6v12"/>'),
  quiet: draw('<path d="M5 9.500v5h3l4 3.500V6L8 9.500z"/>'), loud: draw('<path d="M3 9.500v5h3l4 3.500V6L6 9.500zM14 9a4 4 0 0 1 0 6M17 6.500a8 8 0 0 1 0 11"/>'),
  add: draw('<path d="M12 5v14M5 12h14"/>'),
};
for (const name of ['like', 'shuffle', 'repeat', 'previous', 'next']) $(name).innerHTML = icons[name];
$('mini-next').innerHTML = icons.next;
for (const sign of document.querySelectorAll('.sign')) sign.innerHTML = icons[sign.dataset.icon];

let state = null, came = 0, lines = [], active = -2, found = [], readUntil = 0;
const held = {};
const clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
const fill = input => input.style.setProperty('--p', `${(input.value - input.min) / (input.max - input.min || 1) * 100}%`);

let saying;
function say(words) {
  $('say').textContent = words;
  $('say').classList.add('on');
  clearTimeout(saying);
  saying = setTimeout(() => $('say').classList.remove('on'), 3200);
}
async function ask(path, data, stop = new AbortController()) {
  const late = setTimeout(() => stop.abort(), 30000);
  try {
    const answer = await fetch(path, { signal: stop.signal, cache: 'no-store', ...(data && { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data) }) });
    const value = await answer.json().catch(() => ({}));
    if (!answer.ok) throw Object.assign(new Error(value.error || 'Something went wrong.'), { status: answer.status });
    return value;
  } finally { clearTimeout(late); }
}
async function tell(what, value, more) {
  try { await ask('/do', { what, value, ...more }); return true; }
  catch (e) {
    if (e.status === 401) showPair(); else say(e.status ? e.message : "Can't reach SkewPlay.");
    return false;
  }
}

// Pictures

function picture(box, address) {
  if (box.dataset.now === address) return;
  box.dataset.now = address;
  const old = box.querySelectorAll('img');
  const gone = () => old.forEach(i => { i.classList.remove('on'); setTimeout(() => i.remove(), 600); });
  if (!address) return gone();
  const img = new Image();
  img.alt = '';
  img.loading = box.closest('ul') ? 'lazy' : 'eager';
  img.referrerPolicy = 'no-referrer';
  if (/ytimg\.com\/.*\/(hq|sd)?default/.test(address)) img.className = 'bars';
  img.onload = () => { if (box.dataset.now === address) { img.classList.add('on'); gone(); } else img.remove(); };
  img.onerror = () => { img.remove(); gone(); };
  box.append(img);
  img.src = address;
}
function light(address) {
  const box = $('light');
  if (box.dataset.now === address) return;
  box.dataset.now = address;
  const [a, b] = box.children;
  const [next, old] = a.classList.contains('on') ? [b, a] : [a, b];
  if (!address) { old.classList.remove('on'); return; }
  next.onload = () => { if (box.dataset.now === address) { next.classList.add('on'); old.classList.remove('on'); } };
  next.onerror = () => old.classList.remove('on');
  next.referrerPolicy = 'no-referrer';
  next.src = address;
}

// What plays

const position = () => {
  if (!state) return 0;
  const { playing, waiting, speed, duration } = state.now;
  const at = state.position + (playing && !waiting ? (performance.now() - came) / 1000 * speed : 0);
  return duration > 0 ? Math.min(at, duration) : at;
};
function show() {
  const n = state.now, there = !!n.id;
  $('title').textContent = there ? n.title : 'Nothing playing';
  $('artist').textContent = there ? n.artist : 'Search for a song to start';
  $('mini-title').textContent = $('title').textContent;
  $('mini-artist').textContent = $('artist').textContent;
  document.title = there ? `${n.title} · SkewPlay` : 'SkewPlay';
  picture($('cover'), n.cover);
  picture($('back').querySelector('.cover'), n.cover);
  light(n.cover);
  document.documentElement.style.setProperty('--accent', n.accent);
  document.documentElement.style.setProperty('--stage', n.stage);
  body.classList.toggle('on', n.playing);
  body.classList.toggle('paused', !n.playing);
  body.classList.toggle('waiting', n.waiting && n.playing);
  for (const b of document.querySelectorAll('.play')) b.setAttribute('aria-label', n.playing ? 'Pause' : 'Play');
  $('like').hidden = n.liked === null;
  press($('like'), n.liked === true);
  press($('shuffle'), n.shuffle);
  press($('repeat'), n.repeat !== 'off');
  $('repeat').setAttribute('aria-label', { off: 'Repeat: off', all: 'Repeat: queue', one: 'Repeat: this song' }[n.repeat]);
  const one = $('repeat').querySelector('b');
  if (n.repeat === 'one' && !one) $('repeat').insertAdjacentHTML('beforeend', '<b>1</b>'); else if (n.repeat !== 'one' && one) one.remove();
  $('seek').max = n.duration || 1;
  $('seek').disabled = !n.duration;
  $('length').textContent = clock(n.duration);
  if (!held.volume) { $('volume').value = n.volume; fill($('volume')); }
  tick();
}
const press = (button, on) => button.setAttribute('aria-pressed', on);
function tick() {
  if (!state) return;
  const at = held.seek ? +$('seek').value : position();
  if (!held.seek) $('seek').value = at;
  fill($('seek'));
  $('at').textContent = clock(at);
  $('seek').setAttribute('aria-valuetext', `${clock(at)} of ${clock(state.now.duration)}`);
  follow();
}
setInterval(() => { if (!document.hidden) tick(); }, 100);

// Shown at once; the PC's own word comes a moment later.
function change(what, value, now) {
  state.position = position(); came = performance.now();
  Object.assign(state.now, now);
  show();
  tell(what, value).then(ok => { if (!ok) again(); });
}
for (const b of document.querySelectorAll('.play')) b.onclick = () => { if (state) change('play', !state.now.playing, { playing: !state.now.playing }); };
$('next').onclick = $('mini-next').onclick = () => tell('next');
$('previous').onclick = () => tell('previous');
$('shuffle').onclick = () => change('shuffle', !state.now.shuffle, { shuffle: !state.now.shuffle });
$('repeat').onclick = () => { const repeat = { off: 'all', all: 'one', one: 'off' }[state.now.repeat]; change('repeat', repeat, { repeat }); };
$('like').onclick = () => change('like', !state.now.liked, { liked: !state.now.liked });
$('seek').oninput = () => { held.seek = true; tick(); };
$('seek').onchange = () => {
  const to = +$('seek').value;
  held.seek = false;
  state.position = to; came = performance.now();
  tell('seek', to);
};
// The volume follows the finger, a few times a second.
let loud = null, sending = false, let_go;
async function volume() {
  if (sending) return;
  sending = true;
  while (loud !== null) { const to = loud; loud = null; await tell('volume', to); }
  sending = false;
}
$('volume').oninput = () => { held.volume = true; loud = +$('volume').value; fill($('volume')); volume(); clearTimeout(let_go); let_go = setTimeout(() => { held.volume = false; }, 900); };

// Lyrics

function words(w) {
  const box = $('words');
  lines = w.lines || [];
  active = -2;
  box.className = lines.length ? '' : 'plain';
  box.replaceChildren(...(lines.length ? lines.map(([time, text]) => {
    const b = document.createElement('button');
    b.textContent = text.trim() || '♪';
    b.onclick = () => { readUntil = 0; state.position = time - state.now.shift; came = performance.now(); tick(); tell('line', time); };
    return b;
  }) : [Object.assign(document.createElement('p'), { textContent: w.loading ? 'Looking for the lyrics…' : w.instrumental ? 'This song has no words.' : w.plain || (state.now.id ? 'No lyrics for this song.' : 'Play a song to see its lyrics.') })]));
  $('lyrics').scrollTop = 0;
  follow();
}
function follow() {
  if (!lines.length || body.dataset.view !== 'lyrics') return;
  const time = position() + state.now.shift;
  let at = -1;
  while (at + 1 < lines.length && lines[at + 1][0] <= time) at++;
  const rows = $('words').children;
  const first = active === -2;
  if (at !== active) {
    rows[active]?.classList.remove('now');
    rows[at]?.classList.add('now');
    active = at;
  } else if (!follow.back || Date.now() < readUntil) return;
  // Whoever scrolls is reading: the song's line waits a few seconds.
  follow.back = Date.now() < readUntil;
  if (follow.back) return;
  const row = rows[Math.max(at, 0)];
  $('lyrics').scrollTo({ top: row.offsetTop + row.offsetHeight / 2 - $('lyrics').clientHeight * .4, behavior: first || matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
}
const reading = () => { readUntil = Date.now() + 4000; follow.back = true; };
$('lyrics').addEventListener('touchmove', reading, { passive: true });
$('lyrics').addEventListener('wheel', reading, { passive: true });

// Lists of songs

function song(s, pick, end) {
  const row = document.createElement('li');
  row.className = 'song';
  const b = document.createElement('button');
  b.className = 'pick';
  b.innerHTML = '<span class="cover"></span><span class="names"><b></b><span></span></span>';
  b.querySelector('b').textContent = s.title;
  b.querySelector('.names span').textContent = s.artist;
  b.onclick = pick;
  row.append(b);
  if (s.length && !end) b.insertAdjacentElement('beforeend', Object.assign(document.createElement('span'), { className: 'long', textContent: s.length }));
  if (end) row.append(end);
  return row;
}
function list(box, rows, songs, hint) {
  if (!rows.length) rows = [Object.assign(document.createElement('li'), { className: 'hint', textContent: hint })];
  box.replaceChildren(...rows);
  songs.forEach((s, i) => picture(rows[i].querySelector('.cover'), s.cover));
}
function queue(q) {
  const songs = q.songs || [];
  const rows = songs.map(s => song(s, () => tell('queued', s.id)));
  if (q.current && rows.length) rows[0].classList.add('now');
  list($('songs'), rows, songs, 'The queue is empty. Search for a song to start one.');
}
let looked = 0, soon;
async function look() {
  const words = $('query').value.trim();
  const mine = ++looked;
  clearTimeout(soon);
  if (!words) { $('found').replaceChildren(); return; }
  if (!$('found').querySelector('.song')) list($('found'), [], [], 'Searching…');
  try {
    found = await ask(`/search?q=${encodeURIComponent(words)}`);
    if (mine !== looked) return;
    const among = found.map(s => s.id);
    list($('found'), found.map(s => {
      const add = document.createElement('button');
      add.className = 'icon';
      add.innerHTML = icons.add;
      add.setAttribute('aria-label', `Add ${s.title} to the queue`);
      add.onclick = async () => { if (await tell('add', s.id)) say('Added to the queue'); };
      return song(s, () => tell('song', s.id, { among }), add);
    }), found, 'Nothing found. Try other words.');
  } catch (e) {
    if (e.status === 401) return showPair();
    if (mine === looked) list($('found'), [], [], e.status ? e.message : "Can't reach SkewPlay.");
  }
}
$('query').oninput = () => { clearTimeout(soon); soon = setTimeout(look, 600); };
$('find').onsubmit = e => { e.preventDefault(); $('query').blur(); look(); };

// The four views

function view(to) {
  body.dataset.view = to;
  const tabs = [...document.querySelectorAll('nav button')];
  tabs.forEach((t, i) => {
    if (t.dataset.to === to) { t.setAttribute('aria-current', 'page'); $('mark').style.transform = `translateX(${i * 100}%)`; } else t.removeAttribute('aria-current');
  });
  if (to === 'lyrics') { rest(); follow(); }
}
function rest() { $('words').children[active]?.classList.remove('now'); active = -2; readUntil = 0; }
for (const t of document.querySelectorAll('nav button')) t.onclick = () => view(t.dataset.to);
$('back').onclick = () => view('playing');

// Pairing

function showPair(why = '') {
  state = null;
  $('app').hidden = true;
  $('pair').hidden = false;
  $('pair-error').textContent = why;
}
async function pair(code) {
  try { await ask('/pair', { code }); $('pair').hidden = true; $('code').value = ''; again(); }
  catch (e) { showPair(e.status ? e.message : "Can't reach SkewPlay. Is this phone on the same Wi-Fi as the PC?"); $('code').value = ''; }
}
$('code').oninput = () => {
  const digits = $('code').value.replace(/\D/g, '').slice(0, 6);
  $('code').value = digits.length > 3 ? `${digits.slice(0, 3)} ${digits.slice(3)}` : digits;
  $('pair-error').textContent = '';
};
$('pair').onsubmit = e => { e.preventDefault(); pair($('code').value.replace(/\D/g, '')); };

// News from the PC

let round = 0, had = {}, waiting;
async function listen() {
  const mine = ++round;
  waiting?.abort();
  let wait = 500, lost = false;
  while (mine === round && !document.hidden) {
    try {
      const fresh = await ask(`/state?v=${state && !lost ? state.v : 0}`, null, waiting = new AbortController());
      if (mine !== round) return;
      state = fresh; came = performance.now();
      $('pair').hidden = true;
      $('app').hidden = false;
      show();
      if (had.queue !== state.queue) { const q = state.queue; queue(await ask('/queue')); had.queue = q; }
      if (had.words !== state.words) { const w = state.words; words(await ask('/words')); had.words = w; }
      if (lost) say('Connected again');
      lost = false; wait = 500;
    } catch (e) {
      if (mine !== round) return;
      if (e.status === 401) return showPair();
      if (!lost) say("Can't reach SkewPlay. Is it open on the PC?");
      lost = true;
      await new Promise(r => setTimeout(r, wait));
      wait = Math.min(wait * 2, 8000);
    }
  }
}
// Asks for everything anew: after an error, and when the phone is unlocked.
function again() { if (state) state.v = 0; listen(); }
document.addEventListener('visibilitychange', () => { if (document.hidden) round++; else if ($('pair').hidden) again(); });

const code = location.hash.slice(1);
if (code) history.replaceState(null, '', '/');
if (/^\d{6}$/.test(code)) ask('/state?v=0').then(again, () => pair(code)); else listen();
