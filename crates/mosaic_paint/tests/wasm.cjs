// Runs a test program built for wasm32-unknown-unknown in Node:
//
//   CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node $PWD/tests/wasm.cjs" RUSTFLAGS="-C target-feature=+simd128" \
//     cargo test --target wasm32-unknown-unknown --all-features
//
// Programs for this target can't print. The first failing test ends the program, and is named in the stack trace.
const fs = require('fs');
const path = require('path');

const file = process.argv[2];
const compiled = new WebAssembly.Module(fs.readFileSync(file));
const imports = WebAssembly.Module.imports(compiled);
if (imports.length > 0) {
  console.error('needs imports', imports);
  process.exit(1);
}
const program = new WebAssembly.Instance(compiled).exports;
const start = Date.now();
try {
  const status = program.main(0, 0);
  const text = status === 0 ? 'passed' : `failed with status ${status}`;
  console.log(`${path.basename(file)}: ${text} in ${Date.now() - start} ms`);
  process.exitCode = status;
} catch (error) {
  console.error(error);
  process.exitCode = 1;
}
