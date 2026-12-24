// Compares the texts of numbers with those of JavaScript, which are the same. Reads lines with the bits of a number and its text.
import { readFileSync } from 'node:fs';
let n = 0, bad = 0;
const bits = new DataView(new ArrayBuffer(8));
for (const line of readFileSync(0, 'utf8').trim().split('\n')) {
  const [hex, text] = line.trim().split(' ');
  if (!/^[0-9a-f]{16}$/.test(hex)) continue;
  bits.setBigUint64(0, BigInt('0x' + hex));
  n++;
  if (String(bits.getFloat64(0)) !== text && ++bad < 5) console.log(hex, String(bits.getFloat64(0)), text);
}
console.log(n, 'numbers,', bad, 'differ');
process.exitCode = bad || !n ? 1 : 0;
