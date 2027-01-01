// The city itself: ground, streets, buildings, trees, landmarks, and the landfill beyond the edge of the map.
import * as THREE from 'three';
import { GLTFLoader } from '../three/GLTFLoader.js';

export const G = { night: { value: 0 }, hour: { value: 12 }, time: { value: 0 }, px: { value: 0.001 }, paint: { value: 0 }, road: { value: 1 }, see: { value: new THREE.Vector4(0, 0, 0, 0) } };
let made = 0;
const lin = (c) => { const x = c / 255; return x < 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; };
const col = (h) => new THREE.Color(h);
export const loader = new GLTFLoader();
export const model = (n) => loader.loadAsync(`models/${n}.glb`).then((g) => g.scene);

export async function loadWorld(step) {
  const r = await fetch('api/world'), total = +r.headers.get('content-length') || 6.5e6, parts = []; let got = 0;
  for (const rd = r.body.getReader(); ;) { const { done, value } = await rd.read(); if (done) break; parts.push(value); got += value.length; step(got / total); }
  const b = new Uint8Array(got); let o = 0; for (const p of parts) { b.set(p, o); o += p.length; }
  const n = new DataView(b.buffer).getUint32(0, true), W = JSON.parse(new TextDecoder().decode(b.subarray(4, 4 + n))), base = (4 + n + 3) & ~3;
  for (const [k, [t, at, len]] of Object.entries(W.sections)) W[k] = new { f32: Float32Array, u32: Uint32Array, u8: Uint8Array }[t](b.buffer, base + at, len);
  const { nx, nz, cell, x0, z0, ground } = W;
  W.h = (x, z) => { const u = Math.min(Math.max((x - x0) / cell, 0), nx - 1.001), v = Math.min(Math.max((z - z0) / cell, 0), nz - 1.001), i = u | 0, j = v | 0, f = u - i, g = v - j, a = ground[j * nx + i], p = ground[j * nx + i + 1], q = ground[(j + 1) * nx + i], d = ground[(j + 1) * nx + i + 1]; return f + g <= 1 ? a + (p - a) * f + (q - a) * g : d + (q - d) * (1 - f) + (p - d) * (1 - g); };
  W.x1 = x0 + (nx - 1) * cell; W.z1 = z0 + (nz - 1) * cell;
  W.inside = (x, z) => x > x0 && x < W.x1 && z > z0 && z < W.z1;
  const far = W.h; W.h = (x, z) => { if (W.inside(x, z)) return far(x, z); const dx = Math.max(x0 - x, x - W.x1, 0), dz = Math.max(z0 - z, z - W.z1, 0), t = Math.min(Math.hypot(dx, dz) / 2600, 1); return far(x, z) * (1 - t) + 552 * t - 0.4; };
  W.ll = (x, z) => [W.origin[0] - z / (110574 * 1.0067), W.origin[1] + x / (Math.cos(W.origin[0] * Math.PI / 180) * 111320)];
  return W;
}

const shade = (mat, vert, frag, head = '', uni = {}) => { mat.onBeforeCompile = (s) => { Object.assign(s.uniforms, { uNight: G.night, uHour: G.hour, uTime: G.time, uPx: G.px, uPaint: G.paint, uRoad: G.road, uSee: G.see }, uni); const h = 'uniform float uNight, uHour, uTime, uPx, uPaint, uRoad; uniform vec4 uSee;\n' + head; s.vertexShader = h + s.vertexShader; s.fragmentShader = h + s.fragmentShader; vert && (s.vertexShader = vert(s.vertexShader)); frag && (s.fragmentShader = frag(s.fragmentShader)); }; const id = `kosh${made++}`; mat.customProgramCacheKey = () => id; return mat; };

