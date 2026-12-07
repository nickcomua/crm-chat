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

// TDLib's sockets are WebSockets (the WasmFS sockets library opens them with
// globalThis.WebSocket). Nothing tells the Rust receive loop when one has
// data, so each is given a listener that wakes it: the loop then drains TDLib
// as soon as Telegram answers instead of at its next timeout.
if (typeof globalThis.WebSocket === 'function' && !globalThis.WebSocket.crmWakes) {
  var CrmPlainWebSocket = globalThis.WebSocket;
  // The wake runs as a task of its own, after every listener of the event:
  // this listener is added before the sockets library's own, which is the
  // one that queues the received data, and the loop woken in between (the
  // browser runs microtasks between listeners) would find nothing to read.
  var crmWakeScheduled = false;
  var crmWake = () => {
    if (crmWakeScheduled) {
      return;
    }
    crmWakeScheduled = true;
    setTimeout(() => {
      crmWakeScheduled = false;
      var wake = Module['socket_activity'];
      if (typeof wake === 'function') {
        wake();
      }
    }, 0);
  };
  class CrmWakingWebSocket extends CrmPlainWebSocket {
    constructor(url, protocols) {
      super(url, protocols);
      for (var type of ['open', 'message', 'close', 'error']) {
        this.addEventListener(type, crmWake);
      }
    }
  }
  CrmWakingWebSocket.crmWakes = true;
  globalThis.WebSocket = CrmWakingWebSocket;
}
