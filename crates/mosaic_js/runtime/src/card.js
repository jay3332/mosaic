// Kernels with `impl gpu` on the graphics card, for works that run in workers, with WebGPU. README.md, "Workers", says when that is worth it.
import { CUT_ALL, cutting } from './apart.js';
import { share } from './value.js';

/**
 * What a worker knows about the gpu. `_isOn`: the work may use it, `_off`: there is none, or it was lost. `_n`: how many calls of `over` there were that can go
 * there, `_made`: what was decided for each: its list, or 0: the processor does it. `_items`: how many items these lists have. `_after`: how many loops others
 * have done, see `cutting`: what stands before one of them must be done as it was then. `_ask`: why the work was left. `_device`: the open card, `_held`: the
 * lists that it has, with their buffers, and `_bytes`: how much that is.
 */
export const gpu = {
  _isOn: false, _off: false, _n: 0, _made: [], _items: 0, _after: 0, _ask: undefined, _device: undefined, _held: new Map, _bytes: 0,
};
/** Whether to ask `onCard` for so many items. A page never does. */
export const mayCard = count => gpu._isOn && count > (CUT_ALL ? 0 : 999);
/**
 * The list of what `one(i)` gives for each item. `args` are the lists and the values of the kernel. The first items are done here, to see how long they take.
 * If the card is worth it for the others, the work is left, and runs once more when the card has the list, as for `inPieces`. It gets the very same list
 * then: nobody owns it, so whoever changes it makes a copy.
 */
export const onCard = (kernel, args, count, one) => {
  const n = gpu._n++, made = [], start = performance.now();
  if (gpu._made[n]) return gpu._made[n];
  let i = 0;
  if (n === gpu._made.length) {
    if (cutting._n >= gpu._after && gpu._items + count < 3e7) {
      let each = kernel._each;
      for (let step = 64; !CUT_ALL && !kernel._each && i < count && performance.now() - start < 4; step *= 2) {
        const from = i, before = performance.now();
        for (const end = Math.min(i + step, count); i < end; i++) made.push(one(i));
        // Those before are slower, because the browser has just begun to translate the code.
        each = (performance.now() - before) / (i - from);
      }
      kernel._each = each ||= 1e-6;
      // What it takes to open the card, to send the lists and bring one back, and to do everything before this again.
      const price = (gpu._device ? 3 : 150) + count * (kernel._price ?? 1e-4) + performance.now() - cutting._start;
      if (CUT_ALL ? kernel._price !== Infinity : (count - i) * each > price) {
        args.forEach(share);
        gpu._ask = [kernel, args, count];
        throw gpu;
      }
    }
    gpu._made.push(0);
  }
  for (; i < count; i++) made.push(one(i));
  if (n === gpu._made.length - 1) kernel._each = Math.min(kernel._each ?? 1, (performance.now() - start) / count);
  return made;
};
/** Before a work, whose first loops may have been done by others. */
export const beginCard = said => {
  gpu._held.forEach(buffer => buffer.destroy());
  gpu._held.clear();
  Object.assign(gpu, { _isOn: !gpu._off && !!navigator.gpu, _made: [], _items: 0, _bytes: 0, _after: said.length });
};
/** Does what a work was left for. Where that fails, the processor does it. */
export const askCard = async () => {
  const [kernel, args, count] = gpu._ask;
  let list = 0;
  gpu._ask = undefined;
  try {
    gpu._device ||= await openCard();
    const start = performance.now();
    list = await computeOnCard(gpu._device, kernel, args, count);
    kernel._price = (performance.now() - start) / count;
  } catch {
    kernel._price = Infinity;
    if (!gpu._device) gpu._off = true;
    gpu._isOn = !gpu._off;
  }
  if (list) gpu._items += count;
  gpu._made.push(list);
};
export const openCard = async () => {
  const adapter = await navigator.gpu.requestAdapter();
  // One that is only software is slower than the code of the page.
  if (!CUT_ALL && (adapter.isFallbackAdapter || adapter.info?.isFallbackAdapter || adapter.info?.architecture === 'swiftshader')) throw 0;
  const { maxBufferSize, maxStorageBufferBindingSize } = adapter.limits;
  const device = await adapter.requestDevice({ requiredLimits: { maxBufferSize, maxStorageBufferBindingSize } });
  device.lost.then(() => { gpu._off = true });
  return device;
};
/** A buffer with a list, which the card may have already. `[words, put]`: how many words an item has, and what writes them. */
export const listOnCard = (device, list, [words, put], used) => {
  let buffer = gpu._held.get(list);
  if (!buffer) {
    buffer = device.createBuffer({ size: 4 * words * list.length || 4, usage: 128, mappedAtCreation: true });
    const all = buffer.getMappedRange(), floats = new Float32Array(all), whole = new Uint32Array(all);
    for (let i = 0, at = 0; i < list.length; i++, at += words) put(list[i], floats, whole, at);
    buffer.unmap();
    holdBuffer(list, buffer, used);
  }
  used.add(buffer);
  return buffer;
};
/** Keeps a buffer until the work is over, or until there are more than 256 MB. */
export const holdBuffer = (list, buffer, used) => {
  gpu._bytes += buffer.size;
  if (gpu._bytes > 2 ** 28) for (const [other, old] of gpu._held) if (!used.has(old)) {
    gpu._held.delete(other);
    gpu._bytes -= old.size;
    old.destroy();
  }
  gpu._held.set(list, buffer);
};
/**
 * The list that a kernel gives, or 0 if an item stops: the processor finds out which and why. `_text` is WGSL. `_args` has for each parameter a list for
 * `listOnCard`, with `true` behind it if every item can read all of it, or a function that writes the words of a value. `_words` is how many a result has,
 * and `_take` makes a value of them. The numbers and bindings are those of `mosaic_shader::Kernel`.
 */