// Buildings that stand between you and what you follow open up, with a soft dotted edge.
const CUT = `void cut(vec3 p) { if (uSee.w < .5) return; vec3 d = uSee.xyz - cameraPosition; float L = length(d); d /= L; vec3 q = p - cameraPosition; float a = dot(q, d); if (dot(p.xz - uSee.xz, normalize(d.xz + vec2(1e-5))) > -2.2) return; float off = length(q - d * a), R = (5. + L * .13) * (.35 + .65 * a / L) + 3.; float k = smoothstep(R * .8, R * 1.15, off); if (k < 1. && k <= fract(52.9829189 * fract(dot(floor(gl_FragCoord.xy), vec2(.06711056, .00583715))))) discard; }\n`;
export const LAND = { land: col('#d0dcba'), park: col('#8ebb6c'), water: col('#7fbccb'), urban: col('#dce0d1') };
function ground(W, scene) {
  const tex = new THREE.TextureLoader().load('api/land'); tex.flipY = false; tex.anisotropy = 8; tex.generateMipmaps = true;
  const u = { uLand: { value: tex }, cLand: { value: LAND.land }, cPark: { value: LAND.park }, cWater: { value: LAND.water }, cUrban: { value: LAND.urban }, uBox: { value: new THREE.Vector4(W.x0, W.z0, W.x1 - W.x0, W.z1 - W.z0) } };
  const mat = shade(new THREE.MeshLambertMaterial(), (v) => v.replace('#include <begin_vertex>', '#include <begin_vertex>\nvAt = position;'), (f) => f.replace('#include <color_fragment>', `
    vec2 uv = (vAt.xz - uBox.xy) / uBox.zw; float inside = step(0., uv.x) * step(uv.x, 1.) * step(0., uv.y) * step(uv.y, 1.); vec3 k = texture2D(uLand, uv).rgb * inside;
    vec3 c = mix(mix(cLand, cUrban, k.b), cPark, k.r); c = mix(c, cWater * (1. + .06 * sin(vAt.x * .09 + uTime) * sin(vAt.z * .11 - uTime * .8)), smoothstep(.4, .6, k.g));
    float d = vAt.y / 10.; float l = abs(fract(d - .5) - .5) / max(fwidth(d), 1e-5); c *= 1. - .035 * (1. - min(l, 1.)) * smoothstep(.6, .15, fwidth(d)) * (1. - k.g);
    vec2 fp = vAt.xz / 210. + .35 * sin(vAt.zx / 470.); float fd = fract(sin(dot(floor(fp), vec2(12.99, 78.23))) * 43758.5); c = mix(c, mix(vec3(.5, .67, .36), vec3(.75, .78, .54), fd), (1. - inside) * .42 * smoothstep(.0, .06, min(fract(fp.x), fract(fp.y))));
    diffuseColor.rgb = c * mix(vec3(1.), vec3(.062, .118, .135), uNight);`), 'varying vec3 vAt; uniform sampler2D uLand; uniform vec3 cLand, cPark, cWater, cUrban; uniform vec4 uBox;\n', u);
  const g = new THREE.Group(), K = 66;
  for (let cj = 0; cj < W.nz - 1; cj += K) for (let ci = 0; ci < W.nx - 1; ci += K) {
    const w = Math.min(K, W.nx - 1 - ci), h = Math.min(K, W.nz - 1 - cj), p = new Float32Array((w + 1) * (h + 1) * 3), nr = new Float32Array(p.length), ix = new Uint32Array(w * h * 6); let k = 0;
    for (let j = 0; j <= h; j++) for (let i = 0; i <= w; i++, k += 3) { const a = ci + i, b = cj + j, H = (x, z) => W.ground[Math.min(Math.max(z, 0), W.nz - 1) * W.nx + Math.min(Math.max(x, 0), W.nx - 1)]; p[k] = W.x0 + a * W.cell; p[k + 1] = H(a, b); p[k + 2] = W.z0 + b * W.cell; const dx = H(a - 1, b) - H(a + 1, b), dz = H(a, b - 1) - H(a, b + 1), L = Math.hypot(dx * 1.6, 2 * W.cell, dz * 1.6); nr[k] = dx * 1.6 / L; nr[k + 1] = 2 * W.cell / L; nr[k + 2] = dz * 1.6 / L; }
    k = 0; for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) { const a = j * (w + 1) + i, b = a + 1, c = a + w + 1, d = c + 1; ix[k++] = a; ix[k++] = c; ix[k++] = b; ix[k++] = b; ix[k++] = c; ix[k++] = d; }
    const q = new THREE.BufferGeometry(); q.setAttribute('position', new THREE.BufferAttribute(p, 3)); q.setAttribute('normal', new THREE.BufferAttribute(nr, 3)); q.setIndex(new THREE.BufferAttribute(ix, 1)); const m = new THREE.Mesh(q, mat); m.receiveShadow = true; m.renderOrder = 0; g.add(m);
  }
  // The land goes on past the edge of the data, flattening out, so the city does not end in a cliff.
  const xs = [], zs = [], grow = (a, b, out) => { for (let s = 9000; s > 0; s = s > 2500 ? s - 1200 : s - 250) out.push(a - s); for (let x = a; x < b; x += 128) out.push(x); out.push(b); for (let s = 250; s <= 9000; s = s >= 2500 ? s + 1200 : s + 250) out.push(b + s); }; grow(W.x0, W.x1, xs); grow(W.z0, W.z1, zs);
  const p = [], ix = [], n = xs.length; for (const z of zs) for (const x of xs) p.push(x, W.h(x, z) - (x < W.x0 || x > W.x1 || z < W.z0 || z > W.z1 ? 0.5 : 1.5), z);
  for (let j = 0; j < zs.length - 1; j++) for (let i = 0; i < n - 1; i++) { if (xs[i] >= W.x0 && xs[i + 1] <= W.x1 && zs[j] >= W.z0 && zs[j + 1] <= W.z1) continue; const a = j * n + i; ix.push(a, a + n, a + 1, a + 1, a + n, a + n + 1); }
  const q = new THREE.BufferGeometry(); q.setAttribute('position', new THREE.Float32BufferAttribute(p, 3)); q.setIndex(ix); q.computeVertexNormals(); g.add(new THREE.Mesh(q, mat)); scene.add(g);
}

