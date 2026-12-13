import { defineConfig } from 'vitest/config'

import { appleEmoji } from './vite.config.ts'

export default defineConfig({
  plugins: [appleEmoji()],
  define: { __CRM_CHAT_BUILD__: JSON.stringify('test') },
  test: {
    include: ['src/**/*.{test,spec}.ts'],
    environment: 'happy-dom',
  },
})
