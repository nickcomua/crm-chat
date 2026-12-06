// Linked into the module with --pre-js (flake.nix). Runs inside the module's
// scope, so wasm-bindgen's import `crmRunSuspendable` (crates/telegram/src/rt.rs)
// resolves here.
//
// `crm_run_suspendable` is a JSPI export: it returns a Promise and may suspend
// on the Origin Private File System. Every suspended stack shares Emscripten's
// one shadow stack in linear memory, so two tasks must never be suspended at
// once. Tasks therefore run strictly one after another.
var crmSuspendableTail = Promise.resolve();
var crmRunSuspendable = (task) => {
  var run = crmSuspendableTail.then(() => wasmExports['crm_run_suspendable'](task));
  crmSuspendableTail = run.catch(() => {});
  return run;
};