// Lines that lie on the ground, as wide as the street is, but never thinner than a few pixels.
export function strip(lines, { pad = 0 } = {}) {
  const pos = [], side = [], info = [], col = [], ix = [];
  for (const l of lines) { const p = l.pts, n = p.length / 3; if (n < 2) continue; let s = 0; const first = pos.length / 3;
    for (let i = 0; i < n; i++) { const a = Math.max(i - 1, 0) * 3, b = Math.min(i + 1, n - 1) * 3; let dx = p[b] - p[a], dz = p[b + 2] - p[a + 2]; const L = Math.hypot(dx, dz) || 1; dx /= L; dz /= L; if (i) s += Math.hypot(p[i * 3] - p[i * 3 - 3], p[i * 3 + 2] - p[i * 3 - 1]);
      for (const k of [-1, 1]) { pos.push(p[i * 3], p[i * 3 + 1], p[i * 3 + 2]); side.push(-dz * k, dx * k); info.push(l.half + pad, k, s, l.px ?? 1); col.push(...(l.col ?? [1, 1, 1]), l.mark ?? 0); } }
    for (let i = 0; i < n - 1; i++) { const a = first + i * 2; ix.push(a, a + 1, a + 2, a + 2, a + 1, a + 3); } }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(new Float32Array(pos.length).map((_, i) => i % 3 === 1), 3)); g.setAttribute('aSide', new THREE.Float32BufferAttribute(side, 2)); g.setAttribute('aInfo', new THREE.Float32BufferAttribute(info, 4)); g.setAttribute('aCol', new THREE.Float32BufferAttribute(col, 4)); g.setIndex(ix); return g;
}
const SV = (lift) => (v) => v.replace('#include <begin_vertex>', `vec3 transformed = position; vInfo = aInfo; vCol = aCol; float far = length(cameraPosition - position); float w = max(aInfo.x, aInfo.w * uPx * far); vWide = w / max(aInfo.x, .01); transformed.xz += aSide * w;`).replace('#include <project_vertex>', `#include <project_vertex>\n mvPosition.xyz *= 1. - ${lift}; gl_Position = projectionMatrix * mvPosition;`);
const SH = 'varying vec4 vInfo, vCol; varying float vWide;\n', SA = '\nattribute vec2 aSide; attribute vec4 aInfo, aCol;\n';
function roads(W, scene) {
  // service, living, residential, unclassified, tertiary, secondary, primary, trunk, motorway
  const day = ['#f6f6f5', '#fafafa', '#ffffff', '#ffffff', '#ffffff', '#fffdf6', '#f8efc9', '#f2e2a6', '#ecd68e'].map((c) => col(c).toArray()), px = [0.15, 0.35, 0.45, 0.6, 0.9, 1.25, 1.6, 2.0, 2.2], by = Array.from({ length: 9 }, () => []), lines = [];
  const rank = new Float32Array(W.node.length / 2).fill(-1), wide = new Float32Array(rank.length), high = new Float32Array(rank.length);
  for (let i = 0; i < W.road_wide.length; i++) {
    const a = W.road_at[i], b = W.road_at[i + 1], k = W.road_info[i * 5], fl = W.road_info[i * 5 + 4]; if (fl & 2) continue; const lanes = W.road_info[i * 5 + 1], back = W.road_info[i * 5 + 2], w = W.road_wide[i];
    const e = { pts: W.road_pts.subarray(a * 3, b * 3), half: w / 2, col: day[k], px: px[k], k, mark: k >= 3 && w > 5.5 && back ? 1 : k >= 4 && lanes > 1 ? 2 : 0 }; lines.push(e); by[k].push(e);
    for (const [n, at] of [[W.road_ends[i * 2], a], [W.road_ends[i * 2 + 1], b - 1]]) { if (k > rank[n]) rank[n] = k; if (w / 2 > wide[n]) wide[n] = w / 2; high[n] = W.road_pts[at * 3 + 1]; }
  }
  const dots = []; for (let n = 0; n < rank.length; n++) if (rank[n] >= 0) { const k = rank[n], pts = [W.node[n * 2], high[n], W.node[n * 2 + 1]]; dots.push({ pts, half: wide[n], col: day[k], px: px[k], k }); }
  const disc = (list, pad) => { const pos = [], side = [], info = [], c = [], ix = []; for (const d of list) { const f = pos.length / 3; pos.push(...d.pts); side.push(0, 0); info.push(d.half + pad, 0, 0, d.px); c.push(...d.col, 0); for (let i = 0; i < 12; i++) { pos.push(...d.pts); side.push(Math.cos(i * Math.PI / 6), Math.sin(i * Math.PI / 6)); info.push(d.half + pad, 0, 0, d.px); c.push(...d.col, 0); ix.push(f, f + 1 + (i + 1) % 12, f + 1 + i); } } const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(new Float32Array(pos.length).map((_, i) => i % 3 === 1), 3)); g.setAttribute('aSide', new THREE.Float32BufferAttribute(side, 2)); g.setAttribute('aInfo', new THREE.Float32BufferAttribute(info, 4)); g.setAttribute('aCol', new THREE.Float32BufferAttribute(c, 4)); g.setIndex(ix); return g; };
  const mat = (casing) => { const m = shade(new THREE.MeshLambertMaterial({ side: THREE.DoubleSide, depthWrite: false, forceSinglePass: true }), (v) => SA + SV(casing ? '.0032' : '.004')(v), (f) => f.replace('#include <color_fragment>', casing ? 'diffuseColor.rgb = mix(vCol.rgb * vec3(.63, .645, .665), vec3(.03, .034, .042), uNight);' : `
      float main = smoothstep(.5, .9, (vCol.r - vCol.b) * 1.6 + .1); vec3 c = mix(vCol.rgb, mix(vec3(.075, .095, .13), vec3(.2, .155, .09), main), uNight);
      float near = smoothstep(.16, .05, fwidth(vInfo.y)); float dash = step(.5, fract(vInfo.z / 9.)); float mid = smoothstep(.16, .07, abs(vInfo.y) * vInfo.x) * (vCol.a > .5 ? 1. : 0.) * (vCol.a > 1.5 ? dash : max(dash, step(7., vInfo.x * 2.))); c = mix(c, mix(vec3(.74, .75, .77), vec3(.4), uNight), mid * near * .8);
      diffuseColor.rgb = c;`).replace('#include <emissivemap_fragment>', casing ? '' : 'totalEmissiveRadiance += uNight * mix(vec3(.03, .032, .036), vec3(.2, .13, .055), smoothstep(.5, .9, (vCol.r - vCol.b) * 1.6 + .1)) * (.55 + .45 * (1. - vInfo.y * vInfo.y)); { float lz = (fract(vInfo.z / 30.) - .5) * 30., lx = (vInfo.y - .8) * vInfo.x; float lamp = exp(-(lz * lz + lx * lx * 1.6) / 42.) * smoothstep(.5, .1, fwidth(vInfo.z / 30.)); totalEmissiveRadiance += uNight * lamp * vec3(.2, .14, .075); }'), SH); return m; };
  const A = mat(true), B = mat(false), add = (g, m, o) => { const q = new THREE.Mesh(g, m); q.renderOrder = o; q.receiveShadow = true; q.frustumCulled = false; scene.add(q); };
  add(strip(lines, { pad: 0.9 }), A, 1); add(disc(dots, 0.9), A, 1); by.forEach((l, k) => { if (l.length) add(strip(l), B, 2 + k * 0.1); const d = dots.filter((d) => d.k === k); if (d.length) add(disc(d, 0), B, 2.05 + k * 0.1); });
}
/// A glowing line for rounds: flows in the driving direction.
export function ribbon(lines, { lift = '.009', flow = 1, opacity = 1 } = {}) {
  const m = shade(new THREE.MeshBasicMaterial({ transparent: true, depthWrite: false, side: THREE.DoubleSide, forceSinglePass: true, opacity, fog: false, toneMapped: false }), (v) => SA + SV(lift)(v), (f) => f.replace('#include <color_fragment>', `float e = abs(vInfo.y); float run = fract(vInfo.z / max(26., uPx * 90000.) - uTime * .55); float arrow = smoothstep(.0, .5, run) * (1. - smoothstep(.5, .55, run)); diffuseColor.rgb = mix(vCol.rgb, vec3(1.), ${flow.toFixed(1)} * .55 * arrow * (1. - e)); diffuseColor.rgb = mix(diffuseColor.rgb, vCol.rgb * .35, smoothstep(.62, .8, e)); diffuseColor.a *= 1. - smoothstep(.93, 1., e);`), SH);
  const q = new THREE.Mesh(strip(lines), m); q.frustumCulled = false; q.renderOrder = 6; return q;
}

