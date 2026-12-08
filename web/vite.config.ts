import { createReadStream } from 'node:fs'
import { basename, join } from 'node:path'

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
        'CRM_CHAT_TELEGRAM_WEB is unset; Telegram login will fail',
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

export default defineConfig({
  // `nix build .#website-pages` sets CRM_CHAT_BASE to the GitHub Pages path
  // (/crm-chat/). The desktop shell, `vite dev` and `vite preview` serve the
  // site at the root.
  base: process.env.CRM_CHAT_BASE ?? '/',
  plugins: [devTdlibPlugin(), tailwindcss()],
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
  },
})
