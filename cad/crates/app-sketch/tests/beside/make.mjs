// Lets the first version of the solver (concept/js/sketch.js) work on random sketches and writes down what it says.
// node make.mjs <folder of the concept> <file to write> <seed> <how many sketches>
//
// The file is read by tests/beside.rs. `sketch …` to `end` is the form of Sketch::to_text, `? …` asks something of that
// sketch, and the lines after it that begin with `>` are the answer.
import { readFileSync, writeFileSync } from 'node:fs';
import { runInThisContext } from 'node:vm';

// Mistakes of the first version that are set right before it is asked. So everything around them can still be compared.
const RIGHT = {
  'geom2.js': [
    // The centre of a circle does not lie on it. Two lines from there cut out a slice, and a trim does not begin there.
    ['return [g.c[0] + (x[0] - g.c[0]) / l * g.r,', 'if (x[0] === g.c[0] && x[1] === g.c[1]) return [g.c[0] + g.r, g.c[1]]; return [g.c[0] + (x[0] - g.c[0]) / l * g.r,'],
  ],
  'sketch.js': [
    // A drag ended while a width that hardly costs anything was still on its way, so the shape trembled under the hand and could jump.
    ['if (rho < 1e-4 || gain < 1e-2 * strain) break;', 'if (rho < 1e-4 || gain < 1e-9 * strain) break;'],
    ['if (t * step < 1e-7 * size || gain < 1e-2 * strain || (miss < 1e-5 * size && ++there > 1)) break;', 'if (t * step < 1e-7 * size || gain < 1e-9 * strain) break;'],
    // A circle must not shrink to nothing, just like a line. And what is on its way there is as good as gone.
    ['const shrunk = (S, x0) => { const { x, size } = S;', 'const shrunk = (S, x0) => { const { x, size, R0 } = S, none = max(1e-6 * size, sqrt(8 * size * leftover(S))); for (let i = 0; i < S.nE; i++) if ((S.ET[i] === 1 || S.ET[i] === 2) && x[R0 + i] < none && x0[R0 + i] > none) return true;'],
    ['if (l(x) < 1e-6 * size && l(x0) > 1e-6 * size) return true;', 'if (l(x) < none && l(x0) > none) return true;'],
    // If the shortest way shrinks something to nothing, others can give way: the younger things, or else the older ones. And both ends of
    // a level line can be made upright: the line turns, they do not have to meet in the middle.
    ['function sparse(sk, only, x0, size) {', 'function sparse(sk, only, x0, size, young) {'],
    ['put(i, base(i) * (1 + 3 * (1 - (i < np ? age.get(i) ?? 1 : (i - np) / max(1, n - np - 1))) ** 2));', 'put(i, base(i) * (1 + 3 * (+!young - (young ? -1 : 1) * (i < np ? age.get(i) ?? 1 : (i - np) / max(1, n - np - 1))) ** 2));'],
    ['const S = x === true ? sparse(sk, only, x0, S0.size) : ready(sk, only, x);', "const S = x === true || x === 'young' ? sparse(sk, only, x0, S0.size, x === 'young') : ready(sk, only, x);"],
    ['function starts(sk, S, c) {', 'function starts(sk, S, c, last) {'],
    ["case 'level': case 'upright': if (e >= 0) turn(e, half((c.k === 'level' ? 0 : PI / 2) - dir(e))); break;", "case 'level': case 'upright': for (let l = 0; l < nE; l++) if (last ? ET[l] === 0 && (EA[l] === c.p && EB[l] === c.q || EA[l] === c.q && EB[l] === c.p) : l === e) turn(l, half((c.k === 'level' ? 0 : PI / 2) - dir(l))); break;"],
    ['for (const x of [null, ...(few ? [few] : []), ...starts(sk, S0, sk.cons[i])]) {', "const tries = function* () { yield* [null, ...(few ? [few] : []), ...starts(sk, S0, sk.cons[i])]; if (win || !flat) return; if (k === 'len' || k === 'dist' || k === 'gap') { if (ask) yield true; if (!win) yield 'young'; } if (k === 'level' || k === 'upright') yield* starts(sk, S0, sk.cons[i], true); }; for (const x of tries()) {"],
    // The point in the middle of an arc lies on the arc, also when its ends meet. It could end up on the far side of the circle, where no
    // arc is, and was held by nothing once the ends lay on each other, so the solver liked to pull them together.
    ['ANG = 5, EQL = 6;', 'ANG = 5, EQL = 6, MID = 7;'],
    ["      case EQL: {\n        let ax", `      case MID: { // seen from P, B lies halfway from Q to A
        const at = o => [x[V[v + o]] - x[V[v]], x[V[v + o + 1]] - x[V[v + 1]]], q = [at(2), at(4), at(6)], l = q.map(u => u[0] * u[0] + u[1] * u[1]), L = K[k + 1], turn = (u, w) => atan2(u[0] * w[1] - u[1] * w[0], u[0] * w[0] + u[1] * w[1]), w = turn(q[0], q[1]);
        if (min(...l) < 1e-24) { c[i] = 0; for (let j = 0; j < 8; j++) g[v + j] = 0; break; }
        c[i] = L * wrap(turn(q[0], q[2]) - (w <= 1e-9 ? w + TAU : w) / 2);
        if (slopes) { const s = q.map((u, j) => { const f = (j < 2 ? -0.5 : 1) * L / l[j]; return [-u[1] * f, u[0] * f]; }); for (let o = 0; o < 2; o++) { g[v + o] = -s[0][o] - s[1][o] - s[2][o]; for (let j = 0; j < 3; j++) g[v + 2 + 2 * j + o] = s[j][o]; } }
        break;
      }
      case EQL: {\n        let ax`],
    ['row(DOT, i, EC[e], p, EA[e], EB[e], 0, 0, 0); }', 'row(MID, i, EC[e], EA[e], EB[e], p, 0, reach(EC[e], EA[e], EC[e], p), 0); }'],
    ["case 'together': copy(y => shift(y, [c.q],", "case 'middle': if (ET[e] === 2) { const m = G.at(curve(sk, ent(sk, c.e)), 0.5).p, o = EC[e]; if ((X(c.p) - X(o)) * (m[0] - X(o)) + (Y(c.p) - Y(o)) * (m[1] - Y(o)) < 0) copy(y => shift(y, [c.p], m[0] - X(c.p), m[1] - Y(c.p))); } break;\n    case 'together': copy(y => shift(y, [c.q],"],
    // What is less than a millionth of a mm or a degree is no size.
    ["return v > 0 || (c.k === 'gap' && v !== 0) ||", "return v >= 1e-6 || (c.k === 'gap' && abs(v) >= 1e-6) ||"],
    // An axis is as long as it is to the solver when the corner of an angle is looked for. Else the two may mean different ones.
    ['function cornerOf(sk, c) { const q = [...ends(sk, ent(sk, c.a)), ...ends(sk, ent(sk, c.b))];', 'function cornerOf(sk, c) { const long = e => e.axis != null ? [[0, 0], e.axis ? [0, 1000] : [1000, 0]] : ends(sk, e), q = [...long(ent(sk, c.a)), ...long(ent(sk, c.b))];'],
    // The corner of an angle is the one that was clicked, not the one that is at this place once the lines were turned to try something.
    ['size = SIZES[c.k], asked = c.v != null;', 'size = SIZES[c.k], asked = c.v != null; if (c.at) { c.side = c.side || cornerOf(sk, c); delete c.at; }'],
    // A point that is held stays where it is in the sketch, wherever the solver begins.
    ["case 'fix': lin(i, 2 * p, 1, 0, 0, px(p)); lin(i, 2 * p + 1, 1, 0, 0, py(p)); break;", "case 'fix': lin(i, 2 * p, 1, 0, 0, sk.pts[p][0]); lin(i, 2 * p + 1, 1, 0, 0, sk.pts[p][1]); break;"],
    ['u = x[2 * i] = now ? now[2 * i] : p[0], w = x[2 * i + 1] = now ? now[2 * i + 1] : p[1];', 'free = now && !sk.fixed.includes(i), u = x[2 * i] = free ? now[2 * i] : p[0], w = x[2 * i + 1] = free ? now[2 * i + 1] : p[1];'],
    ['fixed = p => p >= np || sk.fixed.includes(p);', "fixed = p => p >= np || sk.fixed.includes(p) || sk.cons.some(c => c.k === 'fix' && c.p === p);"],
    // An arc or a circle that is broken only stops the part of the sketch it belongs to.
    ['(!guard || (sweepsFit(S) && sizesFit(S)))', '(!guard || (sweepsFit(S, p) && sizesFit(S, p)))'],
    ['function sweepsFit(S) { for (let k = 0; k < S.arcs.length; k++) { const i = S.arcs[k],', 'const partHas = (S, p, i) => [2 * S.EA[i], 2 * S.EA[i] + 1, 2 * S.EB[i], 2 * S.EB[i] + 1, 2 * S.EC[i], 2 * S.EC[i] + 1].some(v => S.col[v] >= p.ca && S.col[v] < p.cb);\nfunction sweepsFit(S, p) { for (let k = 0; k < S.arcs.length; k++) { const i = S.arcs[k]; if (p && !partHas(S, p, i)) continue; const'],
    ['function sizesFit(S) { for (let i = 0; i < S.nE; i++) if (', 'function sizesFit(S, p) { for (let i = 0; i < S.nE; i++) if ((!p || (S.col[S.R0 + i] >= p.ca && S.col[S.R0 + i] < p.cb)) && '],
    ['if (!fit || !sweepsFit(S)) {', 'if (!fit || !act.every(p => sweepsFit(S, p))) {'],
    ['return sweepsFit(S) && limitsFit(S) ? cost()', 'return act.every(p => sweepsFit(S, p)) && limitsFit(S) ? cost()'],
    // Nor is there anything to watch about an arc whose ends lie on each other, and about a line or a radius that is gone already.
    ['if (S.EA[i] !== S.EB[i] && (w + d <= 0 || w + d >= TAU)) return false;', 'if (w > 1e-9 && w < TAU - 1e-9 && (w + d <= 0 || w + d >= TAU)) return false;'],
    ['add = (t, i, d) => { const w = { t, i, lim: d, on: false }, old', "add = (t, i, d) => { if ((t === 'line' || t === 'round') && !(value(S, { t, i }) > 1e-9 * size)) return; const w = { t, i, lim: d, on: false }, old"],
    ['if (S.ET[i] === 2 && S.EA[i] !== S.EB[i]) {', 'if (S.ET[i] === 2 && sweepOf(S, i) > 1e-9 && sweepOf(S, i) < TAU - 1e-9) {'],
    // An end can also stop short of a circle that nothing cuts.
    ['if (!to) for (const e of edges) {', 'if (!to) for (const e of [...edges, ...W.rings]) {'],
    // Equally sure guesses come in the order they were found in, and of two things that are equally big the first one gives the name. Not rounding.
    ['ideas.sort((a, b) => a.q - b.q)', 'ideas.sort((a, b) => Math.round(a.q * 1e9) - Math.round(b.q * 1e9))'],
    ['if (d <= 1 && d + rank < low) {', 'if (d <= 1 && d + rank < low - 1e-9) {'],
    ['if (d < best && within(g, q, 0)) {', 'if (d < best - (to ? 1e-9 : 0) && within(g, q, 0)) {'],
    ['list.sort((a, b) => b.size - a.size)', 'list.sort((a, b) => Math.round(1e9 * b.size / size) - Math.round(1e9 * a.size / size))'],
    // One step that finds no way is no answer: it said a size was changed, and nothing had moved.
    ['if (top < 1e-9 * size) return S;', 'if (top < 1e-9 * size) return k ? null : S;'],
    // If the new constraint breaks an older one, the older one is named, not the new one itself. What was broken before is said as it is.
    ['if (d) return { by: smallest(sk, d.by, d.what), what: d.what };', 'if (d) { const by = smallest(sk, d.by, d.what), k = tried < 0 ? -1 : by.indexOf(tried); if (k < 0) return { by, what: d.what }; by[k] = d.what; return { by: by.sort((a, b) => a - b), what: tried }; }'],
    ['const q = attempt(T, i); if (q) return { ok: false, why: cannot(T, q, true), clash: ids(q.by) };', 'const q = attempt(T, i); if (q) return { ok: false, why: cannot(T, q, q.what === i), clash: ids(q.what === i ? q.by : [...q.by, q.what].filter(k => k >= 0)) };'],
    ['if (q) return { ok: false, why: cannot(T, q, true), clash: q.by.map(k => T.cons[k].id) }; copyIn(sk, T);', 'if (q) return { ok: false, why: cannot(T, q, q.what === i), clash: (q.what === i ? q.by : [...q.by, q.what].filter(k => k >= 0)).map(k => T.cons[k].id) }; copyIn(sk, T);'],
    // Whether an arc slides along a line it touches is measured from its centre, not from the middle between its ends.
    ['abs(abs(aside(main.at, [P(e.a), P(e.b)]))', 'abs(abs(aside(P(main.e.c), [P(e.a), P(e.b)]))'],
  ],
};
const [, , concept, file, first, count] = process.argv;
for (const [name, list] of Object.entries(RIGHT)) {
  let text = readFileSync(concept + '/js/' + name, 'utf8');
  for (const [was, now] of list) { if (text.split(was).length !== 2) throw new Error(`${name} has changed, this is not there any more: ${was}`); text = text.replace(was, () => now); }
  runInThisContext(text, { filename: name });
}
const K = globalThis.F.sk, G = globalThis.F.g2, out = [];