function buildings(W, scene) {
  const n = W.folk.length, C = 1000, chunks = new Map(), skip = new Set(); const at = new Float32Array(n * 2);
  for (let i = 0; i < n; i++) { let x = 0, z = 0; const a = W.ring_at[i], b = W.ring_at[i + 1]; for (let k = a; k < b; k++) { x += W.ring[k * 2]; z += W.ring[k * 2 + 1]; } at[i * 2] = x / (b - a); at[i * 2 + 1] = z / (b - a); if (b - a < 3) { skip.add(i); continue; } if (W.kind[i * 4 + 3] & 1 && W.marks.some((m) => Math.hypot(m.at[0] - at[i * 2], m.at[2] - at[i * 2 + 1]) < 70)) { skip.add(i); continue; } const key = `${Math.floor(at[i * 2] / C)},${Math.floor(at[i * 2 + 1] / C)}`; if (!chunks.has(key)) chunks.set(key, []); chunks.get(key).push(i); }
  const mat = shade(new THREE.MeshLambertMaterial({ vertexColors: true }), (v) => 'attribute vec4 aWall; attribute vec3 aPaint;\n' + v.replace('#include <begin_vertex>', '#include <begin_vertex>\nvWall = aWall; vPaint = aPaint; vUp = normal.y; vPos = position;'), (f) => f.replace('#include <color_fragment>', `#include <color_fragment>
    vec3 c = diffuseColor.rgb; float wall = step(vUp, .2); float hi = clamp(vWall.y / 14., 0., 1.);
    c = mix(c, vPaint, uPaint * step(.001, vPaint.r + vPaint.g + vPaint.b) * .92); c = mix(c, vec3(.7, .71, .73), uPaint * (1. - step(.001, vPaint.r + vPaint.g + vPaint.b)) * .75);
    c *= mix(1., mix(.72, 1.04, smoothstep(0., 1., hi)), wall);
    vec2 g = vec2(vWall.x / 3.1, vWall.y / 3.); vec2 q = fract(g); vec2 id = floor(g); float win = step(.24, q.x) * step(q.x, .76) * step(.3, q.y) * step(q.y, .8) * wall * step(.0, vWall.y) * step(id.y + .9, vWall.z);
    float see = smoothstep(.42, .14, max(fwidth(g.x), fwidth(g.y))); vec3 glass = mix(c * .55, vec3(.42, .48, .55), .5);
    float shop = step(3.5, vWall.z) * step(id.y, .5) * step(0., id.y); float close = smoothstep(.06, .015, max(fwidth(g.x), fwidth(g.y))); float tone = fract(sin(dot(id + floor(vWall.w * 997. + .5) * .113, vec2(39.3, 11.1))) * 9631.7);
    win = mix(win, step(.06, q.x) * step(q.x, .94) * step(.12, q.y) * step(q.y, .82) * wall, shop); float frame = step(.19, q.x) * step(q.x, .81) * step(.26, q.y) * step(q.y, .84) * wall * step(0., vWall.y) * step(id.y + .9, vWall.z) * (1. - shop) - win * (1. - shop); c = mix(c, vec3(.93, .935, .945), frame * close * .8); c *= 1. - .22 * close * win * 0. - .3 * close * wall * step(q.y, .025) * step(1., id.y); c = mix(c, c * vec3(.78, .8, .82), shop * close * .7);
    glass = mix(glass, mix(vec3(.2, .27, .33), vec3(.5, .6, .66), clamp(q.y * 1.1 - .2 + tone * .35, 0., 1.)), close); glass = mix(glass, vec3(.86, .87, .88), close * step(.72, tone) * step(1. - fract(tone * 9.) * .5, q.y / .8) * (1. - shop)); glass *= 1. - close * .45 * step(abs(q.x - .5), .012);
    diffuseColor.rgb = mix(c, mix(glass, vec3(.02, .03, .05), uNight), win * mix(.0, mix(.8, 1., close), see)); diffuseColor.rgb *= mix(vec3(1.), vec3(.125, .155, .22), uNight);
    float own = floor(vWall.w * 997. + .5); float rnd = fract(sin(dot(id + own * .377, vec2(12.9898, 78.233))) * 43758.5453); float share = uHour > 23.5 || uHour < 5.5 ? .06 : uHour > 21.5 ? .18 : .28; float lit = step(1. - share, rnd) * win * uNight;
    vec3 warm = mix(vec3(1., .66, .3), vec3(1., .86, .62), fract(rnd * 17.)); glow = warm * lit * mix(.0, mix(1.15, .62, close), see) * (.7 + .3 * q.y) + warm * wall * uNight * (1. - see) * share * (.25 + .5 * fract(own * .377)) * .85; glow += vPaint * uPaint * uNight * .32;`).replace('#include <emissivemap_fragment>', 'totalEmissiveRadiance += glow;').replace('void main() {', CUT + 'void main() { vec3 glow = vec3(0.); cut(vPos);'), 'varying vec4 vWall; varying vec3 vPaint, vPos; varying float vUp;\n');
  W.chunks = []; W.where = new Uint32Array(n * 3).fill(0xffffffff);
  for (const list of chunks.values()) {
    const pos = [], nr = [], cl = [], wl = []; const idx = []; const ci = W.chunks.length;
    const put = (x, y, z, a, b, c, r, w) => { pos.push(x, y, z); nr.push(a * 127, b * 127, c * 127); cl.push(r[0], r[1], r[2]); wl.push(...w); return pos.length / 3 - 1; };
    for (const i of list) {
      const a = W.ring_at[i], m = W.ring_at[i + 1] - a, [lo, top] = [W.form[i * 2], W.form[i * 2 + 1]], kind = W.kind[i * 4], roof = W.kind[i * 4 + 1], t = W.tint, g = ((i * 0.7548) % 1), lum = (t[i * 6] + t[i * 6 + 1] + t[i * 6 + 2]) / 3 / 255;
      // One family of cool grays. Houses a step darker on the roof, so that the streets of small houses keep their grain.
      const gray = (v) => [v - 2, v, v + 4].map((c) => Math.round(255 * Math.sqrt(lin(c)))), wall = gray(206 + g * 16 + (lum - 0.7) * 14), cap = gray(kind === 0 ? 192 + g * 20 : 224 + g * 14), P = (k) => [W.ring[(a + (k % m)) * 2], W.ring[(a + (k % m)) * 2 + 1]]; const start = pos.length / 3; let u = 0;
      const floors = Math.max(1, Math.round((top - lo) / 3)), seed = (i * 0.618) % 1;
      for (let k = 0; k < m; k++) { const p = P(k), q = P(k + 1), dx = q[0] - p[0], dz = q[1] - p[1], L = Math.hypot(dx, dz); if (L < 0.05) continue; const nx = dz / L, nz = -dx / L, h = top - lo; const v = [put(p[0], lo, p[1], nx, 0, nz, wall, [u, 0, floors, seed]), put(q[0], lo, q[1], nx, 0, nz, wall, [u + L, 0, floors, seed]), put(p[0], top, p[1], nx, 0, nz, wall, [u, h, floors, seed]), put(q[0], top, q[1], nx, 0, nz, wall, [u + L, h, floors, seed])]; idx.push(v[0], v[2], v[1], v[1], v[2], v[3]); u += L; }
      if (kind === 0 && m <= 8 && roof >= 1 && roof <= 4 || kind === 0 && m <= 6) {
        let best = 0, ax = 1, az = 0; for (let k = 0; k < m; k++) { const p = P(k), q = P(k + 1), L = Math.hypot(q[0] - p[0], q[1] - p[1]); if (L > best) { best = L; ax = (q[0] - p[0]) / L; az = (q[1] - p[1]) / L; } }
        let l0 = 1e9, l1 = -1e9, w0 = 1e9, w1 = -1e9; for (let k = 0; k < m; k++) { const p = P(k), s = p[0] * ax + p[1] * az, w = -p[0] * az + p[1] * ax; l0 = Math.min(l0, s); l1 = Math.max(l1, s); w0 = Math.min(w0, w); w1 = Math.max(w1, w); }
        const wd = Math.min(w1 - w0, l1 - l0), rise = Math.min(wd * 0.3, 3.2), inset = roof === 2 ? 0.02 : wd / 2, r0 = l0 + inset, r1 = Math.max(l1 - inset, r0), wm = (w0 + w1) / 2, ap = (p) => { const s = Math.min(Math.max(p[0] * ax + p[1] * az, r0), r1); return [s * ax - wm * az, s * az + wm * ax]; };
        for (let k = 0; k < m; k++) { const p = P(k), q = P(k + 1), x = ap(p), y = ap(q); const e1 = [q[0] - p[0], 0, q[1] - p[1]], e2 = [x[0] - p[0], rise, x[1] - p[1]]; let N = [e2[1] * e1[2] - e2[2] * e1[1], e2[2] * e1[0] - e2[0] * e1[2], e2[0] * e1[1] - e2[1] * e1[0]]; const L = Math.hypot(...N) || 1; N = N.map((q) => q / L); if (N[1] < 0) N = N.map((q) => -q); N[1] = Math.max(N[1], 0.25); const w = [0, 0, 0, 0], v = [put(p[0], top, p[1], ...N, cap, w), put(q[0], top, q[1], ...N, cap, w), put(x[0], top + rise, x[1], ...N, cap, w), put(y[0], top + rise, y[1], ...N, cap, w)]; idx.push(v[0], v[2], v[1], v[1], v[2], v[3]); }
      } else { const pts = Array.from({ length: m }, (_, k) => new THREE.Vector2(...P(k))), f = pos.length / 3; for (const p of pts) put(p.x, top, p.y, 0, 1, 0, cap, [0, 0, 0, 0]); for (const t of THREE.ShapeUtils.triangulateShape(pts, [])) idx.push(f + t[0], f + t[2], f + t[1]); }
      W.where[i * 3] = ci; W.where[i * 3 + 1] = start; W.where[i * 3 + 2] = pos.length / 3;
    }
    const g = new THREE.BufferGeometry(), cv = new Float32Array(cl.length); for (let k = 0; k < cl.length; k++) cv[k] = (cl[k] / 255) ** 2;
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.BufferAttribute(new Int8Array(nr), 3, true)); g.setAttribute('color', new THREE.BufferAttribute(cv, 3)); g.setAttribute('aWall', new THREE.Float32BufferAttribute(wl, 4)); g.setAttribute('aPaint', new THREE.BufferAttribute(new Uint8Array(pos.length), 3, true)); g.setIndex(idx);
    // Rings run either way round; make the walls face out by drawing both sides.
    const q = new THREE.Mesh(g, mat); mat.side = THREE.DoubleSide; q.castShadow = q.receiveShadow = true; q.renderOrder = 4; scene.add(q); W.chunks.push(q);
  }
  /// Colour every building by a number: pick(i) gives [r, g, b] 0-255 or null.
  W.paint = (pick) => { for (let i = 0; i < n; i++) { const c = W.where[i * 3]; if (c === 0xffffffff) continue; const a = W.chunks[c].geometry.attributes.aPaint.array, q = pick(i) ?? [0, 0, 0]; for (let k = W.where[i * 3 + 1]; k < W.where[i * 3 + 2]; k++) a.set(q, k * 3); } for (const c of W.chunks) c.geometry.attributes.aPaint.needsUpdate = true; };
}

