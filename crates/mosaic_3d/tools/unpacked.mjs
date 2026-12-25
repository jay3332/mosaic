// Unpacks models with meshoptimizer itself, to compare them with what `src/gltf/packed.rs` makes of the packed ones:
//
//   npm install meshoptimizer@1.3.0 gltfpack@1.3.0        (in any folder, and run this there)
//   npx gltfpack -cc -i model.glb -o folder/model.glb
//   node unpacked.mjs folder/*.glb                        makes folder/model.unpacked.glb
//   PACKED_MODELS=folder cargo test -p mosaic_3d --release --test gltf packed_models

import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const path = createRequire(process.cwd() + '/').resolve('meshoptimizer/decoder');
const { MeshoptDecoder: decoder } = await import(pathToFileURL(path));
await decoder.ready;

for (const file of process.argv.slice(2).filter(file => !file.endsWith('.unpacked.glb'))) {
  const bytes = readFileSync(file);
  const length = bytes.readUInt32LE(12);
  const json = JSON.parse(bytes.subarray(20, 20 + length));
  const data = bytes.subarray(20 + length + 8);

  const parts = [];
  let end = 0;
  for (const view of json.bufferViews ?? []) {
    const packed = view.extensions?.KHR_meshopt_compression ?? view.extensions?.EXT_meshopt_compression;
    const from = (packed ?? view).byteOffset ?? 0;
    let part = data.subarray(from, from + (packed ?? view).byteLength);
    if (packed) {
      const out = new Uint8Array(packed.count * packed.byteStride);
      decoder.decodeGltfBuffer(out, packed.count, packed.byteStride, part, packed.mode, packed.filter);
      part = out;
      delete view.extensions;
    }
    Object.assign(view, { buffer: 0, byteOffset: end, byteLength: part.length });
    parts.push(part, new Uint8Array(-part.length & 3));
    end += part.length + (-part.length & 3);
  }
  json.buffers = [{ byteLength: end }];
  const without = list => list?.filter(name => !name.endsWith('_meshopt_compression'));
  json.extensionsUsed = without(json.extensionsUsed);
  json.extensionsRequired = without(json.extensionsRequired);

  const text = Buffer.from(JSON.stringify(json));
  const padded = Buffer.concat([text, Buffer.alloc(-text.length & 3, ' ')]);
  const words = (...numbers) => Buffer.from(Uint32Array.from(numbers).buffer);
  writeFileSync(file.replace(/\.glb$/, '.unpacked.glb'), Buffer.concat([
    words(0x46546c67, 2, 28 + padded.length + end, padded.length, 0x4e4f534a), padded,
    words(end, 0x004e4942), ...parts,
  ]));
}
