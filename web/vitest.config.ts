import { defineConfig } from 'vitest/config'

import { appleEmoji } from './vite.config.ts'

export default defineConfig({
  plugins: [appleEmoji()],
  define: { __CRM_CHAT_BUILD__: JSON.stringify('test') },
  test: {
    // These draw the whole page; on a busy machine that takes longer than the
    // usual 5 s.
    testTimeout: 20_000,
    include: ['src/**/*.{test,spec}.ts'],
    environment: 'happy-dom',
  },
})
