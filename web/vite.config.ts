import { spawnSync } from 'node:child_process'
import {
  copyFileSync,
  createReadStream,
  mkdirSync,
  readFileSync,
  readdirSync,
} from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { defineConfig, type Plugin } from 'vite'

import tailwindcss from '@tailwindcss/vite'

// Only `nix build .#website` copies the Telegram client (crates/telegram-web,
// Rust with TDLib linked in) into public/tdlib. The dev shell exports
// CRM_CHAT_TELEGRAM_WEB so the dev server can serve the same files.
const tdlibFiles: Record<string, string> = {
  '/tdlib/crm-chat-telegram-web.js': 'text/javascript',
  '/tdlib/crm_chat_telegram_web.wasm': 'application/wasm',
}

const devTdlibPlugin = (): Plugin => ({
  name: 'dev-tdlib',
  configureServer(server) {
    const root = process.env.CRM_CHAT_TELEGRAM_WEB
    if (root === undefined) {
      server.config.logger.warn(
        'CRM_CHAT_TELEGRAM_WEB is unset (on aarch64 use `nix develop .#web`); Telegram login will fail',
      )
      return
    }
    server.middlewares.use((request, response, next) => {
      const path = request.url?.split('?')[0] ?? ''
      const type = tdlibFiles[path]
      if (type === undefined) {
        next()
        return
      }
      response.setHeader('Content-Type', type)
      createReadStream(join(root, basename(path)))
        .on('error', () => {
          response.statusCode = 404
          response.end()
        })
        .pipe(response)
    })
  },
})

// The dev server serves the push service worker (src/pushWorker.ts) from
// /src/, where its scopes (/push/<account>/) would lie outside it; a build
// writes it to the root (push-sw.js, see `worker` below). The media worker
// (src/mediaWorker.ts) is served so too: its scope is the site.
const devPushWorkerPlugin = (): Plugin => ({
  name: 'dev-push-worker',
  configureServer(server) {
    server.middlewares.use((request, response, next) => {
      if (
        request.url?.includes('/src/pushWorker.ts') === true ||
        request.url?.includes('/src/mediaWorker.ts') === true
      ) {
        response.setHeader('Service-Worker-Allowed', '/')
      }
      next()
    })
  },
})

// Emoji are drawn as Apple's images, as Telegram's apps draw them (its web
// app copies the same set from emoji-data-ios). The images come from the
// emoji-datasource-apple package; Apple's artwork is not licensed for this,
// which the project accepts, as Telegram does. `virtual:apple-emoji` lists
// the images there are (names are code points, as src/emoji.ts makes
// them); a build writes them to emoji/ as WebP (with cwebp, from libwebp,
// when it is on PATH), and the dev server serves them from the package.
const EMOJI_IMAGES = 'node_modules/emoji-datasource-apple/img/apple/64'
const EMOJI_DATA = 'node_modules/emoji-datasource-apple/emoji.json'
const EMOJI_MODULE = 'virtual:apple-emoji'

// The emoji panel's sections, as Telegram groups Unicode's categories.
const EMOJI_GROUPS: ReadonlyArray<readonly [string, ReadonlyArray<string>]> = [
  ['Smileys & People', ['Smileys & Emotion', 'People & Body']],
  ['Animals & Nature', ['Animals & Nature']],
  ['Food & Drink', ['Food & Drink']],
  ['Activity', ['Activities']],
  ['Travel & Places', ['Travel & Places']],
  ['Objects', ['Objects']],
  ['Symbols', ['Symbols']],
  ['Flags', ['Flags']],
]

type EmojiData = {
  readonly unified: string
  readonly category: string
  readonly sort_order: number
  readonly has_img_apple: boolean
  readonly name: string | null
  readonly short_names: ReadonlyArray<string>
}

const charactersOf = (unified: string): string =>
  String.fromCodePoint(...unified.split('-').map(point => parseInt(point, 16)))

/** What each emoji is called, for `:word`: the emoji, then its names. */
const emojiWords = (root: string): Array<string> => {
  const all: ReadonlyArray<EmojiData> = JSON.parse(
    readFileSync(join(root, EMOJI_DATA), 'utf8'),
  )
  return all
    .filter(emoji => emoji.has_img_apple)
    .sort((a, b) => a.sort_order - b.sort_order)
    .map(({ unified, name, short_names }) =>
      [
        charactersOf(unified),
        ...short_names,
        ...(name ?? '').toLowerCase().split(/[^a-z0-9]+/),
      ]
        .filter(word => word !== '')
        .join(' '),
    )
}

/** Each panel section's emoji, in Unicode's order, space separated. */
const emojiCategories = (root: string): Array<readonly [string, string]> => {
  const all: ReadonlyArray<EmojiData> = JSON.parse(
    readFileSync(join(root, EMOJI_DATA), 'utf8'),
  )
  return EMOJI_GROUPS.map(([name, categories]) => [
    name,
    all
      .filter(
        emoji => emoji.has_img_apple && categories.includes(emoji.category),
      )
      .sort(
        (a, b) =>
          categories.indexOf(a.category) - categories.indexOf(b.category) ||
          a.sort_order - b.sort_order,
      )
      .map(emoji => charactersOf(emoji.unified))
      .join(' '),
  ])
}

const emojiNames = (root: string): Array<string> =>
  readdirSync(join(root, EMOJI_IMAGES))
    .filter(file => file.endsWith('.png'))
    .map(file => file.slice(0, -'.png'.length))

