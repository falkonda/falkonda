// What the pages share. They work without it; it adds the colours, the search, the board that
// changes while you scroll, and the copy buttons.

const root = document.documentElement;
const calm = matchMedia('(prefers-reduced-motion: reduce)');

// Colours: as the system has them until someone picks.
document.querySelector('[data-theme-switch]').addEventListener('click', () => {
  const now = root.dataset.theme ?? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark');
  const next = now === 'light' ? 'dark' : 'light';
  const apply = () => { root.dataset.theme = next; };
  try { localStorage.setItem('theme', next); } catch { /* not allowed to remember */ }
  if (document.startViewTransition && !calm.matches) document.startViewTransition(apply); else apply();
});

// The board: --s is the step in the middle of the window, with the way to the next as a fraction.
const story = document.querySelector('.story');
if (story) {
  const board = story.querySelector('.board');
  const steps = [...story.querySelectorAll('.step')];
  let waiting = false;
  const draw = () => {
    waiting = false;
    const middles = steps.map((s) => { const b = s.getBoundingClientRect(); return b.top + b.height / 2 - innerHeight / 2; });
    let at = middles.findLastIndex((m) => m <= 0);
    if (at < 0) at = 0;
    else if (at < steps.length - 1) at += -middles[at] / (middles[at + 1] - middles[at]);
    board.style.setProperty('--s', at.toFixed(3));
  };
  const ask = () => { if (!waiting) { waiting = true; requestAnimationFrame(draw); } };
  addEventListener('scroll', ask, { passive: true });
  addEventListener('resize', ask);
  draw();
}

// The list of pages is folded on narrow windows.
const pages = document.querySelector('.pages');
if (pages) {
  const narrow = matchMedia('(max-width: 999px)');
  const fold = () => { pages.open = !narrow.matches; };
  narrow.addEventListener('change', fold);
  fold();
  // The page that is open can be far down in the list.
  const here = pages.querySelector('[aria-current]');
  const list = here?.closest('nav');
  if (here && !narrow.matches) { const box = [pages, list].find((b) => b.scrollHeight > b.clientHeight + 4) ?? pages; box.scrollTop = here.offsetTop - box.clientHeight / 2; }
}

// On this page: the heading that was passed last.
const toc = [...document.querySelectorAll('.toc a')];
if (toc.length) {
  const heads = toc.map((a) => document.getElementById(decodeURIComponent(a.hash.slice(1))));
  const mark = () => {
    const end = innerHeight + scrollY >= document.body.scrollHeight - 4;
    const at = end ? heads.length - 1 : heads.findLastIndex((h) => h && h.getBoundingClientRect().top < 140);
    toc.forEach((a, i) => (i === at ? a.setAttribute('aria-current', 'true') : a.removeAttribute('aria-current')));
  };
  addEventListener('scroll', mark, { passive: true });
  mark();
}

for (const pre of document.querySelectorAll('.prose pre')) {
  const button = Object.assign(document.createElement('button'), { type: 'button', className: 'copy', textContent: 'Copy' });
  button.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(pre.querySelector('code').innerText.trimEnd()); button.textContent = 'Copied'; }
    catch { button.textContent = 'Not allowed'; }
    setTimeout(() => { button.textContent = 'Copy'; }, 1600);
  });
  const box = Object.assign(document.createElement('div'), { className: 'code' });
  // Commands wrap on a phone. Those with their explanation beside them don't, as it would come below the wrong line.
  if (pre.querySelector('[data-lang=sh]') && !/\S {2,}# /.test(pre.textContent)) box.classList.add('wraps');
  pre.replaceWith(box);
  box.append(pre, button);
}

// A picture opens as large as the window. Small ones, such as a sign in a sentence, stay as they are.
const large = Object.assign(document.createElement('dialog'), { className: 'large', ariaLabel: 'Picture' });
large.addEventListener('click', () => large.close());
document.body.append(large);
for (const picture of document.querySelectorAll('.prose p > img')) {
  if (picture.closest('a')) continue;
  picture.classList.add('opens');
  picture.tabIndex = 0;
  const show = () => { large.replaceChildren(Object.assign(new Image(), { src: picture.currentSrc || picture.src, alt: picture.alt })); large.showModal(); };
  picture.addEventListener('click', show);
  picture.addEventListener('keydown', (e) => { if (e.key === 'Enter') show(); });
}

