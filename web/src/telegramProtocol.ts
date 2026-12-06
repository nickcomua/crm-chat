// Messages between the page (telegramWasm.ts) and the worker that runs the
// Rust Telegram client (telegramWorker.ts).

/** One desktop-shell command. `args` is a JSON object string. */
export type Request = { id: number; command: string; args: string }

/** The command's result, or what it rejected with. */
export type Reply =
  | { id: number; ok: true; value: unknown }
  | { id: number; ok: false; error: unknown }