export const appleEmoji = (): Plugin => {
  let root = process.cwd()
  let outDir = 'dist'
  return {
    name: 'apple-emoji',
    configResolved(config) {
      root = config.root
      outDir = resolve(config.root, config.build.outDir)
    },
    resolveId: id => (id === EMOJI_MODULE ? `\0${EMOJI_MODULE}` : undefined),
    load: id =>
      id === `\0${EMOJI_MODULE}`
        ? `export default ${JSON.stringify(emojiNames(root).join(' '))}\nexport const categories = ${JSON.stringify(emojiCategories(root))}\nexport const words = ${JSON.stringify(emojiWords(root))}`
        : undefined,
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const name = /\/emoji\/([0-9a-f-]+)\.webp$/.exec(
          request.url?.split('?')[0] ?? '',
        )?.[1]
        if (name === undefined) {
          next()
          return
        }
        // The PNG itself: browsers go by an image's bytes, not its name.
        response.setHeader('Content-Type', 'image/png')
        createReadStream(join(root, EMOJI_IMAGES, `${name}.png`))
          .on('error', () => {
            response.statusCode = 404
            response.end()
          })
          .pipe(response)
      })
    },
    writeBundle() {
      const target = join(outDir, 'emoji')
      mkdirSync(target, { recursive: true })
      const webp =
        spawnSync('cwebp', ['-version'], { stdio: 'ignore' }).status === 0
      for (const name of emojiNames(root)) {
        const from = join(root, EMOJI_IMAGES, `${name}.png`)
        const to = join(target, `${name}.webp`)
        if (
          !webp ||
          spawnSync('cwebp', ['-quiet', '-q', '90', from, '-o', to]).status !==
            0
        ) {
          copyFileSync(from, to)
        }
      }
    },
  }
}

// `CRM_CHAT_DEVTOOLS=1 vite`: Effect UI's inspector overlay, and its MCP server
// at http://127.0.0.1:4774/mcp, which reads the app's state and sends it
// messages without a browser driver (web/README.md). A number above 1 is the
// server's port instead. Off by default: it has no token, and the state holds
// the open account's chats.
async function devTools() {
  const port = Number(process.env.CRM_CHAT_DEVTOOLS ?? 0)
  if (!(port >= 1)) {
    return []
  }
  const { DevToolsVite } = await import('@effect/ui-devtools/node')
  const address = `127.0.0.1:${port > 1 ? port : 4774}`
  const allow: Plugin = {
    name: 'devtools-csp',
    // index.html lets the page connect only to what the app needs.
    transformIndexHtml: html =>
      html.replace(
        "connect-src 'self'",
        `connect-src 'self' ws://${address} http://${address}`,
      ),
  }
  return [
    allow,
    DevToolsVite.plugin({ dispatch: true, ...(port > 1 ? { port } : {}) }),
  ]
}

// `CRM_CHAT_INSPECTOR=1 vite build`: the page with Effect UI's inspector in it
// (src/entry.inspect.ts), for the tests and the debuggable Android builds. Any
// other build refuses the package, so no release can carry it.
const inspector = (): Plugin => {
  const wanted = process.env.CRM_CHAT_INSPECTOR === '1'
  const entry = './src/entry.ts'
  return {
    name: 'inspector',
    apply: 'build',
    enforce: 'pre',
    resolveId(id) {
      if (!wanted && id.startsWith('@effect/ui-devtools')) {
        this.error('the inspector is only for CRM_CHAT_INSPECTOR=1 builds')
      }
    },
    transformIndexHtml: {
      order: 'pre',
      handler(html) {
        if (!wanted) return html
        if (!html.includes(entry)) throw new Error(`index.html has no ${entry}`)
        return html.replace(entry, './src/entry.inspect.ts')
      },
    },
  }
}

export default defineConfig(async () => ({
  // `nix build .#website-pages` sets CRM_CHAT_BASE to the GitHub Pages path
  // (/crm-chat/). The desktop shell, `vite dev` and `vite preview` serve the
  // site at the root.
  base: process.env.CRM_CHAT_BASE ?? '/',
  // What the menu says this build is when nothing stamped it at run time
  // (web/src/build.ts; the Nix builds do); `vite dev` is a development build.
  define: {
    __CRM_CHAT_BUILD__: JSON.stringify(process.env.CRM_CHAT_BUILD ?? 'dev'),
  },
  plugins: [
    devTdlibPlugin(),
    devPushWorkerPlugin(),
    appleEmoji(),
    inspector(),
    tailwindcss(),
    ...(await devTools()),
  ],
  optimizeDeps: {
    entries: ['src/entry.ts'],
  },
  build: {
    rollupOptions: {
      input: 'index.html',
    },
  },
  // The Telegram worker (src/telegramWorker.ts) is a module worker: it
  // imports the wasm client's ES module at run time.
  worker: {
    format: 'es',
    rolldownOptions: {
      output: {
        // The push service worker (src/pushWorker.ts) keeps one address at
        // the site's root: its registrations' scopes, push/<account>/, must
        // lie under it, and a new build updates the same registrations.
        entryFileNames: chunk =>
          chunk.name === 'pushWorker'
            ? 'push-sw.js'
            : // The media worker (src/mediaWorker.ts) serves the page itself.
              chunk.name === 'mediaWorker'
              ? 'media-sw.js'
              : 'assets/[name]-[hash].js',
      },
    },
  },
}))
