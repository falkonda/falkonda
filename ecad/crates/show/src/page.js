'use strict';
// A design to look at. Whatever comes from it is written with `textContent`, never as HTML.
(() => {
  const $ = (q) => document.querySelector(q);
  const plan = JSON.parse($('#plan').textContent);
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

  // ---- What is where.

  const canvas = $('canvas');
  const pen = canvas.getContext('2d');
  const back = document.createElement('canvas');
  const now = { view: 0, part: null, net: 0, isFlipped: false };
  let theme = matchMedia('(prefers-color-scheme: light)').matches ? 1 : 0;
  const view = () => plan.views[now.view];
  const places = plan.parts.map(() => []);
  plan.views.forEach((v, i) => {
    v.parts.forEach(([p, box]) => places[p].push([i, box]));
    v.at = null;
  });
  const pads = plan.nets.map(() => []);
  plan.parts.forEach((part, p) => part.pins.forEach(([pin, name, net]) => net && pads[net].push([p, pin, name])));
  const paths = new Map();
  const path = (text) => {
    if (!paths.has(text)) paths.set(text, new Path2D(text));
    return paths.get(text);
  };

  // ---- The camera. Each view keeps its own.

  const size = () => [canvas.width, canvas.height];
  const fit = () => {
    const v = view();
    const [w, h] = size();
    const [left, top, right, bottom] = v.in_sight;
    const scale = Math.max(1e-6, 0.9 * Math.min(w / Math.max(right - left, 1), h / Math.max(bottom - top, 1)));
    v.at = { x: (left + right) / 2, y: (top + bottom) / 2, scale };
    sharp();
  };
  // Seen from the back, left and right change places.
  const matrix = () => {
    const { x, y, scale } = view().at;
    const f = view().is_board && now.isFlipped ? -1 : 1;
    const [w, h] = size();
    return [scale * f, 0, 0, scale, w / 2 - scale * f * x, h / 2 - scale * y];
  };
  const toDrawing = ([px, py]) => {
    const [a, , , d, e, f] = matrix();
    return [(px - e) / a, (py - f) / d];
  };
  const zoom = (by, at) => {
    const c = view().at;
    const under = toDrawing(at);
    const least = 0.3 * Math.min(canvas.width / view().size[0], canvas.height / view().size[1]);
    c.scale = Math.min(Math.max(c.scale * by, least), 3);
    const moved = toDrawing(at);
    c.x += under[0] - moved[0];
    c.y += under[1] - moved[1];
    later();
  };
  const pan = (dx, dy) => {
    const [from, to] = [toDrawing([0, 0]), toDrawing([dx, dy])];
    view().at.x -= to[0] - from[0];
    view().at.y -= to[1] - from[1];
    later();
  };
  // Brings a box into the middle if it can't be seen well.
  const reveal = ([l, t, r, b]) => {
    if (!view().at) fit();
    const [w, h] = size();
    const c = view().at;
    const seen = Math.max(r - l, b - t, 400) * c.scale;
    if (seen < 40 * devicePixelRatio) c.scale = Math.min(3, (0.12 * Math.min(w, h)) / Math.max(r - l, b - t, 400));
    const [a, , , d, e, f] = matrix();
    const at = [a * ((l + r) / 2) + e, d * ((t + b) / 2) + f];
    const edge = 60 * devicePixelRatio;
    if (seen < 40 * devicePixelRatio || at[0] < edge || at[1] < edge || at[0] > w - edge || at[1] > h - edge) {
      c.x = (l + r) / 2;
      c.y = (t + b) / 2;
    }
    sharp();
  };

  // ---- Drawing. While it moves, the last picture is moved along. A sharp one follows.

  let isStale = true;
  let drawn = null;
  let wait = 0;
  let asked = 0;
  const later = () => {
    clearTimeout(wait);
    wait = setTimeout(sharp, 90);
    draw();
  };
  const sharp = () => {
    clearTimeout(wait);
    isStale = true;
    draw();
  };
  const draw = () => {
    asked ||= requestAnimationFrame(() => {
      asked = 0;
      paint();
    });
  };
  const paint = () => {
    const box = canvas.getBoundingClientRect();
    const [w, h] = [Math.round(box.width * devicePixelRatio), Math.round(box.height * devicePixelRatio)];
    if (!w || !h) return;
    if (w !== canvas.width || h !== canvas.height) {
      canvas.width = back.width = w;
      canvas.height = back.height = h;
      isStale = true;
    }
    if (!view().at) return fit();
    const is = matrix();
    if (isStale) {
      all(back.getContext('2d'), is);
      drawn = is;
      isStale = false;
    }
    pen.setTransform(1, 0, 0, 1, 0, 0);
    pen.fillStyle = view().ground[theme];
    pen.fillRect(0, 0, w, h);
    pen.setTransform(new DOMMatrix(is).multiply(new DOMMatrix(drawn).inverse()));
    pen.drawImage(back, 0, 0);
    marks(is);
  };
  const shape = (to, s, color, least) => {
    to.strokeStyle = to.fillStyle = color;
    for (const [width, way] of s.lines) {
      to.lineWidth = Math.max(width, least);
      to.stroke(path(way));
    }
    if (s.areas) to.fill(path(s.areas));
  };
  const all = (to, is) => {
    to.setTransform(1, 0, 0, 1, 0, 0);
    to.fillStyle = view().ground[theme];
    to.fillRect(0, 0, back.width, back.height);
    to.setTransform(...is);
    to.lineCap = to.lineJoin = 'round';
    const least = 0.7 / view().at.scale;
    let layers = view().layers;
    // From the back the last copper lies on top.
    if (view().is_board && now.isFlipped) {
      const isHole = (l) => l.name.startsWith('Holes');
      layers = [...layers.filter((l) => !isHole(l)).reverse(), ...layers.filter(isHole)];
    }
    for (const l of layers) if (l.is_shown) for (const s of l.shapes) shape(to, s, l.color[theme], least);
  };
  const marks = (is) => {
    const px = devicePixelRatio / view().at.scale;
    pen.setTransform(...is);
    pen.lineCap = pen.lineJoin = 'round';
    const ink = theme ? '#c23bd6' : '#ffe45c';
    if (now.net) {
      pen.setTransform(1, 0, 0, 1, 0, 0);
      pen.globalAlpha = 0.55;
      pen.fillStyle = view().ground[theme];
      pen.fillRect(0, 0, canvas.width, canvas.height);
      pen.globalAlpha = 1;
      pen.setTransform(...is);
      for (const l of view().layers) {
        if (!l.is_shown) continue;
        for (const s of l.shapes) if (s.net === now.net) shape(pen, s, ink, (view().is_board ? 1.2 : 2.4) * px);
      }
    }
    if (now.part !== null) {
      for (const [v, [l, t, r, b]] of places[now.part]) {
        if (v !== now.view) continue;
        const room = 5 * px;
        pen.strokeStyle = ink;
        pen.lineWidth = 2 * px;
        pen.strokeRect(l - room, t - room, r - l + 2 * room, b - t + 2 * room);
      }
    }
  };

  // ---- Hands.

  const hands = new Map();
  let press = null;
  const at = (e) => {
    const box = canvas.getBoundingClientRect();
    return [(e.clientX - box.left) * devicePixelRatio, (e.clientY - box.top) * devicePixelRatio];
  };
  canvas.addEventListener('pointerdown', (e) => {
    canvas.setPointerCapture(e.pointerId);
    hands.set(e.pointerId, at(e));
    press = hands.size === 1 ? at(e) : null;
  });
  canvas.addEventListener('pointermove', (e) => {
    const was = hands.get(e.pointerId);
    if (!was) return;
    const is = at(e);
    if (press) {
      if (Math.hypot(is[0] - press[0], is[1] - press[1]) < 6 * devicePixelRatio) return;
      press = null;
    }
    hands.set(e.pointerId, is);
    const other = [...hands.entries()].find(([id]) => id !== e.pointerId);
    if (!other) return pan(is[0] - was[0], is[1] - was[1]);
    const o = other[1];
    const far = (p) => Math.max(1, Math.hypot(p[0] - o[0], p[1] - o[1]));
    pan((is[0] - was[0]) / 2, (is[1] - was[1]) / 2);
    zoom(far(is) / far(was), [(is[0] + o[0]) / 2, (is[1] + o[1]) / 2]);
  });
  const up = (e) => {
    hands.delete(e.pointerId);
    if (e.type === 'pointerup' && press) click(toDrawing(press));
    press = null;
  };
  canvas.addEventListener('pointerup', up);
  canvas.addEventListener('pointercancel', up);
  canvas.addEventListener('dblclick', (e) => {
    const [x, y] = toDrawing(at(e));
    const way = view().ways.find(([[l, t, r, b]]) => x > l && x < r && y > t && y < b);
    if (way) show(way[1]);
  });
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    zoom(Math.exp(-e.deltaY * (e.deltaMode ? 30 : 1) * (e.ctrlKey ? 0.01 : 0.0016)), at(e));
  }, { passive: false });

  // The line below the pointer, or else the smallest part around it.
  const click = ([x, y]) => {
    const reach = (5 * devicePixelRatio) / view().at.scale;
    const net = netAt(x, y, reach);
    if (net && net !== now.net) return pick(null, net);
    let best = null;
    for (const [p, [l, t, r, b]] of view().parts) {
      if (x < l - reach || x > r + reach || y < t - reach || y > b + reach) continue;
      const area = (r - l) * (b - t);
      if (!best || area < best[0]) best = [area, p];
    }
    pick(best ? best[1] : null, 0);
  };
  const netAt = (x, y, reach) => {
    pen.setTransform(1, 0, 0, 1, 0, 0);
    let layers = view().layers.filter((l) => l.is_shown);
    if (!(view().is_board && now.isFlipped)) layers = [...layers].reverse();
    let area = 0;
    for (const l of layers) {
      for (const s of l.shapes) {
        if (!s.net) continue;
        for (const [width, way] of s.lines) {
          pen.lineWidth = Math.max(width, reach);
          if (pen.isPointInStroke(path(way), x, y)) return s.net;
        }
        // Copper areas lie below everything, so a track or a part on them comes first.
        if (!area && s.areas && pen.isPointInPath(path(s.areas), x, y)) area = s.net;
      }
    }
    const isOnPart = view().parts.some(([, [l, t, r, b]]) => x > l && x < r && y > t && y < b);
    return isOnPart ? 0 : area;
  };

  // ---- What is chosen.

  const pick = (part, net) => {
    now.part = part;
    now.net = net;
    card();
    list();
    draw();
  };
  const goTo = (part, wanted) => {
    const place = places[part].find(([v]) => v === (wanted ?? now.view)) || places[part][0];
    now.part = part;
    now.net = 0;
    if (place) {
      if (place[0] !== now.view) show(place[0], true);
      paint();
      reveal(place[1]);
    }
    card();
    list();
  };
  const goToNet = (net) => {
    const has = (v) => v.layers.some((l) => l.is_shown && l.shapes.some((s) => s.net === net));
    if (!has(view())) {
      const other = plan.views.findIndex(has);
      if (other >= 0) show(other, true);
    }
    pick(null, net);
  };
  const link = (to) => {
    const a = make('a', '', to);
    a.href = to;
    a.target = '_blank';
    a.rel = 'noopener noreferrer';
    return a;
  };
  const word = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const card = () => {
    const out = [];
    if (now.part !== null) {
      const part = plan.parts[now.part];
      out.push(make('h2', '', `${part.name}  ${part.value}`));
      if (part.package) out.push(make('p', 'quiet', part.package));
      if (part.is_out) out.push(make('p', 'warn', 'Not fitted: its place stays empty'));
      const others = new Set(places[now.part].map(([v]) => v).filter((v) => v !== now.view));
      if (others.size) out.push(make('div', 'act', null, ...[...others].map((v) => button(`Show it on ${plan.views[v].is_board ? 'the board' : plan.views[v].name}`, () => goTo(now.part, v)))));
      const rows = part.fields.map(([n, v]) => make('tr', '', null, make('td', 'quiet', n), /^https?:\/\/\S+$/.test(v) ? make('td', '', null, link(v)) : make('td', '', v)));
      if (rows.length) out.push(make('table', '', null, ...rows));
      const pins = part.pins.slice(0, 400).map(([pin, name, net]) => {
        const to = net ? button(plan.nets[net], () => goToNet(net)) : make('span', 'quiet', 'open');
        return make('tr', '', null, make('td', '', pin), make('td', '', name), make('td', '', null, to));
      });
      if (pins.length) out.push(make('p', 'quiet', word(part.pins.length, 'pin', 'pins')), make('table', '', null, ...pins));
    } else if (now.net) {
      const on = pads[now.net];
      out.push(make('h2', 'net', plan.nets[now.net]), make('p', 'quiet', `Joins ${word(on.length, 'pin', 'pins')}`));
      const rows = on.slice(0, 400).map(([p, pin, name]) => make('tr', '', null, make('td', '', null, button(plan.parts[p].name, () => goTo(p))), make('td', '', pin), make('td', 'quiet', name)));
      out.push(make('table', '', null, ...rows));
    } else {
      out.push(make('p', 'quiet', 'Click a part or a line to see what it is and what it is joined to.'));
      if (view().ways.length) out.push(make('p', 'quiet', 'A double click on a box opens its sheet.'));
    }
    $('#card').replaceChildren(...out);
  };
  const find = $('#side input');
  const list = () => {
    const words = find.value.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = (text) => words.every((w) => text.toLowerCase().includes(w));
    const order = (a, b) => a[0].localeCompare(b[0], 'en', { numeric: true });
    const parts = plan.parts.map((p, i) => [p.name, i, p]).filter(([, i, p]) => places[i].length && fits([p.name, p.value, p.package, ...p.fields.map((f) => f[1])].join('\n')));
    const nets = plan.nets.map((n, i) => [n, i]).filter(([n, i]) => i && pads[i].length > 1 && fits(n));
    const out = [];
    const into = $('#list');
    const top = into.scrollTop;
    const row = (look, name, more, isNow, does) => {
      const b = button(null, does, look);
      b.append(make('b', '', name), make('span', '', more));
      b.setAttribute('aria-current', isNow);
      return b;
    };
    if (parts.length) out.push(make('h3', '', word(parts.length, 'part', 'parts')));
    for (const [name, i, p] of parts.sort(order).slice(0, 600)) out.push(row('', name, p.value, i === now.part, () => goTo(i)));
    if (nets.length) out.push(make('h3', '', word(nets.length, 'net', 'nets')));
    for (const [name, i] of nets.sort(order).slice(0, 600)) out.push(row('net', name, word(pads[i].length, 'pin', 'pins'), i === now.net, () => goToNet(i)));
    if (!out.length) out.push(make('h3', '', 'Nothing found'));
    into.replaceChildren(...out);
    into.scrollTop = top;
  };
  find.oninput = list;

  // ---- Which view, which layers.

  const FEW = 7;
  const show = (i, keep = false) => {
    now.view = i;
    if (!keep) Object.assign(now, { part: null, net: 0 });
    document.querySelectorAll('#tabs button').forEach((b, n) => b.setAttribute('aria-current', n === i));
    $('#more select').value = String(i);
    $('#flip').hidden = $('#layers').hidden = !view().is_board;
    layers();
    card();
    list();
    sharp();
  };
  const layers = () => {
    const rows = view().layers.map((l) => {
      const box = make('input');
      box.type = 'checkbox';
      box.checked = l.is_shown;
      box.onchange = () => {
        l.is_shown = box.checked;
        sharp();
      };
      const color = make('i');
      color.style.background = l.color[theme];
      return make('label', '', null, box, color, l.name);
    });
    $('#layers div').replaceChildren(...rows.reverse());
  };
  const flip = () => {
    now.isFlipped = !now.isFlipped;
    $('#flip').setAttribute('aria-pressed', now.isFlipped);
    sharp();
  };
  const paintIn = (t) => {
    theme = t;
    document.documentElement.classList.toggle('light', !!t);
    $('#colors').textContent = t ? 'Dark' : 'Light';
    layers();
    sharp();
  };
  $('#fit').onclick = fit;
  $('#flip').onclick = flip;
  $('#colors').onclick = () => paintIn(1 - theme);
  addEventListener('resize', draw);
  addEventListener('keydown', (e) => {
    if (e.target === find && e.key === 'Enter') $('#list button')?.click();
    if (e.target === find && e.key !== 'Escape') return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'Escape') {
      find.value = '';
      pick(null, 0);
    } else if (e.key === '0') fit();
    else if (e.key === '+') zoom(1.4, [canvas.width / 2, canvas.height / 2]);
    else if (e.key === '-') zoom(1 / 1.4, [canvas.width / 2, canvas.height / 2]);
    else if (e.key.toLowerCase() === 'f' && view().is_board) flip();
    else if (e.key === '/') {
      e.preventDefault();
      find.focus();
    }
  });

  $('h1').textContent = plan.title || plan.name;
  $('#about').textContent = [plan.title && plan.title !== plan.name ? plan.name : '', plan.revision && `Revision ${plan.revision}`, plan.date].filter(Boolean).join(' · ');
  const isMany = plan.views.length > FEW;
  $('#more').hidden = !isMany;
  if (isMany) {
    const pickOne = $('#more select');
    plan.views.forEach((v, i) => {
      const o = make('option', '', '\u2003'.repeat(v.depth) + v.name);
      o.value = i;
      pickOne.append(o);
    });
    pickOne.onchange = () => show(Number(pickOne.value));
  } else if (plan.views.length > 1) {
    $('#tabs').append(...plan.views.map((v, i) => button(v.name, () => show(i))));
  }
  paintIn(theme);
  show(0);
})();