let seed = +first;
const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647, between = (a, b) => a + (b - a) * rnd(), below = n => Math.floor(rnd() * n), pick = l => l[below(l.length)], chance = p => rnd() < p;
const place = r => [between(-r, r), between(-r, r)], far = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const REFS = ['e', 'e2', 'a', 'b'], SIZE = new Set(['len', 'dist', 'gap', 'dia', 'rad', 'angle']), isLine = e => e.t === 'line', isRound = e => e.t === 'circle' || e.t === 'arc';

// ---- the text form ----
const E = id => (id === 'X' || id === 'Y' || id === 'line' || id === 'circle' ? id : 'e' + id.slice(1)), es = l => [...l].map(E), sorted = l => es(l).sort();
const con = c => {
  const k = c.k === 'dist' ? { x: 'width', y: 'height' }[c.dir] || 'dist' : c.k === 'gap' && c.p == null ? 'apart' : c.k;
  return [k, ...['p', 'q'].filter(f => c[f] != null).map(f => 'p' + c[f]), ...REFS.filter(f => c[f] != null).map(f => E(c[f]))].join(' ');
};
const text = s => [
  'sketch 1 last ' + s.n,
  ...s.pts.slice(1).map((p, i) => `p${i + 1} ${p[0]} ${p[1]}${s.fixed.includes(i + 1) ? ' fixed' : ''}`),
  ...s.ents.map(e => E(e.id) + ' ' + { line: () => `line p${e.a} p${e.b}`, circle: () => `circle p${e.c} ${e.r}`, arc: () => `arc p${e.c} p${e.a} p${e.b}`, point: () => `dot p${e.p}` }[e.t]() + (e.help ? ' help' : '')),
  ...s.cons.map(c => c.id + ' ' + con(c) + (SIZE.has(c.k) ? ' = ' + c.v : '') + (c.side != null ? ' side ' + c.side : '') + (c.as ? ' as ' + c.as : '') + (c.driven ? ' follows' : '') + (c.quiet ? ' quiet' : '') + (c.flip ? ' turned' : '')),
  'end'].join('\n');
