// Turns PATENTA's landmark models into one light file each: colour and kind of surface in every vertex.
// node tools-landmarks.mjs <patenta/game>
import { NodeIO } from '@gltf-transform/core';
import { ALL_EXTENSIONS } from '@gltf-transform/extensions';
import fs from 'node:fs';
const [game] = process.argv.slice(2), out = 'web/landmarks/'; fs.mkdirSync(out, { recursive: true });
const io = new NodeIO().registerExtensions(ALL_EXTENSIONS);
const KIND = ['Plaster', 'Concrete', 'Stone', 'Brick', 'Tile', 'Metal'], alias = { Cladding: 5, Gold: 5, Glass: 7, Window: 7, Roof: 4 };
const list = JSON.parse(fs.readFileSync(`${game}/city/landmarks.json`)), names = {};
let bytes = 0, tris = 0;
for (const l of list) {
  const doc = await io.read(`${game}/landmarks/${l.model}.glb`), pos = [], nrm = [], col = [], idx = [], map = new Map();
  for (const node of doc.getRoot().listNodes()) { if (!node.getMesh()) continue; const M = node.getWorldMatrix();
    for (const p of node.getMesh().listPrimitives()) {
      const mat = p.getMaterial(), prefix = mat.getName().split('_')[0]; names[prefix] = (names[prefix] ?? 0) + 1;
      const kind = KIND.indexOf(prefix) >= 0 ? KIND.indexOf(prefix) : alias[prefix] ?? (mat.getRoughnessFactor() < 0.3 ? 7 : 6), c = mat.getBaseColorFactor().slice(0, 3).map((v) => Math.round(Math.sqrt(v) * 255));
      const P = p.getAttribute('POSITION').getArray(), N = p.getAttribute('NORMAL').getArray(), I = p.getIndices()?.getArray() ?? Uint32Array.from({ length: P.length / 3 }, (_, i) => i);
      for (const i of I) { const [x, y, z] = P.subarray(i * 3, i * 3 + 3), [a, b, d] = N.subarray(i * 3, i * 3 + 3);
        const q = [M[0] * x + M[4] * y + M[8] * z + M[12], M[1] * x + M[5] * y + M[9] * z + M[13], M[2] * x + M[6] * y + M[10] * z + M[14]], n = [M[0] * a + M[4] * b + M[8] * d, M[1] * a + M[5] * b + M[9] * d, M[2] * a + M[6] * b + M[10] * d].map((v) => Math.round(v * 127));
        const key = `${q.map((v) => Math.round(v * 500))}|${n}|${c}|${kind}`; let k = map.get(key); if (k === undefined) { k = pos.length / 3; map.set(key, k); pos.push(...q); nrm.push(...n, kind); col.push(...c, 255); } idx.push(k); }
    } }
  const head = Uint32Array.of(pos.length / 3, idx.length), b = Buffer.concat([head, Float32Array.from(pos), Int8Array.from(nrm), Uint8Array.from(col), Uint32Array.from(idx)].map((a) => Buffer.from(a.buffer)));
  fs.writeFileSync(`${out}${l.model}.bin`, b); bytes += b.length; tris += idx.length / 3;
}
fs.writeFileSync(`${out}list.json`, JSON.stringify(list)); console.log(list.length, 'landmarks', (bytes / 1048576).toFixed(1), 'MB', tris, 'triangles', JSON.stringify(names));
