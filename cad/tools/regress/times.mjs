// node times.mjs OLD NEW [ROUNDS]: runs the twelve comparison parts with two builds of `kern` in
// turn and keeps the fastest run of each, so that other work on the computer matters less.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
const kern = [process.argv[2], process.argv[3]].map(p => resolve(p)), rounds = +(process.argv[4] || 10);
const parts = join(dirname(fileURLToPath(import.meta.url)), "../tokens/parts"), out = mkdtempSync(join(tmpdir(), "kern-"));
const sum = [0, 0];
for (const f of readdirSync(parts).filter(f => f.endsWith(".kern")).sort()) {
  const best = [Infinity, Infinity];
  for (let i = 0; i < rounds; i++) for (const k of [0, 1]) {
    const t = performance.now(), r = spawnSync(kern[k], ["run", join(parts, f), "--out", out], { encoding: "utf8", timeout: 30000 });
    best[k] = Math.min(best[k], performance.now() - t);
    if (r.status !== 0) throw new Error(f + ": " + r.stdout + r.stderr);
  }
  sum[0] += best[0]; sum[1] += best[1];
  console.log(f.padEnd(16), ...best.map(t => t.toFixed(1).padStart(8)), "ms");
}
console.log("together".padEnd(16), ...sum.map(t => t.toFixed(0).padStart(8)), "ms");
rmSync(out, { recursive: true });