const write = (...l) => out.push(l.join(' ')), places = s => write('>', 'at', ...s.pts.slice(1).flat(), ...s.ents.filter(e => e.t === 'circle').map(e => e.r));
const refusal = r => write('>', 'no', ...(r.clash || []), ':', r.why);

// ---- sketches ----
const point = (s, p) => s.pts.push(p) - 1;
const arcAt = (s, c, r, a, b) => { const q = s.pts[c], at = w => point(s, [q[0] + r * Math.cos(w), q[1] + r * Math.sin(w)]); return K.arc(s, c, at(a), at(b)); };
function joined(n, share) { // things that share points
  const s = K.make(), P = [0], p = () => { if (chance(share) && P.length > 1) return pick(P); const i = point(s, place(80)); P.push(i); return i; };
  for (let i = 0; i < n; i++) {
    const t = rnd(); if (t < 0.6) { const a = p(); let b = p(); while (a === b) b = p(); K.line(s, a, b, chance(0.08)); } else if (t < 0.8) K.circle(s, p(), between(3, 30), chance(0.08));
    else if (t < 0.97) { const c = p(), a = between(0, 6); arcAt(s, c, between(5, 30), a, a + between(0.5, 5.5)); const e = s.ents[s.ents.length - 1]; P.push(e.a, e.b); } else K.dot(s, p());
  }
  return s;
}
function clutter(n) { // shapes across each other
  const s = K.make(); for (let i = 0; i < n; i++) {
    const t = rnd(); if (t < 0.35) K.line(s, place(50), place(50)); else if (t < 0.55) K.circle(s, place(50), between(4, 35)); else if (t < 0.7) { const c = point(s, place(50)), a = between(0, 6); arcAt(s, c, between(5, 35), a, a + between(0.4, 5.8)); }
    else if (t < 0.85) { const r = K.rect(s, place(50), place(50)); if (chance(0.5)) K.fillet(s, r.pts, 3); } else if (t < 0.95) K.slot(s, place(50), place(50), between(3, 12)); else K.polygon(s, place(50), place(50), 3 + below(5));
  } return s;
}