async function landmarks(W, scene) {
  const mat = shade(new THREE.MeshLambertMaterial({ vertexColors: true, side: THREE.DoubleSide }), null, (f) => f.replace('#include <color_fragment>', '#include <color_fragment>\nfloat gr = dot(diffuseColor.rgb, vec3(.3, .55, .15)); diffuseColor.rgb = mix(diffuseColor.rgb, vec3(.97, .985, 1.02) * (gr * .62 + .27), .84) * mix(1., .34, uNight);').replace('#include <emissivemap_fragment>', 'totalEmissiveRadiance += diffuseColor.rgb * uNight * vec3(.62, .55, .44);'));
  await Promise.all(W.marks.map(async (l) => { const b = await (await fetch(`landmarks/${l.model}.bin`)).arrayBuffer(), [n, k] = new Uint32Array(b, 0, 2), g = new THREE.BufferGeometry(), nr = new Int8Array(b, 8 + n * 12, n * 4), c = new Uint8Array(b, 8 + n * 16, n * 4), cv = new Float32Array(n * 3), nn = new Int8Array(n * 3); for (let i = 0; i < n; i++) for (let j = 0; j < 3; j++) { cv[i * 3 + j] = (c[i * 4 + j] / 255) ** 2; nn[i * 3 + j] = nr[i * 4 + j]; }
    g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(b, 8, n * 3), 3)); g.setAttribute('normal', new THREE.BufferAttribute(nn, 3, true)); g.setAttribute('color', new THREE.BufferAttribute(cv, 3)); g.setIndex(new THREE.BufferAttribute(new Uint32Array(b, 8 + n * 20, k), 1));
    const m = new THREE.Mesh(g, mat); m.position.set(l.at[0], Math.max(l.at[1], W.h(l.at[0], l.at[2])), l.at[2]); m.castShadow = m.receiveShadow = true; m.renderOrder = 4; scene.add(m); }));
}

