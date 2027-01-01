'use strict';
// The page for soldering by hand. Whatever comes from the design is written with `textContent`, never as HTML.
(() => {
  // Before anything is changed, so that a copy can be saved.
  const clean = document.documentElement.cloneNode(true);
  const $ = (q) => document.querySelector(q);
  const read = (id) => JSON.parse(document.getElementById(id).textContent);
  const plan = read('plan');
  const PLACED = 1, SOLDERED = 2, FRONT = 0, BACK = 1, BOTH = 2;
  const STEPS = {
    hot: ['Pads below: hot air or a hot plate', 'An iron can’t reach all of its pads, as some lie below it'],
    fine: ['Fine legs', 'Do these while there is room around them'],
    flat: ['On the surface, low ones first', ''],
    through: ['Legs through the board', 'Put in from this side, soldered on the other'],
    loose: ['Nothing to solder', ''],
    not: ['Do not fit', 'Leave these places empty'],
  };

  const make = (tag, look, text, ...inside) => {
    const e = document.createElement(tag);
    if (look) e.className = look;
    if (text !== undefined && text !== null) e.textContent = text;
    e.append(...inside);
    return e;
  };
  const button = (text, does, look) => {
    const b = make('button', look, text);
    b.type = 'button';
    b.onclick = does;
    return b;
  };
  const press = (b, on) => b.setAttribute('aria-pressed', on);

  // ---- What is done. Kept by the browser, and in a saved copy.

  const KEY = 'falkonda soldering: ' + plan.name;
  const empty = { at: 0, copy: 1, copies: 1, variant: '', ticks: {} };
  const usable = (s) => (s && typeof s === 'object' && s.ticks && typeof s.ticks === 'object' ? { ...empty, ...s } : null);
  const say = (text) => {
    $('#warning').textContent = text;
    $('#warning').hidden = !text;
  };
  const NOT_KEPT = 'This browser doesn’t keep your ticks. Press “Save a copy” before you close the page.';
  const stored = () => {
    try {
      return usable(JSON.parse(localStorage.getItem(KEY)));
    } catch {
      return null;
    }
  };
  const inside = usable(read('ticks'));
  const before = stored();
  // The later one counts: of the copy that was opened, or of this browser.
  let kept = [inside, before].filter(Boolean).sort((a, b) => b.at - a.at)[0] || { ...empty };
  const keep = () => {
    kept.at = Date.now();
    try {
      localStorage.setItem(KEY, JSON.stringify(kept));
    } catch {
      say(NOT_KEPT);
    }
  };
  try {
    localStorage.setItem(KEY + ' test', '1');
    localStorage.removeItem(KEY + ' test');
  } catch {
    say(NOT_KEPT);
  }

  // ---- The chosen variant, with what each part is in it.

  let variant, role;
  const choose = (name) => {
    variant = plan.variants.find((v) => v.name === name) || plan.variants[0];
    kept.variant = variant.name;
    role = new Array(plan.parts.length).fill(null);
    for (const line of variant.lines) for (const p of line.parts) role[p] = line;
  };
  choose(kept.variant);
  const isOut = (line) => line.step === 'not';
  const what = (p) => role[p].value + ' ' + role[p].package;
  const ticks = () => (kept.ticks[kept.copy] ||= {});
  const entry = (p) => {
    const t = role[p] && !isOut(role[p]) && Object.hasOwn(ticks(), plan.parts[p].id) && ticks()[plan.parts[p].id];
    return Array.isArray(t) ? t : null;
  };
  // A part that has another value now has to be looked at again.
  const isOther = (p) => !!entry(p) && entry(p)[1] !== what(p);
  const state = (p) => (entry(p) && !isOther(p) ? entry(p)[0] : 0);
  const has = (p, bit) => (state(p) & bit) !== 0;
  const tick = (parts, bit) => {
    parts = parts.filter((p) => role[p] && !isOut(role[p]));
    const off = parts.every((p) => has(p, bit));
    for (const p of parts) {
      // What is soldered has been placed, and what is taken off isn’t soldered.
      const now = off ? (bit === PLACED ? 0 : PLACED) : state(p) | (bit === SOLDERED ? SOLDERED | PLACED : PLACED);
      if (now) ticks()[plan.parts[p].id] = [now, what(p)];
      else delete ticks()[plan.parts[p].id];
    }
    keep();
    stale();
    list();
    card();
    progress();
  };

  // ---- What is chosen.

  const look = { view: FRONT, turn: 0, only: BOTH, order: 'step', find: '', print: true, names: true, tracks: false };
  const now = { line: null, part: null, net: 0, pad: null };
  const chosen = () => (now.part !== null ? [now.part] : now.line ? shownParts(now.line) : []);
  const shownParts = (line) => line.parts.filter((p) => look.only === BOTH || plan.parts[p].side === look.only);
  const pick = (line, part = null, pad = null, isFromBoard = false) => {
    now.line = line;
    now.part = part;
    now.pad = pad;
    now.net = pad ? pad.net : 0;
    const parts = chosen();
    if (!isFromBoard && parts.length) {
      const sides = new Set(parts.map((p) => plan.parts[p].side));
      if (look.view !== BOTH && !sides.has(look.view)) show([...sides][0]);
      for (const v of views) v.reveal(parts);
    }
    list();
    card();
    draw();
  };
  const pickNet = (net) => {
    Object.assign(now, { line: null, part: null, pad: null, net });
    list();
    card();
    draw();
  };

  // ---- The board.

  const paths = new Map();
  const path = (text) => {
    if (!paths.has(text)) paths.set(text, new Path2D(text));
    return paths.get(text);
  };
  const on = (pad, side) => (pad.on & (side + 1)) !== 0;
  const pads = [FRONT, BACK].map((side) => {
    const all = new Path2D();
    for (const part of plan.parts) for (const pad of part.pads) if (on(pad, side)) all.addPath(new Path2D(pad.shape));
    return all;
  });
  const ofNet = new Map();
  plan.parts.forEach((part, p) =>
    part.pads.forEach((pad) => {
      if (!pad.net) return;
      if (!ofNet.has(pad.net)) ofNet.set(pad.net, []);
      ofNet.get(pad.net).push([p, pad]);
    }),
  );
  for (const part of plan.parts) part.box = `M${part.corners.map((c) => c.join(' ')).join('L')}z`;
  let color = {};
  const colors = () => {
    const style = getComputedStyle(document.documentElement);
    color = new Proxy({}, { get: (_, name) => style.getPropertyValue('--' + name.replace(/_/g, '-')).trim() });
    const fixed = {};
    for (const n of 'ground board board_edge pad print body name track hole pick first first_ink net placed soldered panel text'.split(' ')) fixed[n] = color[n];
    color = fixed;
  };
  colors();
  const [W, H] = plan.size;

  class View {
    constructor(canvas) {
      this.canvas = canvas;
      this.side = Number(canvas.dataset.side);
      this.pen = canvas.getContext('2d');
      this.back = document.createElement('canvas');
      this.at = [W / 2, H / 2];
      this.scale = 0;
      this.isStale = true;
      this.hands = new Map();
      canvas.addEventListener('pointerdown', (e) => this.down(e));
      canvas.addEventListener('pointermove', (e) => this.move(e));
      canvas.addEventListener('pointerup', (e) => this.up(e, true));
      canvas.addEventListener('pointercancel', (e) => this.up(e, false));
      canvas.addEventListener('wheel', (e) => this.wheel(e), { passive: false });
      canvas.addEventListener('dblclick', () => this.fit());
    }
    get isShown() {
      return look.view === BOTH || look.view === this.side;
    }
    size() {
      const box = this.canvas.getBoundingClientRect();
      const [w, h] = [Math.round(box.width * devicePixelRatio), Math.round(box.height * devicePixelRatio)];
      if (w === this.canvas.width && h === this.canvas.height) return;
      const was = this.canvas.width && this.isFitted;
      this.canvas.width = this.back.width = w;
      this.canvas.height = this.back.height = h;
      this.isStale = true;
      if (!this.scale || was) this.fit();
    }
    // Leaves room for the buttons below.
    fit() {
      const [w, h] = [this.canvas.width, this.canvas.height - 58 * devicePixelRatio];
      const [bw, bh] = look.turn % 2 ? [H, W] : [W, H];
      this.scale = Math.max(1e-6, 0.93 * Math.min(w / bw, h / bh));
      const [mx, my] = [W / 2, H / 2];
      this.at = [mx, my];
      const low = this.toBoard(this.canvas.width / 2, this.canvas.height / 2 + 29 * devicePixelRatio);
      this.at = low;
      this.isFitted = true;
      this.redo();
    }
    // Seen from the back, left and right change places.
    matrix() {
      const [c, s] = [[1, 0], [0, 1], [-1, 0], [0, -1]][look.turn];
      const f = this.side === BACK ? -1 : 1;
      const k = this.scale;
      const [a, b, cc, d] = [k * c * f, k * s * f, -k * s, k * c];
      const [x, y] = this.at;
      return [a, b, cc, d, this.canvas.width / 2 - a * x - cc * y, this.canvas.height / 2 - b * x - d * y];
    }
    toScreen([x, y]) {
      const [a, b, c, d, e, f] = this.matrix();
      return [a * x + c * y + e, b * x + d * y + f];
    }
    toBoard(x, y) {
      const [a, b, c, d, e, f] = this.matrix();
      const det = a * d - b * c;
      return [(d * (x - e) - c * (y - f)) / det, (a * (y - f) - b * (x - e)) / det];
    }
    zoom(by, x, y) {
      const under = this.toBoard(x, y);
      const least = 0.3 * Math.min(this.canvas.width / W, this.canvas.height / H);
      this.scale = Math.min(Math.max(this.scale * by, least), 2);
      const moved = this.toBoard(x, y);
      this.at = [this.at[0] + under[0] - moved[0], this.at[1] + under[1] - moved[1]];
      this.isFitted = false;
      this.later();
    }
    pan(dx, dy) {
      const [from, to] = [this.toBoard(0, 0), this.toBoard(dx, dy)];
      this.at = [this.at[0] - to[0] + from[0], this.at[1] - to[1] + from[1]];
      this.isFitted = false;
      this.later();
    }
    // Brings parts into view that are not, and nothing else.
    reveal(parts) {
      const mine = parts.filter((p) => plan.parts[p].side === this.side);
      if (!mine.length || !this.scale) return;
      const edge = 24 * devicePixelRatio;
      const isSeen = (p) => {
        const [x, y] = this.toScreen(middle(plan.parts[p]));
        return x > edge && y > edge && x < this.canvas.width - edge && y < this.canvas.height - 2.4 * edge;
      };
      if (mine.some((p) => !isSeen(p))) {
        if (mine.length > 1) return this.fit();
        this.at = middle(plan.parts[mine[0]]);
        this.isFitted = false;
        this.redo();
      }
    }
    closer(p) {
      const [l, t, r, b] = plan.parts[p].bounds;
      this.at = middle(plan.parts[p]);
      this.scale = Math.min(2, 0.3 * Math.min(this.canvas.width, this.canvas.height) / Math.max(r - l, b - t, 500));
      this.isFitted = false;
      this.redo();
    }
    place(e) {
      const box = this.canvas.getBoundingClientRect();
      return [(e.clientX - box.left) * devicePixelRatio, (e.clientY - box.top) * devicePixelRatio];
    }
    down(e) {
      this.canvas.setPointerCapture(e.pointerId);
      this.hands.set(e.pointerId, this.place(e));
      if (this.hands.size === 1) this.isClick = this.place(e);
      else this.isClick = null;
    }
    move(e) {
      const was = this.hands.get(e.pointerId);
      if (!was) return;
      const is = this.place(e);
      if (this.isClick) {
        if (Math.hypot(is[0] - this.isClick[0], is[1] - this.isClick[1]) < 6 * devicePixelRatio) return;
        this.isClick = null;
      }
      const others = [...this.hands.entries()].filter(([id]) => id !== e.pointerId);
      this.hands.set(e.pointerId, is);
      if (!others.length) return this.pan(is[0] - was[0], is[1] - was[1]);
      const o = others[0][1];
      const far = (a) => Math.max(1, Math.hypot(a[0] - o[0], a[1] - o[1]));
      this.pan((is[0] - was[0]) / 2, (is[1] - was[1]) / 2);
      this.zoom(far(is) / far(was), (is[0] + o[0]) / 2, (is[1] + o[1]) / 2);
    }
    up(e, isDone) {
      this.hands.delete(e.pointerId);
      if (isDone && this.isClick) this.click(this.toBoard(...this.isClick));
      this.isClick = null;
    }
    wheel(e) {
      e.preventDefault();
      const lines = e.deltaMode ? 30 : 1;
      this.zoom(Math.exp(-e.deltaY * lines * (e.ctrlKey ? 0.01 : 0.0016)), ...this.place(e));
    }
    click([x, y]) {
      // A finger covers more than one point.
      const reach = (6 * devicePixelRatio) / this.scale;
      let best = null;
      plan.parts.forEach((part, p) => {
        if (!role[p]) return;
        for (const pad of part.pads) {
          if (!on(pad, this.side)) continue;
          if (Math.hypot(pad.at[0] - x, pad.at[1] - y) > 1e5) continue;
          if (this.pen.isPointInPath(path(pad.shape), ...this.untouched(x, y))) best = [-1, p, pad];
        }
        if ((best && best[0] < 0) || part.side !== this.side) return;
        const [l, t, r, b] = part.bounds;
        if (x < l - reach || x > r + reach || y < t - reach || y > b + reach) return;
        // One that is turned has more in that box than itself.
        const isTurned = part.at[2] % 90 !== 0;
        if (isTurned && !this.pen.isPointInPath(path(part.box), ...this.untouched(x, y))) return;
        const area = (r - l) * (b - t) + 1e4 * Math.hypot(x - (l + r) / 2, y - (t + b) / 2);
        if (!best || area < best[0]) best = [area, p, null];
      });
      if (!best) return pick(null);
      pick(role[best[1]], best[1], best[2], true);
      const row = $('.row.now');
      if (row) row.scrollIntoView({ block: 'nearest' });
    }
    // Points are looked up on a canvas that isn’t moved.
    untouched(x, y) {
      this.pen.setTransform(1, 0, 0, 1, 0, 0);
      return [x, y];
    }
    // While it moves, the last picture is moved along. A sharp one follows.
    later() {
      clearTimeout(this.wait);
      this.wait = setTimeout(() => this.redo(), 90);
      draw();
    }
    redo() {
      clearTimeout(this.wait);
      this.isStale = true;
      draw();
    }
    draw() {
      if (!this.isShown) return;
      this.size();
      if (!this.canvas.width || !this.canvas.height) return;
      const is = this.matrix();
      if (this.isStale) {
        this.rest(this.back.getContext('2d'), is);
        this.drawn = is;
        this.isStale = false;
      }
      const pen = this.pen;
      pen.setTransform(1, 0, 0, 1, 0, 0);
      pen.fillStyle = color.ground;
      pen.fillRect(0, 0, this.canvas.width, this.canvas.height);
      const moved = new DOMMatrix(is).multiply(new DOMMatrix(this.drawn).inverse());
      pen.setTransform(moved);
      pen.drawImage(this.back, 0, 0);
      this.marks(pen, is);
    }
    // Everything that stays while one chooses parts.
    rest(pen, is) {
      pen.setTransform(1, 0, 0, 1, 0, 0);
      pen.fillStyle = color.ground;
      pen.fillRect(0, 0, this.back.width, this.back.height);
      pen.setTransform(...is);
      pen.lineCap = pen.lineJoin = 'round';
      const px = 1 / this.scale;
      const side = plan.sides[this.side];
      pen.fillStyle = color.board;
      pen.strokeStyle = color.board_edge;
      pen.lineWidth = 1.5 * devicePixelRatio * px;
      if (plan.shape) {
        pen.fill(path(plan.shape), 'evenodd');
        pen.stroke(path(plan.shape));
      }
      if (look.tracks) {
        pen.strokeStyle = color.track;
        for (const [, width, way] of side.tracks) {
          pen.lineWidth = width;
          pen.stroke(path(way));
        }
      }
      pen.fillStyle = color.pad;
      pen.fill(pads[this.side]);
      if (look.print) {
        pen.strokeStyle = pen.fillStyle = color.print;
        for (const [width, way] of side.lines) {
          pen.lineWidth = width;
          pen.stroke(path(way));
        }
        if (side.areas) pen.fill(path(side.areas));
      }
      pen.fillStyle = color.hole;
      pen.fill(path(plan.holes));
      plan.parts.forEach((part, p) => {
        if (part.side !== this.side || !role[p]) return;
        const [l, t, r, b] = part.bounds;
        const s = state(p);
        const [a, c] = [this.toScreen([l, t]), this.toScreen([r, b])];
        if (Math.max(a[0], c[0]) < 0 || Math.max(a[1], c[1]) < 0 || Math.min(a[0], c[0]) > this.back.width || Math.min(a[1], c[1]) > this.back.height) return;
        if (s) {
          pen.globalAlpha = 0.45;
          pen.fillStyle = s & SOLDERED ? color.soldered : color.placed;
          pen.fill(path(part.box));
          pen.globalAlpha = 1;
        }
        pen.lineWidth = devicePixelRatio * px;
        pen.strokeStyle = s ? (s & SOLDERED ? color.soldered : color.placed) : color.body;
        pen.stroke(path(part.body));
        if (isOut(role[p])) {
          pen.beginPath();
          for (const i of [0, 1]) {
            pen.moveTo(...part.corners[i]);
            pen.lineTo(...part.corners[i + 2]);
          }
          pen.stroke();
        }
        const first = part.pads[part.first[0]];
        if (first && on(first, this.side)) this.dot(pen, part, first);
      });
      pen.setTransform(1, 0, 0, 1, 0, 0);
      plan.parts.forEach((part, p) => {
        if (part.side !== this.side || !role[p]) return;
        const s = state(p);
        const isNamed = look.names && !(part.printed && look.print);
        if (s) this.write(pen, part, isNamed ? (s & SOLDERED ? '✓ ' : '· ') + part.name : s & SOLDERED ? '✓' : '·', color.name);
        else if (isNamed) this.write(pen, part, part.name, color.name);
      });
    }
    // Just inside of the body, beside the pad that comes first.
    dot(pen, part, pad) {
      const [l, t, r, b] = part.bounds;
      const size = Math.min(Math.max(Math.min(r - l, b - t) * 0.06, 60), 500);
      const between = (v, a, z) => Math.min(Math.max(v, a + 2 * size), Math.max(z - 2 * size, a + 2 * size));
      pen.beginPath();
      pen.arc(between(pad.at[0], l, r), between(pad.at[1], t, b), size, 0, 7);
      pen.fillStyle = color.first;
      pen.fill();
    }
    // As large as it fits into the body, and not at all if nobody could read it.
    write(pen, part, text, ink) {
      const [l, t, r, b] = part.bounds;
      let [w, h] = [(r - l) * this.scale, (b - t) * this.scale];
      if (look.turn % 2) [w, h] = [h, w];
      const isUpright = h > w * 1.3;
      if (isUpright) [w, h] = [h, w];
      const size = Math.min(h * 0.75, (w * 0.95) / (0.6 * text.length), 22 * devicePixelRatio);
      if (size < 7 * devicePixelRatio) return;
      const [x, y] = this.toScreen(middle(part));
      if (x < 0 || y < 0 || x > this.back.width || y > this.back.height) return;
      pen.save();
      pen.translate(x, y);
      if (isUpright) pen.rotate(-Math.PI / 2);
      pen.font = `600 ${size}px system-ui, sans-serif`;
      pen.textAlign = 'center';
      pen.textBaseline = 'middle';
      pen.lineWidth = size * 0.22;
      pen.lineJoin = 'round';
      pen.strokeStyle = color.board;
      pen.strokeText(text, 0, 0);
      pen.fillStyle = ink;
      pen.fillText(text, 0, 0);
      pen.restore();
    }
    marks(pen, is) {
      const px = 1 / this.scale;
      const parts = chosen();
      pen.setTransform(...is);
      pen.lineCap = pen.lineJoin = 'round';
      if (now.net) {
        pen.strokeStyle = pen.fillStyle = color.net;
        for (const [net, width, way] of plan.sides[this.side].tracks) {
          if (net !== now.net) continue;
          pen.lineWidth = Math.max(width, 1.5 * devicePixelRatio * px);
          pen.stroke(path(way));
        }
        for (const [, pad] of ofNet.get(now.net) || []) if (on(pad, this.side)) pen.fill(path(pad.shape));
      }
      const signs = [];
      for (const p of parts) {
        const part = plan.parts[p];
        pen.fillStyle = color.pick;
        part.pads.forEach((pad, i) => {
          if (!on(pad, this.side)) return;
          const isFirst = part.first.includes(i);
          if (now.net && pad.net === now.net && !isFirst) return;
          pen.fillStyle = isFirst ? color.first : color.pick;
          pen.fill(path(pad.shape));
          if (isFirst && signs.length < 400) signs.push([part, pad]);
        });
        if (part.side === this.side) {
          pen.strokeStyle = color.pick;
          pen.lineWidth = 2.5 * devicePixelRatio * px;
          pen.stroke(path(part.body));
        }
      }
      if (now.pad && on(now.pad, this.side)) {
        pen.strokeStyle = color.text;
        pen.lineWidth = 2 * devicePixelRatio * px;
        pen.stroke(path(now.pad.shape));
      }
      pen.setTransform(1, 0, 0, 1, 0, 0);
      for (const p of parts) {
        const part = plan.parts[p];
        if (part.side !== this.side) continue;
        const [l, t, r, b] = part.bounds;
        // Small ones get a ring, or nobody would find them.
        const size = Math.max(r - l, b - t) * this.scale;
        const [x, y] = this.toScreen(middle(part));
        if (size < 14 * devicePixelRatio) {
          pen.beginPath();
          pen.arc(x, y, (parts.length > 1 ? 9 : 16) * devicePixelRatio, 0, 7);
          pen.strokeStyle = color.pick;
          pen.lineWidth = 2.5 * devicePixelRatio;
          pen.stroke();
        } else if (parts.length < 200 && !(part.printed && look.print)) this.write(pen, part, part.name, color.name);
      }
      const smallest = 11 * devicePixelRatio;
      for (const [part, pad] of signs) {
        const [x, y] = this.toScreen(pad.at);
        const size = Math.max(smallest, Math.min(20 * devicePixelRatio, 0.35 * Math.min(part.bounds[2] - part.bounds[0], part.bounds[3] - part.bounds[1]) * this.scale));
        if (parts.length > 1 && Math.max(part.bounds[2] - part.bounds[0], part.bounds[3] - part.bounds[1]) * this.scale < 30 * devicePixelRatio) continue;
        pen.beginPath();
        pen.arc(x, y, size * 0.72, 0, 7);
        pen.fillStyle = color.first;
        pen.fill();
        pen.font = `700 ${size}px system-ui, sans-serif`;
        pen.textAlign = 'center';
        pen.textBaseline = 'middle';
        pen.fillStyle = color.first_ink;
        pen.fillText(part.sign, x, y);
      }
    }
  }
  const middle = (part) => [(part.bounds[0] + part.bounds[2]) / 2, (part.bounds[1] + part.bounds[3]) / 2];
  const views = [...document.querySelectorAll('canvas')].map((c) => new View(c));
  let asked = 0;
  const draw = () => {
    asked ||= requestAnimationFrame(() => {
      asked = 0;
      for (const v of views) v.draw();
    });
  };
  const stale = () => {
    for (const v of views) v.isStale = true;
    draw();
  };
  const show = (view) => {
    look.view = view;
    for (const v of views) v.canvas.hidden = !v.isShown;
    for (const b of document.querySelectorAll('[data-view]')) press(b, Number(b.dataset.view) === view);
    stale();
  };

  // ---- The list.

  const padsOf = (net) => {
    const n = ofNet.get(net)?.length || 0;
    return n === 1 ? '1 pad' : `${n} pads`;
  };
  const words = () => look.find.toLowerCase().split(/\s+/).filter(Boolean);
  const texts = new Map();
  const textOf = (line) => {
    if (!texts.has(line)) {
      const more = line.more.map(([, v]) => v);
      texts.set(line, [line.value, line.package, ...more, ...line.parts.map((p) => plan.parts[p].name)].join('\n').toLowerCase());
    }
    return texts.get(line);
  };
  // 100nF is also found where the design says “100 nF” or “0.1uF” is left as it is.
  const fits = (line, all) => {
    const text = textOf(line);
    return all.every((w) => text.includes(w)) || (all.length > 0 && text.replace(/ /g, '').includes(all.join('')));
  };
  const lines = () => {
    const all = words();
    const open = (l) => shownParts(l).filter((p) => !has(p, SOLDERED)).length;
    let found = variant.lines.filter((l) => shownParts(l).length && fits(l, all));
    if (look.order === 'open') found = found.filter((l) => !isOut(l) && l.step !== 'loose' && open(l));
    // The list comes in the order of the steps. The others keep what isn’t fitted at the end.
    const last = (l) => (isOut(l) ? 1 : 0);
    const name = (l) => plan.parts[shownParts(l)[0]].name;
    if (look.order === 'name') found.sort((a, b) => last(a) - last(b) || name(a).localeCompare(name(b), 'en', { numeric: true }));
    if (look.order === 'count') found.sort((a, b) => last(a) - last(b) || shownParts(b).length - shownParts(a).length);
    return found;
  };
  const box = (parts, bit) => {
    const done = parts.filter((p) => has(p, bit)).length;
    const b = make('button', 'tick ' + (bit === PLACED ? 'p' : 's'), null, make('i', '', done === parts.length ? '✓' : done ? '–' : ''));
    b.type = 'button';
    b.setAttribute('role', 'checkbox');
    b.setAttribute('aria-checked', done === parts.length ? 'true' : done ? 'mixed' : 'false');
    b.setAttribute('aria-label', bit === PLACED ? 'Placed' : 'Soldered');
    b.title = `${bit === PLACED ? 'Placed' : 'Soldered'}: ${done} of ${parts.length}`;
    b.onclick = () => tick(parts, bit);
    return b;
  };
  const namesOf = (parts) => {
    const all = parts.slice(0, 40).map((p) => plan.parts[p].name).join(', ');
    return parts.length > 40 ? all + ' …' : all;
  };
  const row = (line) => {
    const parts = shownParts(line);
    const text = make('button', 'what', null, make('b', '', `${parts.length} × ${line.value || 'without a value'}`), make('span', '', namesOf(parts)), make('span', '', line.package));
    text.type = 'button';
    text.onclick = () => pick(line === now.line && now.part === null ? null : line);
    const r = make('div', 'row', null, text);
    if (!isOut(line)) {
      r.append(box(parts, PLACED), line.step === 'loose' ? make('span', 'tick') : box(parts, SOLDERED));
      if (parts.every((p) => has(p, line.step === 'loose' ? PLACED : SOLDERED))) r.classList.add('all');
    }
    if (line === now.line) r.classList.add('now');
    return r;
  };
  let shown = [];
  const list = () => {
    const into = $('#list');
    const [top, rows] = [into.scrollTop, []];
    const all = words();
    if (all.length) {
      const nets = plan.nets.map((n, i) => [n, i]).filter(([n, i]) => i && ofNet.has(i) && !n.startsWith('unconnected-') && all.every((w) => n.toLowerCase().includes(w)));
      nets.sort((a, b) => a[0].length - b[0].length);
      if (nets.length) rows.push(make('h3', '', 'Nets'));
      for (const [name, net] of nets.slice(0, 6)) {
        const text = make('button', 'what', null, make('b', 'net', name), make('span', '', padsOf(net)));
        text.type = 'button';
        text.onclick = () => pickNet(net);
        rows.push(make('div', net === now.net && !now.line ? 'row now' : 'row', null, text));
      }
    }
    shown = lines();
    if (shown.some((l) => !isOut(l))) rows.push(make('div', 'heads', null, make('span', '', 'Placed'), make('span', '', 'Soldered')));
    let step = null;
    for (const line of shown) {
      if ((look.order === 'step' || isOut(line)) && line.step !== step) {
        step = line.step;
        const head = make('h3', '', STEPS[step][0]);
        head.title = STEPS[step][1];
        rows.push(head);
      }
      rows.push(row(line));
    }
    if (!rows.length) rows.push(make('h3', '', look.order === 'open' && !all.length ? 'Everything is soldered' : 'Nothing found'));
    into.replaceChildren(...rows);
    into.scrollTop = top;
  };

  // ---- What is chosen, in words.

  const next = () => {
    const isOpen = (l) => !isOut(l) && shownParts(l).some((p) => !has(p, l.step === 'loose' ? PLACED : SOLDERED));
    const from = shown.indexOf(now.line);
    const line = [...shown.slice(from + 1), ...shown.slice(0, from + 1)].find(isOpen);
    pick(line || null);
    const r = $('.row.now');
    if (r) r.scrollIntoView({ block: 'nearest' });
  };
  // One part of the line after the other, then the next line.
  const nextPart = () => {
    const all = now.line ? shownParts(now.line) : [];
    const from = all.indexOf(now.part);
    const p = [...all.slice(from + 1), ...all.slice(0, from + 1)].find((p) => !has(p, now.line.step === 'loose' ? PLACED : SOLDERED));
    if (now.part !== null && p !== undefined) pick(now.line, p);
    else next();
  };
  const finish = () => {
    const bit = now.line.step === 'loose' ? PLACED : SOLDERED;
    const open = chosen().filter((p) => !has(p, bit));
    if (open.length) tick(open, bit);
    nextPart();
  };
  const card = () => {
    const into = $('#card');
    const { line, part, net, pad } = now;
    const out = [];
    const netWords = () => make('p', '', null, make('span', 'net', plan.nets[net] || ''), ` joins ${padsOf(net)}: ${[...new Set((ofNet.get(net) || []).map(([p, d]) => plan.parts[p].name + '.' + d.number))].slice(0, 30).join(', ')}`);
    if (!line) {
      if (net) out.push(make('h2', 'net', plan.nets[net]), netWords());
      else {
        const some = variant.lines.some((l) => !isOut(l));
        out.push(make('h2', '', some ? 'Click a line or a part' : 'There are no parts to put on'));
        out.push(make('p', 'quiet', 'A line lights up all of its places on the board. A click on a pad shows what it is joined to.'));
        if (some) out.push(make('div', 'act', null, button('Begin with the first', next)));
      }
      return into.replaceChildren(make('div', '', null, ...out));
    }
    const parts = chosen();
    const all = shownParts(line);
    const one = parts.length === 1 ? plan.parts[parts[0]] : null;
    out.push(make('h2', '', `${one ? one.name : parts.length + ' ×'} ${line.value}`));
    const sides = new Set(parts.map((p) => plan.parts[p].side));
    out.push(make('p', 'quiet', `${line.package}, ${sides.size > 1 ? 'on both sides' : sides.has(BACK) ? 'on the back' : 'on the front'}`));
    if (isOut(line)) out.push(make('p', 'warn', 'Do not fit: this place stays empty'));
    else {
      if (line.step === 'hot') out.push(make('p', 'warn', STEPS.hot[1] + '. It needs hot air or a hot plate'));
      if (line.step === 'through') out.push(make('p', '', `Goes in from the ${sides.size > 1 ? 'side where its outline is' : sides.has(BACK) ? 'back' : 'front'}, and is soldered on the other side`));
      if (line.step !== 'loose') for (const says of [...new Set(parts.map((p) => plan.parts[p].says))].slice(0, 2)) out.push(make('p', '', says));
      const others = parts.filter(isOther);
      if (others.length) out.push(make('p', 'warn', `Look again: ${others.map((p) => `${plan.parts[p].name} was ${entry(p)[1]} when you ticked it`).join(', ')}`));
      const act = make('div', 'act');
      const is = (bit) => parts.every((p) => has(p, bit));
      const placed = button('Placed', () => tick(chosen(), PLACED));
      press(placed, is(PLACED));
      act.append(placed);
      if (line.step !== 'loose') {
        const soldered = button('Soldered', () => tick(chosen(), SOLDERED));
        press(soldered, is(SOLDERED));
        act.append(soldered);
      }
      act.append(button('Done, next', finish));
      if (one) act.append(button('Closer', () => views.forEach((v) => v.isShown && v.closer(parts[0]))));
      out.push(act);
    }
    if (all.length > 1) {
      const chips = make('div', 'chips');
      const every = button(`All ${all.length}`, () => pick(line));
      press(every, part === null);
      chips.append(every);
      for (const p of all) {
        const b = button((has(p, SOLDERED) ? '✓ ' : has(p, PLACED) ? '· ' : '') + plan.parts[p].name, () => pick(line, p));
        press(b, p === part);
        chips.append(b);
      }
      out.push(chips);
    }
    const more = [];
    if (pad) more.push(net ? make('p', '', `Pad ${pad.number}`) : make('p', 'quiet', `Pad ${pad.number || 'without a number'} is joined to nothing`));
    if (net) more.push(netWords());
    for (const [field, value] of line.more) {
      const p = make('p', 'quiet', plan.fields[field] + ': ');
      if (/^https?:\/\/[^\s]+$/i.test(value)) {
        const a = make('a', '', value);
        a.href = value;
        a.target = '_blank';
        a.rel = 'noopener noreferrer';
        p.append(a);
      } else p.append(value);
      more.push(p);
    }
    const chips = $('.chips');
    const along = chips && [chips.scrollLeft, chips.scrollTop];
    // What there is to do comes first, what is only good to know beside it.
    into.replaceChildren(make('div', '', null, ...out), make('div', '', null, ...more));
    if (along && $('.chips')) [$('.chips').scrollLeft, $('.chips').scrollTop] = along;
  };

  // ---- The rest of the page.

  const progress = () => {
    const all = variant.lines.filter((l) => !isOut(l) && l.step !== 'loose').flatMap((l) => l.parts);
    const [placed, done] = [PLACED, SOLDERED].map((bit) => all.filter((p) => has(p, bit)).length);
    $('#bar i').style.width = `${all.length ? (100 * done) / all.length : 0}%`;
    $('#done span').textContent = all.length && done === all.length ? 'All soldered' : placed > done ? `${done} of ${all.length} soldered, ${placed} placed` : `${done} of ${all.length} soldered`;
    $('#copies span').textContent = kept.copies > 1 ? `Board ${kept.copy} of ${kept.copies}` : 'Board 1';
    $('#copy-less').disabled = kept.copy <= 1;
    $('#copy-more').title = kept.copy < kept.copies ? '' : 'One more of the same board, with ticks of its own';
  };
  const all = () => {
    keep();
    stale();
    list();
    card();
    progress();
  };
  const copy = (by) => {
    kept.copy = Math.max(1, kept.copy + by);
    kept.copies = Math.max(kept.copies, kept.copy);
    all();
  };
  $('#copy-less').onclick = () => copy(-1);
  $('#copy-more').onclick = () => copy(1);
  $('h1').textContent = plan.title;
  $('#about').textContent = [plan.revision && 'Revision ' + plan.revision, 'made ' + plan.date].filter(Boolean).join(', ');
  if (plan.variants.length > 1) {
    const select = $('#variant select');
    $('#variant').hidden = false;
    for (const v of plan.variants) {
      const o = make('option', '', v.name || 'All as drawn');
      o.value = v.name;
      o.title = v.says;
      select.append(o);
    }
    select.value = variant.name;
    select.onchange = () => {
      choose(select.value);
      Object.assign(now, { line: null, part: null, pad: null, net: 0 });
      all();
    };
  } else if (variant.name) $('#about').textContent += ', variant ' + variant.name;
  for (const b of document.querySelectorAll('[data-view]')) b.onclick = () => show(Number(b.dataset.view));
  for (const b of document.querySelectorAll('[data-layer]')) {
    press(b, look[b.dataset.layer]);
    b.onclick = () => {
      look[b.dataset.layer] = !look[b.dataset.layer];
      press(b, look[b.dataset.layer]);
      stale();
    };
  }
  const turn = () => {
    look.turn = (look.turn + 1) % 4;
    for (const v of views) v.canvas.width && v.fit();
  };
  $('#turn').onclick = turn;
  const fit = () => {
    for (const v of views) v.canvas.width && v.fit();
  };
  $('#fit').onclick = fit;
  const field = $('#find input');
  field.oninput = () => {
    look.find = field.value;
    $('#list').scrollTop = 0;
    list();
    // One part by its name is what was meant.
    const p = plan.parts.findIndex((q, i) => role[i] && q.name.toLowerCase() === look.find.trim().toLowerCase());
    if (p >= 0) pick(role[p], p);
  };
  field.onkeydown = (e) => {
    if (e.key === 'Enter' && shown.length && now.part === null) pick(shown[0]);
    if (e.key === 'Enter' || e.key === 'Escape') field.blur();
  };
  $('#only').onchange = (e) => {
    look.only = Number(e.target.value);
    if (look.only !== BOTH) show(look.only);
    Object.assign(now, { line: null, part: null, pad: null, net: 0 });
    list();
    card();
    draw();
  };
  $('#order').onchange = (e) => {
    look.order = e.target.value;
    $('#list').scrollTop = 0;
    list();
  };
  $('#save').onclick = () => {
    const page = clean.cloneNode(true);
    kept.at = Date.now();
    page.querySelector('#ticks').textContent = JSON.stringify(kept).replace(/</g, '\\u003c').replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');
    const file = new Blob(['<!DOCTYPE html>\n' + page.outerHTML], { type: 'text/html' });
    const a = make('a');
    a.href = URL.createObjectURL(file);
    a.download = plan.name + ' soldering, my ticks.html';
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 60000);
  };
  addEventListener('keydown', (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || /^(INPUT|SELECT)$/.test(e.target.tagName)) return;
    const step = (by) => {
      const i = shown.indexOf(now.line) + by;
      if (shown[i]) pick(shown[i]);
      const r = $('.row.now');
      if (r) r.scrollIntoView({ block: 'nearest' });
    };
    const does = {
      ArrowDown: () => step(1), ArrowUp: () => step(-1), p: () => tick(chosen(), PLACED), s: () => tick(chosen(), SOLDERED), n: nextPart,
      f: () => show(look.view === FRONT ? BACK : FRONT), r: turn, 0: fit, '/': () => field.focus(), Escape: () => pick(null),
    }[e.key.length === 1 ? e.key.toLowerCase() : e.key];
    if (!does) return;
    e.preventDefault();
    does();
  });
  // The same page in another tab.
  addEventListener('storage', (e) => {
    const other = e.key === KEY && stored();
    if (!other || other.at <= kept.at) return;
    kept = other;
    choose(kept.variant);
    stale();
    list();
    card();
    progress();
  });
  matchMedia('(prefers-color-scheme: light)').addEventListener('change', () => {
    colors();
    stale();
  });
  new ResizeObserver(draw).observe($('#views'));
  const used = [FRONT, BACK].filter((side) => plan.parts.some((p, i) => p.side === side && role[i]));
  show(used.length === 2 && innerWidth > 1100 ? BOTH : (used[0] ?? FRONT));
  list();
  card();
  progress();
  document.documentElement.dataset.ready = Math.round(performance.now());
})();