// ---- constraints to try ----
// What a size reads now, NaN if it makes no sense. An axis is only 1 mm long here, so an angle to it may mean another corner than in the solver.
const read = (s, c) => { if (REFS.some(f => ['X', 'Y'].includes(c[f]))) return NaN; try { return K.measure(s, c); } catch { return NaN; } };
const KINDS = ['level', 'upright', 'together', 'fix', 'on', 'middle', 'parallel', 'square', 'inline', 'tangent', 'equal', 'concentric', 'alike', 'len', 'dist', 'gap', 'dia', 'rad', 'angle'];
function ask(s, wild) { // wild: also things that make no sense
  const P = [...K.points(s)], E = [...s.ents.map(e => e.id), 'X', 'Y'], L = [...s.ents.filter(isLine).map(e => e.id), ...(chance(0.3) ? ['X', 'Y'] : [])], O = s.ents.filter(isRound).map(e => e.id), p = () => pick(P), any = l => pick(wild || !l.length ? E : l), k = pick(KINDS), c = { k };
  if (k === 'level' || k === 'upright') { if (chance(0.5)) c.e = any(L); else { c.p = p(); c.q = p(); } } else if (k === 'together') { c.p = p(); c.q = p(); } else if (k === 'fix') c.p = p(); else if (k === 'on') { c.p = p(); c.e = any(chance(0.6) ? L : O); } else if (k === 'middle') { c.p = p(); c.e = any(chance(0.8) ? L : O); }
  else if (k === 'parallel' || k === 'square' || k === 'inline' || k === 'angle') { c.a = any(L); c.b = any(L); } else if (k === 'tangent') { c.a = any(chance(0.6) ? L : O); c.b = any(O); } else if (k === 'equal') { const l = chance(0.6) ? L : O; c.a = any(l); c.b = any(l); } else if (k === 'concentric') { c.a = any(O); c.b = any(O); }
  else if (k === 'alike') { c.p = p(); c.q = p(); c.e = any(L); } else if (k === 'len') c.e = any(L); else if (k === 'dist') { c.p = p(); c.q = p(); const d = pick([null, 'x', 'y']); if (d) c.dir = d; } else if (k === 'gap') { if (chance(0.7)) { c.p = p(); c.e = any(L); } else { const l = chance(0.7) ? L : O; c.e = any(l); c.e2 = any(l); } } else c.e = any(O);
  if (!SIZE.has(k)) return c;
  const now = read(s, c);
  c.v = !Number.isFinite(now) || chance(0.15) ? between(1, 150) : chance(0.3) ? now : now * between(0.4, 1.8); if (chance(0.05)) c.v = pick([0, -c.v, 5 * c.v]); if (k === 'angle' && Math.abs(c.v) > 180) c.v = 170; if (k === 'angle' && chance(0.3)) c.at = place(60); return c;
}

