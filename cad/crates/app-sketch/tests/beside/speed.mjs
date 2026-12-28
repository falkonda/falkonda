// How long the first version of the solver takes for the sketches of examples/speed.rs, which runs this.
// node speed.mjs <folder of the concept> prints `<sketch> <things> <what> = <ms of half of all calls> <ms of 99 of 100>`.
import { readFileSync } from 'node:fs';
import { runInThisContext } from 'node:vm';
for (const f of ['geom2.js', 'sketch.js']) runInThisContext(readFileSync(process.argv[2] + '/js/' + f, 'utf8'), { filename: f });
const K = globalThis.F.sk, point = (s, x, y) => s.pts.push([x, y]) - 1;

function comb(things) {
  const teeth = Math.max(1, Math.floor((things + 4) / 8)), s = K.make(), p = [0];
  for (let i = 0; i < teeth; i++) { const x = 16 * i, y = 20 + i % 3; for (const [a, b] of [[x + 10, 0], [x + 10, y], [x + 16, y], [x + 16, 0]]) p.push(point(s, a, b)); }
  const x = 16 * teeth; for (const [a, b] of [[x + 10, 0], [x + 10, -15], [0, -15]]) p.push(point(s, a, b));
  const l = p.map((a, i) => K.line(s, a, p[(i + 1) % p.length])); l.forEach((e, i) => K.tie(s, { k: i % 2 ? 'upright' : 'level', e }));
  const f = K.fillet(s, p.slice(1, 1 + 4 * teeth), 1.5); if (f.why) throw new Error(f.why);
  return [s, K.ent(s, l[2]).a, { k: 'upright', e: l[2] }];
}
function truss(things) {
  const s = K.make(), p = [0]; let bars = 0;
  for (let i = 1; i <= Math.floor(things / 2); i++) { const x = 10 * i, y = i % 2 ? 17 : 0; p.push(point(s, 0.98 * x - 0.2 * y, 0.2 * x + 0.98 * y)); }
  for (let i = 1; i < p.length; i++) for (let j = Math.max(0, i - 2); j < i; j++) { const e = K.line(s, p[j], p[i]); if (++bars % 7 !== 3) K.tie(s, { k: 'len', e, v: K.measure(s, { k: 'len', e }) }); }
  const c = { k: 'dist', p: 0, q: p[p.length - 1] }; return [s, c.q, { ...c, v: 10 * K.measure(s, c) }];
}

const now = () => performance.now(), middle = l => { l.sort((a, b) => a - b); return [l[l.length >> 1], l[Math.floor(l.length * 99 / 100)]]; };
function clock(f) {
  let start = now(), n = 0; while (n < 300 && now() - start < 300) f(n++);
  const l = []; start = now(); while (l.length < 5 || l.length < 1000 && now() - start < 700) { const t = now(); f(n + l.length); l.push(now() - t); }
  return middle(l);
}
for (const asked of [10, 50, 200]) for (const [name, [s, p, no]] of [['comb', comb(asked)], ['truss', truss(asked)]]) {
  if (!K.solve(s).ok) throw new Error(name + ' has no solution');
  const rest = K.clone(s), from = [...s.pts[p]], way = i => { const u = i / 40; return [from[0] + 4 * Math.sin(u), from[1] + 6 * Math.sin(1.7 * u)]; };
  const show = (what, t) => console.log(`${name} ${rest.ents.length} ${what} = ${t[0]} ${t[1]}`), d = { p, to: from };
  show('drag, one step', clock(i => { d.to = way(i); if (!K.solve(s, { drag: d }).ok) throw new Error('lost'); }));
  show('drag, first step', clock(i => { if (!K.solve(K.clone(rest), { drag: { p, to: way(i) } }).ok) throw new Error('lost'); }));
  const long = { k: 'len', e: rest.ents[2].id }; long.v = 1.1 * K.measure(rest, long);
  const add = (c, ok) => clock(() => { if (K.add(K.clone(rest), { ...c }).ok !== ok) throw new Error('not what was meant'); }); show('add, taken', add(long, true)); show('add, refused', add(no, false));
  const e = rest.ents[rest.ents.length >> 1], [a, b] = [rest.pts[e.a], rest.pts[e.b]], mid = [a[0] + 0.4 * (b[0] - a[0]), a[1] + 0.4 * (b[1] - a[1])], bites = [];
  const ways = clock(() => { const job = K.waysJob(rest); while (!job.done) { const t = now(); job.step(0); bites.push(now() - t); } });
  show('regions', clock(() => K.regions(rest)));
  show('snap', clock(i => { const w = way(i); K.snap(rest, [mid[0] + 0.2 * (w[0] - from[0]), mid[1] + 0.2 * (w[1] - from[1])], 1.5); }));
  show('state', clock(() => K.state(rest)));
  show('solve', clock(() => K.solve(K.clone(rest))));
  show('clone', clock(() => K.clone(rest)));
  show('ways, all', ways);
  show('ways, one bite', middle(bites));
}
