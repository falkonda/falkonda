// The bridge between the browser and the program of the page, which is written in Rust (crates/app-page/src/run). Nothing is decided here,
// and texts only ever become texts: no name and no note can turn into a piece of the page or into code.
(async () => {
"use strict";
const $ = i => document.getElementById(i), sorry = s => { $("wait").textContent = s; document.body.className = "sorry"; };
const canvas = $("stage");
if (!self.WebAssembly || !self.DecompressionStream) return sorry("This browser is too old to show it. One from 2023 or later can.");
const gl = canvas.getContext("webgl2", { alpha: true, antialias: false, depth: false, premultipliedAlpha: true, powerPreference: "high-performance" });
if (!gl) return sorry("This browser cannot draw in 3D. Another one may, or it is switched off in its settings.");
const opened = async id => {
  const s = atob($(id).textContent.trim()), b = new Uint8Array(s.length);
  for (let i = 0; i < b.length; i++) b[i] = s.charCodeAt(i);
  $(id).remove();
  return new Uint8Array(await new Response(new Blob([b]).stream().pipeThrough(new DecompressionStream("deflate"))).arrayBuffer());
};
let w, asked = false;
const dark = matchMedia("(prefers-color-scheme: dark)");
const F = new Map(), T = [null], put = o => T.push(o) - 1, D = new TextDecoder(), E = new TextEncoder();
const str = (p, n) => D.decode(new Uint8Array(w.memory.buffer, p, n)), f32 = (p, n) => new Float32Array(w.memory.buffer, p, n), u8 = (p, n) => new Uint8Array(w.memory.buffer, p, n);
const given = (s, f) => { const b = E.encode(s), p = w.room(b.length); u8(p, b.length).set(b); return f(p, b.length); };
const next = () => { if (!asked) { asked = true; requestAnimationFrame(t => { asked = false; w.frame(t); }); } };
const js = {
  next, sorry: (p, n) => sorry(str(p, n)), log: (p, n) => console.log(str(p, n)),
  // what stands on the page
  find: (p, n) => { const i = str(p, n); if (!F.has(i)) F.set(i, put($(i))); return F.get(i); },
  make: (p, n, up, cp, cn) => { const e = document.createElement(str(p, n)); if (cn) e.className = str(cp, cn); T[up].append(e); return put(e); },
  text: (h, p, n) => { T[h].textContent = str(p, n); },
  wipe: h => T[h].replaceChildren(), drop: h => { T[h] = null; },
  say: (h, kp, kn, p, n) => T[h].setAttribute(str(kp, kn), str(p, n)),
  show: (h, on) => { T[h].hidden = !on; },
  put: (h, x, y) => { T[h].style.transform = `translate(${x}px,${y}px)`; },
  hue: (h, c) => T[h].style.setProperty("--c", "#" + (c >>> 0).toString(16).padStart(6, "0")),
  deep: (h, n) => T[h].style.setProperty("--deep", n),
  span: (h, lo, hi, step, v) => { const e = T[h]; e.min = lo; e.max = hi; e.step = step; e.value = v; },
  on: (h, name, code) => { const e = T[h], k = ["click", "input", "change", "pointerenter", "pointerleave"][name]; e.addEventListener(k, v => { w.act(code, name === 1 || name === 2 ? (e.type === "checkbox" ? +e.checked : +e.value) : v.detail); next(); }); },
  reveal: h => T[h].scrollIntoView({ block: "nearest" }),
  high: h => T[h].offsetHeight, dark: () => +dark.matches,
  // the graphics card
  program: (v, vn, f, fn) => {
    const g = gl.createProgram();
    for (const [k, s] of [[gl.VERTEX_SHADER, str(v, vn)], [gl.FRAGMENT_SHADER, str(f, fn)]]) { const q = gl.createShader(k); gl.shaderSource(q, s); gl.compileShader(q); gl.attachShader(g, q); }
    gl.linkProgram(g);
    if (!gl.getProgramParameter(g, gl.LINK_STATUS) && !gl.isContextLost()) throw Error("The drawing could not be prepared: " + gl.getProgramInfoLog(g) + gl.getAttachedShaders(g).map(q => gl.getShaderInfoLog(q)).join(" "));
    return put(g);
  },
  place: (g, p, n) => put(gl.getUniformLocation(T[g], str(p, n))), use: g => gl.useProgram(T[g]),
  uniform4: (l, p, n) => gl.uniform4fv(T[l], f32(p, n * 4)), uniform1i: (l, v) => gl.uniform1i(T[l], v),
  buffer: () => put(gl.createBuffer()), bind: (k, b) => gl.bindBuffer(k, T[b]), fill: (k, p, n, how) => gl.bufferData(k, u8(p, n), how),
  array: () => put(gl.createVertexArray()), hold: a => gl.bindVertexArray(T[a]),
  point: (i, n, k, norm, step, at, each) => { gl.enableVertexAttribArray(i); if (k === gl.UNSIGNED_INT) gl.vertexAttribIPointer(i, n, k, step, at); else gl.vertexAttribPointer(i, n, k, !!norm, step, at); gl.vertexAttribDivisor(i, each); },
  texture: (inner, wide, high, format, kind, soft) => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t); gl.texImage2D(gl.TEXTURE_2D, 0, inner, wide, high, 0, format, kind, null); for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, soft ? gl.LINEAR : gl.NEAREST], [gl.TEXTURE_MAG_FILTER, soft ? gl.LINEAR : gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v); return put(t); },
  paint: (t, wide, high, p) => { gl.bindTexture(gl.TEXTURE_2D, T[t]); gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, wide, high, gl.RGBA, gl.FLOAT, f32(p, wide * high * 4)); },
  look: (unit, t) => { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, T[t]); },
  store: (n, inner, wide, high) => { const r = gl.createRenderbuffer(); gl.bindRenderbuffer(gl.RENDERBUFFER, r); gl.renderbufferStorageMultisample(gl.RENDERBUFFER, Math.min(n, gl.getParameter(gl.MAX_SAMPLES)), inner, wide, high); return put(r); },
  frame: () => put(gl.createFramebuffer()), into: f => gl.bindFramebuffer(gl.FRAMEBUFFER, T[f]),
  hang: (at, t) => gl.framebufferTexture2D(gl.FRAMEBUFFER, at, gl.TEXTURE_2D, T[t], 0), hang_store: (at, r) => gl.framebufferRenderbuffer(gl.FRAMEBUFFER, at, gl.RENDERBUFFER, T[r]),
  blit: (from, to, a, b, c, d, soft) => { gl.bindFramebuffer(gl.READ_FRAMEBUFFER, T[from]); gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, T[to]); gl.blitFramebuffer(0, 0, a, b, 0, 0, c, d, gl.COLOR_BUFFER_BIT, soft ? gl.LINEAR : gl.NEAREST); },
  free: (k, h) => { const o = T[h]; T[h] = null; [gl.deleteTexture, gl.deleteRenderbuffer, gl.deleteFramebuffer, gl.deleteBuffer, gl.deleteVertexArray][k].call(gl, o); },
  turn_on: k => gl.enable(k), turn_off: k => gl.disable(k), depth: (k, write) => { gl.depthFunc(k); gl.depthMask(!!write); },
  blend: (a, b) => gl.blendFunc(a, b), cull: k => gl.cullFace(k), push: (a, b) => gl.polygonOffset(a, b), view: (a, b) => gl.viewport(0, 0, a, b),
  clear: (r, g, b, a, k) => { gl.clearColor(r, g, b, a); gl.clear(k); },
  strip: (k, n, many) => gl.drawArraysInstanced(k, 0, n, many), draw: (k, n, kind, at, many) => gl.drawElementsInstanced(k, n, kind, at, many),
  canvas: (a, b) => { canvas.width = a; canvas.height = b; }, lost: () => +gl.isContextLost(),
  // drawn by the processor, as on computers without a graphics card
  slow: () => { const i = gl.getExtension("WEBGL_debug_renderer_info"); return +/swiftshader|llvmpipe|software|basic render/i.test(gl.getParameter(i ? i.UNMASKED_RENDERER_WEBGL : gl.RENDERER)); },
};
try {
  const [code, data] = await Promise.all([opened("program"), opened("design")]);
  w = (await WebAssembly.instantiate(code, { js })).instance.exports;
  const p = w.room(data.length);
  u8(p, data.length).set(data);
  if (!w.start(p, data.length, +matchMedia("(pointer: coarse)").matches, +matchMedia("(prefers-reduced-motion: reduce)").matches)) return;
} catch (e) { console.error(e); return sorry("It could not be opened. The file may be damaged."); }
dark.addEventListener("change", () => size());
const size = () => { const r = canvas.getBoundingClientRect(); w.resize(r.width, r.height, devicePixelRatio || 1); next(); };
new ResizeObserver(size).observe(canvas);
matchMedia("(resolution: 1dppx)").addEventListener("change", size);
const mods = e => +e.shiftKey | (e.ctrlKey || e.metaKey) << 1 | e.altKey << 2;
const hand = kind => e => { const r = canvas.getBoundingClientRect(); if (kind === 0) { canvas.setPointerCapture(e.pointerId); canvas.dataset.by = "hand"; canvas.focus({ preventScroll: true }); } w.hand(kind, e.pointerId, e.clientX - r.left, e.clientY - r.top, kind === 0 ? e.button : e.buttons, mods(e), e.pointerType === "touch", e.timeStamp); next(); };
["pointerdown", "pointermove", "pointerup", "pointercancel", "pointerleave"].forEach((n, i) => canvas.addEventListener(n, hand(i)));
canvas.addEventListener("contextmenu", e => e.preventDefault());
canvas.addEventListener("wheel", e => { e.preventDefault(); const r = canvas.getBoundingClientRect(); w.wheel(e.clientX - r.left, e.clientY - r.top, e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1), e.ctrlKey); next(); }, { passive: false });
addEventListener("keydown", e => { delete canvas.dataset.by; if (e.ctrlKey || e.metaKey || e.altKey || /^(text|search|number)$/.test(e.target.type)) return; if (given(e.key, (p, n) => w.key(p, n, e.target === canvas || e.target === document.body, e.target.type === "range"))) e.preventDefault(); next(); });
canvas.addEventListener("webglcontextlost", e => e.preventDefault());
canvas.addEventListener("webglcontextrestored", () => { w.again(); next(); });
$("seek").addEventListener("input", e => { given(e.target.value, (p, n) => w.seek(p, n)); next(); });
size();
document.body.className = "ready";
})();