function trees(W, scene) {
  const blob = new THREE.IcosahedronGeometry(1, 1), p = blob.attributes.position; for (let i = 0; i < p.count; i++) { const f = 1 + 0.16 * Math.sin(p.getX(i) * 7 + p.getY(i) * 5) * Math.cos(p.getZ(i) * 6); p.setXYZ(i, p.getX(i) * f, p.getY(i) * f * 1.15 + 1.5, p.getZ(i) * f); } blob.computeVertexNormals();
  const mat = shade(new THREE.MeshLambertMaterial({ color: '#a3c48a' }), (v) => v.replace('#include <begin_vertex>', '#include <begin_vertex>\n float sw = sin(uTime * 1.3 + instanceMatrix[3].x * .13 + instanceMatrix[3].z * .1) * .035 * position.y; transformed.x += sw;'), (f) => f.replace('#include <color_fragment>', 'diffuseColor.rgb *= mix(vec3(1.), vec3(.09, .17, .17), uNight);'));
  const N = 7000, m = new THREE.InstancedMesh(blob, mat, N); m.castShadow = m.receiveShadow = true; m.frustumCulled = false; m.renderOrder = 4; scene.add(m); const n = W.tree.length / 3, M = new THREE.Matrix4(), c = new THREE.Color(); let last = [1e9, 1e9, 0];
  W.trees = (x, z, dist) => { const r = Math.min(Math.max(dist * 1.5, 260), 1700); m.visible = dist < 3200; if (!m.visible || Math.hypot(x - last[0], z - last[1]) < r * 0.12 && Math.abs(r - last[2]) < r * 0.2) return; last = [x, z, r]; let k = 0; const thin = dist > 1500 ? 3 : dist > 900 ? 2 : 1;
    for (let i = 0; i < n && k < N; i++) { if (i > 2172 && i % thin) continue; const a = W.tree[i * 3], b = W.tree[i * 3 + 2], dx = a - x, dz = b - z; if (dx * dx + dz * dz > r * r) continue; const s = (2 + ((i * 7919) % 100) / 100 * 2) * (thin > 1 ? 1.25 : 1); M.makeRotationY(i); M.scale({ x: s, y: s * 1.1, z: s }); M.setPosition(a, W.tree[i * 3 + 1], b); m.setMatrixAt(k, M); m.setColorAt(k, c.setHSL(0.27 + (i % 7) * 0.012, 0.42, 0.37 + (i % 5) * 0.035)); k++; } m.count = k; m.instanceMatrix.needsUpdate = true; if (m.instanceColor) m.instanceColor.needsUpdate = true; };
}