// Search: Pagefind, loaded when it is first opened.
const find = document.querySelector('.find');
const input = find.querySelector('input');
const hits = find.querySelector('.find__hits');
const note = find.querySelector('.find__note');
let engine;
let turn = 0;

const open = () => {
  if (!find.open) find.showModal();
  input.select();
  engine ??= import(document.body.dataset.search);
  engine.catch(() => { note.textContent = 'The search could not be loaded.'; });
};
document.querySelector('[data-open-search]').addEventListener('click', open);
addEventListener('keydown', (e) => {
  const typing = e.target.closest?.('input, textarea, [contenteditable]');
  if ((e.key === '/' && !typing) || (e.key === 'k' && (e.ctrlKey || e.metaKey))) { e.preventDefault(); open(); }
});
find.addEventListener('click', (e) => { if (e.target === find || e.target.closest('a')) find.close(); });

input.addEventListener('input', async () => {
  const mine = ++turn;
  const text = input.value.trim();
  if (!text) { hits.replaceChildren(); note.textContent = ''; return; }
  const search = await (await engine).search(text);
  const found = await Promise.all(search.results.slice(0, 6).map((r) => r.data()));
  if (mine !== turn) return;
  hits.replaceChildren(...found.map((page) => {
    // The part of the page that fits best, so that the link leads to its heading.
    const best = page.sub_results.toSorted((a, b) => b.locations.length - a.locations.length)[0] ?? page;
    const a = Object.assign(document.createElement('a'), { href: best.url });
    const name = document.createElement('b');
    name.textContent = best.title && best.title !== page.meta.title ? `${page.meta.title}: ${best.title}` : page.meta.title;
    const line = document.createElement('span');
    line.innerHTML = best.excerpt; // our own text, escaped by Pagefind, with <mark> around the words
    a.append(name, line);
    const li = document.createElement('li');
    li.append(a);
    return li;
  }));
  note.textContent = found.length ? '' : `Nothing found for "${text}".`;
});
find.addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && !(e.key === 'Enter' && e.target === input)) return;
  const links = [...hits.querySelectorAll('a')];
  if (e.key === 'Enter') { e.preventDefault(); links[0]?.click(); return; }
  e.preventDefault();
  const at = links.indexOf(document.activeElement) + (e.key === 'ArrowDown' ? 1 : -1);
  (links[at] ?? input).focus();
});

// Films of the guide: one plays while most of it can be seen, and starts anew when one comes back to it. A click stops it.
const films = [...document.querySelectorAll('.film video')];
if (films.length) {
  const PLAY = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5 3l12 7-12 7z"/></svg>';
  const STOP = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 3h4v14H4zM12 3h4v14h-4z"/></svg>';
  const LARGER = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M8 3H3v5M12 3h5v5M8 17H3v-5M12 17h5v-5"/></svg>';
  const seen = new IntersectionObserver((l) => l.forEach(({ target: v, isIntersecting }) => {
    if (!isIntersecting) v.pause();
    else if (!calm.matches && !v.dataset.stopped) { v.currentTime = 0; v.play().catch(() => {}); }
  }), { threshold: 0.6 });
  for (const v of films) {
    const box = v.parentElement;
    const button = Object.assign(document.createElement('button'), { type: 'button' });
    const bar = document.createElement('i');
    const show = () => { box.classList.toggle('waits', v.paused); button.innerHTML = v.paused ? PLAY : STOP; button.ariaLabel = v.paused ? 'Play' : 'Stop'; };
    const flip = () => { if (v.paused) { delete v.dataset.stopped; v.play().catch(() => {}); } else { v.dataset.stopped = '1'; v.pause(); } };
    const run = () => { if (v.duration) box.style.setProperty('--p', v.currentTime / v.duration); if (!v.paused) requestAnimationFrame(run); };
    v.controls = false;
    v.addEventListener('play', () => { show(); run(); });
    v.addEventListener('pause', show);
    v.addEventListener('click', flip);
    button.addEventListener('click', flip);
    const larger = Object.assign(document.createElement('button'), { type: 'button', className: 'larger', ariaLabel: 'Fill the screen', innerHTML: LARGER });
    larger.addEventListener('click', () => { if (document.fullscreenElement) document.exitFullscreen(); else box.requestFullscreen(); });
    box.append(bar, button);
    if (box.requestFullscreen) box.append(larger);
    show();
    seen.observe(v);
  }
}
