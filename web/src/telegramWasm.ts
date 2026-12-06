// Browser host for the Rust Telegram client (crates/telegram-web).
//
// The client is `crm_chat_telegram::Client`, the desktop shell's code, built
// for wasm32-unknown-emscripten with TDLib linked into the same module. It
// exposes the desktop's Tauri commands as `invoke(command, argsJson)`, so
// telegram.ts sends the same commands to either shell.
//
// This file does only what Rust cannot do for itself in a page: load the
// module, keep TDLib's database in IndexedDB, and save it with TDLib paused.

export const WASM_JS = '/tdlib/crm-chat-telegram-web.js'

// After a command, wait for TDLib to finish writing before saving.
const SAVE_DELAY_MS = 1_500
// TDLib also writes on its own (updates, caches). Save at least this often.
const SAVE_INTERVAL_MS = 30_000

type SyncFs = {
  mkdir: (path: string) => void
  mount: (
    filesystem: unknown,
    options: Record<string, unknown>,
    path: string,
  ) => void
  syncfs: (populate: boolean, callback: (error: unknown) => void) => void
}

type WebModule = {
  FS: SyncFs
  // Emscripten 6 exports its IndexedDB filesystem by name (EXPORTED_RUNTIME_METHODS).
  IDBFS: unknown
  invoke: (command: string, args: string) => Promise<unknown>
  set_receive_paused: (paused: boolean) => void
  database_root: () => string
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null

const isSyncFs = (value: unknown): value is SyncFs =>
  isRecord(value) &&
  typeof value['mkdir'] === 'function' &&
  typeof value['mount'] === 'function' &&
  typeof value['syncfs'] === 'function'

const isModule = (value: unknown): value is WebModule =>
  isRecord(value) &&
  isSyncFs(value['FS']) &&
  isRecord(value['IDBFS']) &&
  typeof value['invoke'] === 'function' &&
  typeof value['set_receive_paused'] === 'function' &&
  typeof value['database_root'] === 'function'

const isFactory = (
  value: unknown,
): value is (options: Record<string, unknown>) => Promise<unknown> =>
  typeof value === 'function'

const syncfs = (fs: SyncFs, populate: boolean): Promise<void> =>
  new Promise((resolve, reject) => {
    fs.syncfs(populate, error => {
      if (error) {
        reject(error instanceof Error ? error : new Error(String(error)))
      } else {
        resolve()
      }
    })
  })

const load = async (): Promise<WebModule> => {
  const imported: unknown = await import(/* @vite-ignore */ WASM_JS).catch(
    () => undefined,
  )
  const factory = isRecord(imported) ? imported['default'] : undefined
  if (!isFactory(factory)) {
    throw new Error('could not load TDLib')
  }
  const created = await factory({
    locateFile: (path: string) => `/tdlib/${path}`,
  })
  if (!isModule(created)) {
    throw new Error('could not load TDLib')
  }
  const root = created.database_root()
  created.FS.mkdir(root)
  created.FS.mount(created.IDBFS, {}, root)
  // Load before the first command: Rust opens TDLib on the first invoke.
  await syncfs(created.FS, true)
  return created
}

let module: Promise<WebModule> | undefined
let saving: Promise<void> | undefined
let saveTimer: ReturnType<typeof setTimeout> | undefined

const moduleReady = (): Promise<WebModule> => {
  if (module === undefined) {
    module = load()
    module.then(
      () => {
        setInterval(saveLogged, SAVE_INTERVAL_MS)
        addEventListener('pagehide', saveLogged)
      },
      () => {
        module = undefined
      },
    )
  }
  return module
}

/** Copies TDLib's files into IndexedDB. TDLib is paused during the copy. */
export const save = async (): Promise<void> => {
  if (module === undefined) {
    return
  }
  if (saving !== undefined) {
    return saving
  }
  const loaded = await module
  saving = (async () => {
    loaded.set_receive_paused(true)
    try {
      await syncfs(loaded.FS, false)
      // A completed save, for tests that reload the page after one.
      const root = document.documentElement
      root.dataset['tdlibSaves'] = String(
        Number(root.dataset['tdlibSaves'] ?? 0) + 1,
      )
    } finally {
      loaded.set_receive_paused(false)
      saving = undefined
    }
  })()
  return saving
}

const saveLogged = (): void => {
  save().catch((error: unknown) => {
    console.error('tdlib save failed', error)
  })
}

const saveSoon = (): void => {
  if (saveTimer !== undefined) {
    clearTimeout(saveTimer)
  }
  saveTimer = setTimeout(() => {
    saveTimer = undefined
    saveLogged()
  }, SAVE_DELAY_MS)
}

/** One desktop-shell command, run by the Rust client in this page. */
export const wasmInvoke = async (
  command: string,
  args: Record<string, unknown> = {},
): Promise<unknown> => {
  const loaded = await moduleReady()
  try {
    return await loaded.invoke(command, JSON.stringify(args))
  } finally {
    saveSoon()
  }
}