// ---- questions ----
const holds = r => write('>', 'ok', r.moved);
function tries(s, n) { // gives the sketch with one of those that were taken
  let next = null; for (let i = 0; i < n; i++) {
    const c = ask(s, chance(0.08)), T = K.clone(s), r = K.add(T, c); write('?', 'add', con(c), ...(c.v == null ? [] : ['=', c.v]), ...(c.at ? ['at', ...c.at] : []));
    if (!r.ok) { refusal(r); continue; } if (r.driven) write('>', 'follows', r.v, ...r.by); else { holds(r); next = T; } places(T);
  } return next;
}
function changes(s) {
  for (const c of s.cons.filter(c => SIZE.has(c.k) && !c.as && !c.driven).slice(0, 3)) { const T = K.clone(s), v = c.v * (chance(0.2) ? between(3, 9) : between(0.6, 1.6)); if (c.k === 'angle' && v > 180) continue; const r = K.set(T, c.id, v); write('?', 'set', c.id, v); if (r.ok) { holds(r); places(T); } else refusal(r); }
}
function pull(s) {
  const T = K.clone(s), thing = chance(0.4) ? pick(T.ents) : null, P = [...K.points(T)].filter(p => p), p = pick(P); if (!thing && p == null) return; const g = thing && thing.t !== 'point' ? seg(T, thing) : null, from = !thing ? T.pts[p] : g ? G.at(g, between(0.1, 0.9)).p : T.pts[thing.p], d = thing ? { e: thing.id, from: [...from], to: [...from] } : { p, to: [...from] }, r = between(2, 50), w = between(0.5, 3), f = between(0, 6), n = 8;
  const at = Array.from({ length: n }, (_, i) => { const u = (i + 1) / n; return [from[0] + r * Math.sin(3 * u) * Math.cos(f + w * u), from[1] + r * Math.sin(3 * u) * Math.sin(f + w * u)]; }); write('?', 'drag', thing ? E(thing.id) : 'p' + p, ...from, ...at.flat());
  for (const to of at) { d.to = to; const v = K.solve(T, { drag: d }); write('>', v.ok ? 'ok' : 'off', v.moved); places(T); }
}
const seg = (s, e) => isLine(e) ? G.line(s.pts[e.a], s.pts[e.b]) : e.t === 'circle' ? G.circle(s.pts[e.c], e.r).segs[0] : G.arc(s.pts[e.a], s.pts[e.b], s.pts[e.c], 1);
function looks(s) {
  const t = K.state(s); write('?', 'state'); write('>', 'free', t.free); write('>', 'loose', ...es(t.loose)); write('>', 'points', ...[...t.loosePts].map(p => 'p' + p)); write('>', 'extra', ...t.extra); if (t.clash.length || t.why) refusal(t);
}
function areas(s) {
  const l = K.regions(s); write('?', 'regions'); for (const r of l) { const l = r.outline.segs, mid = [0, 1].map(k => l.reduce((m, g) => m + G.at(g, 0.5).p[k] / l.length, 0)); write('>', 'area', r.area, l.length, r.holes.length, ...mid, ...sorted(r.ents)); } for (const g of l.gaps) write('>', 'gap', g.d, ...g.a, ...g.b);
  for (let i = 0; i < 3 && l.length; i++) { const p = place(60); write('?', 'in', ...p); write('>', K.regionAt(l, p)); }
  if (l.length > 1) { const n = l.map((_, i) => i).filter(() => chance(0.5)), o = K.outlineOf(n.map(i => l[i])); write('?', 'outline', ...n); for (const r of o ? [o, ...o.more] : []) write('>', r.area, r.outline.segs.length, r.holes.length); }
}
function names(s) { write('?', 'names'); for (const e of s.ents) write('>', E(e.id), K.label(s, e.id)); for (const p of K.points(s)) write('>', 'p' + p, K.label(s, p)); }
function snaps(s) {
  const P = [...K.points(s)]; for (let i = 0; i < 4; i++) {
    const e = pick(s.ents), g = e.t === 'point' ? null : seg(s, e), tol = between(0.5, 3), b = g && chance(0.7) ? G.at(g, rnd()).p : place(60), at = [b[0] + between(-1, 1) * tol, b[1] + between(-1, 1) * tol], p = chance(0.7) ? pick(P) : null, last = p == null ? null : s.ents.find(e => e.a === p || e.b === p), draw = p != null && chance(0.3) ? pick(['rect', 'circle']) : 'line', chain = last ? last.id : null;
    const r = K.snap(s, at, tol, { from: p == null ? null : s.pts[p], chain, draw }); write('?', 'snap', draw, ...at, tol, p == null ? '-' : 'p' + p, chain ? E(chain) : '-'); if (!r) continue;
    write('>', 'to', ...r.p, r.r ?? '-', r.join == null ? '-' : 'p' + r.join, r.weak ? 'weak' : 'holds', ':', r.say); for (const c of r.cons) write('>', 'con', con(c).replace(/pnew/g, 'new'));
  }
}
function meant(s) { const T = K.clone(s); T.cons = []; const ids = T.ents.map(e => e.id).filter(() => chance(0.6)), g = K.guess(T, ids); write('?', 'guess', ...es(ids)); for (const c of g) write('>', con(c), ':', c.say); }
function goes(s) { if (K.state(s).free > 14) return; write('?', 'ways'); for (const w of K.ways(s)) write('>', w.kind, w.amp, ...w.at, w.near, w.ents.length, w.pts.length, ':', w.say + '. ' + w.also); }
function shapes(s) { // what changes shapes
  const T0 = K.clone(s), put = (r, T) => { if (r.why) refusal({ why: r.why }); else { write('>', 'ok', 0); places(T); } }, real = s.ents.filter(e => !e.help && e.t !== 'point'); if (!real.length) return;
  { const T = K.clone(T0), e = pick(real), p = G.at(seg(T, e), rnd()).p; write('?', 'trim', E(e.id), ...p); put(K.trim(T, e.id, p), T); }
  { const T = K.clone(T0), p = pick([...K.points(T)]), r = between(1, 12); write('?', 'fillet', 'p' + p, r); put(K.fillet(T, p, r), T); }
  { // the row a thing belongs to. Left out is what the first version cannot do: a single open one, which it moves instead of making a copy, and two lines in a row, which it ties like circles
    const T = K.clone(T0), row = [pick(real)]; for (const e of row) for (const o of real) if (!row.includes(o) && [e.a, e.b].some(p => p != null && [o.a, o.b].includes(p))) row.push(o);
    const ids = row.map(e => e.id), d = between(-12, 12), dir = e => { const a = s.pts[e.a], b = s.pts[e.b], l = far(a, b); return [(b[0] - a[0]) / l, (b[1] - a[1]) / l]; }, inRow = row.some(e => row.some(o => o !== e && isLine(e) && isLine(o) && [e.a, e.b].some(p => p === o.a || p === o.b) && Math.abs(dir(e)[0] * dir(o)[1] - dir(e)[1] * dir(o)[0]) < 1e-4));
    if ((row.length > 1 || row[0].t === 'circle') && !inRow) { write('?', 'offset', d, ...es(ids)); put(K.offset(T, ids, d), T); }
  }
  { const T = K.clone(T0), ids = real.map(e => e.id).filter(() => chance(0.4)), l = pick(['X', 'Y', ...real.filter(isLine).map(e => e.id)]); write('?', 'mirror', E(l), ...es(ids)); put(K.mirror(T, ids, l), T); }
}

