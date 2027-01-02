// Runs one check. The page starts a new worker for each, so a check can be stopped
// at any time and leaves nothing behind for the next one.
"use strict";

// The numbers of the inputs and checks in src/lib.rs.
const INPUTS = ["pack", "certificate", "claim", "query", "k", "root", "signature", "key"];
const CHECKS = ["pack", "certificate", "result"];

onmessage = async ({ data: { wasm, check, inputs } }) => {
  const given = Object.entries(inputs).map(([name, bytes]) => [INPUTS.indexOf(name), bytes]);
  try {
    const { instance } = await WebAssembly.instantiate(wasm, {});
    const checker = instance.exports;
    while (given.length > 0) {
      const [number, bytes] = given.pop();
      const start = checker.input(number, bytes.length) >>> 0;
      new Uint8Array(checker.memory.buffer, start, bytes.length).set(bytes);
    }
    const length = checker.check(CHECKS.indexOf(check));
    const report = new Uint8Array(checker.memory.buffer, checker.report() >>> 0, length);
    postMessage({ report: JSON.parse(new TextDecoder().decode(report)) });
  } catch {
    // The checker ran out of memory or stopped on a file it cannot handle.
    postMessage({ unfinished: true });
  }
};