async function landfill(W, scene) {
  const [x, z] = W.mirash, y = W.h(x, z), g = new THREE.Group(), mat = new THREE.MeshLambertMaterial({ vertexColors: true, side: THREE.DoubleSide }); g.position.set(x - 190, y, z - 30);
  const pos = [], cl = [], ix = [], rings = [[330, -9], [290, -1], [262, 9], [225, 11], [212, 19], [170, 21], [158, 29], [100, 31], [0, 32]], S = 56, tone = [[150, 138, 112], [140, 126, 102], [150, 134, 110], [122, 112, 98], [138, 124, 104], [116, 108, 98], [132, 118, 100], [126, 116, 104], [120, 112, 102]];
  rings.forEach(([r, h], j) => { for (let i = 0; i <= S; i++) { const a = (i % S) / S * Math.PI * 2, w = 1 + 0.1 * Math.sin(a * 3 + 1) + 0.06 * Math.sin(a * 5 + j); pos.push(Math.cos(a) * r * w * 1.05, h + Math.sin((i % S) * 12.9 + j * 7) * 0.5 * (j > 1), Math.sin(a) * r * w * 0.8); cl.push(...tone[j].map((c) => lin(c + (Math.sin((i % S) * 91.7 + j * 13) * 3)))); } if (j) for (let i = 0; i < S; i++) { const a = (j - 1) * (S + 1) + i, b = j * (S + 1) + i; ix.push(a, b, a + 1, a + 1, b, b + 1); } });
  const q = new THREE.BufferGeometry(); q.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); q.setAttribute('color', new THREE.Float32BufferAttribute(cl, 3)); q.setIndex(ix); q.computeVertexNormals(); const m = new THREE.Mesh(q.toNonIndexed(), mat); m.geometry.computeVertexNormals(); m.castShadow = m.receiveShadow = true; g.add(m);
  const [bags, digger] = await Promise.all([model('bags'), model('digger')]), spots = Array.from({ length: 240 }, (_, i) => { const a = i * 2.4, r = 95 * Math.sqrt(i / 240); return new THREE.Matrix4().compose(new THREE.Vector3(Math.cos(a) * r, 31.3, Math.sin(a) * r * 0.8), new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), i), new THREE.Vector3().setScalar(1.5 + (i % 5) * 0.5)); });
  bags.traverse((o) => { if (o.isMesh) { const t = new THREE.InstancedMesh(o.geometry, o.material, spots.length); spots.forEach((s, i) => t.setMatrixAt(i, s)); g.add(t); } });
  W.diggers = [[40, 20, 1], [-45, -25, 4]].map(([a, b, r]) => { const d = digger.clone(); d.position.set(a, 31.6, b); d.rotation.y = r; d.scale.setScalar(1.6); d.traverse((o) => { o.castShadow = true; }); g.add(d); return d; }); scene.add(g);
  // The one road we had to assume, drawn so that nobody takes it for a mapped one.
  const p = []; const e = W.gate; for (let i = 0; i < e.length; i += 3) p.push(e[i], W.h(e[i], e[i + 2]) + 0.5, e[i + 2]); scene.add(Object.assign(ribbon([{ pts: p, half: 4, px: 1.3, col: [0.62, 0.52, 0.4] }], { flow: 0, lift: '.004' }), { renderOrder: 3 }));
}