for (let n = 0; n < +count; n++) {
  let s = chance(0.6) ? joined(3 + below(7), between(0.2, 0.7)) : clutter(1 + below(4));
  for (let i = below(8); i > 0; i--) { const c = ask(s, false); if (SIZE.has(c.k)) { const v = read(s, c); if (!(v > 1e-3)) continue; c.v = v; if (c.k === 'angle' && chance(0.5)) c.v = Math.min(179, c.v * 1.05); } else if (chance(0.6)) continue; const T = K.clone(s); if (K.add(T, c).ok) s = T; }
  if (chance(0.5)) s.pts.forEach((p, i) => { if (i) { p[0] += between(-1, 1); p[1] += between(-1, 1); } }); // no longer solved
  write('case', n); out.push(text(s)); write('?', 'solve'); { const T = K.clone(s), r = K.solve(T); write('>', r.ok ? 'ok' : 'off', r.moved); if (r.ok) { places(T); s = T; } }
  if (chance(0.3)) looks(s);
  out.push(text(s)); let next = tries(s, 5); pull(s); looks(s); areas(s); names(s); snaps(s); meant(s); changes(s); shapes(s); if (n % 3 === 0) goes(s);
  for (let k = 0; k < 3 && next; k++) { s = next; out.push(text(s)); next = tries(s, 4); pull(s); looks(s); if (k === 2) { areas(s); names(s); changes(s); if (n % 3 === 0) goes(s); } }
}
writeFileSync(file, out.join('\n') + '\ndone\n');