export const computeOnCard = async (device, kernel, args, count) => {
  // Numbers of `GPUBufferUsage`: 1 to read here, 4 and 8 to copy from and to, 64 for the same for all, 128 for lists.
  const make = (size, usage) => { const buffer = device.createBuffer({ size, usage }); own.push(buffer); return buffer };
  const own = [], used = new Set, size = 4 * kernel._words * count, same = new ArrayBuffer(256), lists = [];
  const floats = new Float32Array(same), whole = new Uint32Array(same);
  let next = 4, out;
  device.pushErrorScope('out-of-memory');
  device.pushErrorScope('validation');
  const check = async () => { const all = [await device.popErrorScope(), await device.popErrorScope()]; if (all[0] || all[1]) throw 0 };
  let isOpen = true;
  try {
    kernel._args.forEach((of, i) => {
      if (typeof of === 'function') return next = of(args[i], floats, whole, next);
      if (of[2]) whole[next++] = args[i].length;
      lists.push(listOnCard(device, args[i], of, used));
    });
    const least = make(4, 128 | 8 | 4), numbers = make(256, 64 | 8), here = make(size + 4, 1 | 8);
    out = device.createBuffer({ size, usage: 128 | 4 });
    if (!kernel._pipe) {
      const entries = ['uniform', 'storage', 'storage', ...lists.map(() => 'read-only-storage')].map((type, binding) => ({ binding, visibility: 4, buffer: { type } }));
      // Not the layout of the text, where lists are missing that it doesn't read.
      const layout = kernel._layout = device.createBindGroupLayout({ entries });
      kernel._pipe = await device.createComputePipelineAsync({
        layout: device.createPipelineLayout({ bindGroupLayouts: [layout] }),
        compute: { module: device.createShaderModule({ code: kernel._text }), entryPoint: 'mo_main' },
      });
    }
    const entries = [numbers, least, out, ...lists].map((buffer, binding) => ({ binding, resource: { buffer } }));
    const group = device.createBindGroup({ layout: kernel._layout, entries });
    device.queue.writeBuffer(least, 0, Uint32Array.of(-1));
    // In parts of about 8 ms, because the card paints the screen too. The first one would take the processor 100 ms at most.
    for (let first = 0, items = Math.min(65536, 100 / kernel._each); first < count;) {
      const some = Math.min(Math.max(Math.ceil(items / 64) * 64, 64), count - first), start = performance.now(), encoder = device.createCommandEncoder();
      whole[0] = first, whole[1] = some;
      device.queue.writeBuffer(numbers, 0, same);
      const pass = encoder.beginComputePass();
      pass.setPipeline(kernel._pipe), pass.setBindGroup(0, group), pass.dispatchWorkgroups(Math.ceil(some / 64)), pass.end();
      device.queue.submit([encoder.finish()]);
      await device.queue.onSubmittedWorkDone();
      first += some;
      items = Math.min(some * Math.min(8 / (performance.now() - start), 8), 4194240);
    }
    const encoder = device.createCommandEncoder();
    encoder.copyBufferToBuffer(out, 0, here, 0, size), encoder.copyBufferToBuffer(least, 0, here, size, 4);
    device.queue.submit([encoder.finish()]);
    isOpen = false;
    await check();
    await here.mapAsync(1);
    const all = here.getMappedRange(), found = new Float32Array(all), words = new Uint32Array(all), signed = new Int32Array(all), list = [];
    if (words.at(-1) !== 0xffffffff) return out.destroy(), 0;
    for (let i = 0, at = 0; i < count; i++, at += kernel._words) list.push(kernel._take(found, words, signed, at));
    holdBuffer(list, out, used);
    return list;
  } catch (e) {
    out?.destroy();
    if (isOpen) await check().catch(() => {});
    throw e;
  } finally {
    own.forEach(buffer => buffer.destroy());
  }
};