export async function build(W, scene, step) {
  W.marks = await (await fetch('landmarks/list.json')).json();
  // Same rule as the server: nearest two-way main road at the edge, then a gentle arc to the landfill.
  let best = 1e9, g = null, gh = 0; for (let i = 0; i < W.road_wide.length; i++) { const k = W.road_info.subarray(i * 5, i * 5 + 5); if (!k[1] || !k[2] || k[0] < 4 || k[0] > 7) continue; for (const [n, at] of [[W.road_ends[i * 2], W.road_at[i]], [W.road_ends[i * 2 + 1], W.road_at[i + 1] - 1]]) { const d = Math.hypot(W.node[n * 2] - W.mirash[0], W.node[n * 2 + 1] - W.mirash[1]); if (d < best) { best = d; g = [W.node[n * 2], W.node[n * 2 + 1]]; gh = W.road_pts[at * 3 + 1]; } } }
  W.gate = []; const d = [W.mirash[0] - g[0], W.mirash[1] - g[1]], l = Math.hypot(...d); for (let k = 0; k <= 60; k++) { const t = k / 60, w = Math.sin(t * Math.PI) * 420; W.gate.push(g[0] + d[0] * t - d[1] / l * w, gh, g[1] + d[1] * t + d[0] / l * w); }
  ground(W, scene); step(0.2); await new Promise((r) => setTimeout(r)); roads(W, scene); step(0.45); await new Promise((r) => setTimeout(r)); buildings(W, scene); step(0.85); trees(W, scene); await Promise.all([landmarks(W, scene), landfill(W, scene)]); step(1);
}
