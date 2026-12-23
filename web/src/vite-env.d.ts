/// <reference types="vite/client" />

/** The Apple emoji images the build has, space separated (vite.config.ts). */
declare module 'virtual:apple-emoji' {
  const names: string
  export default names
  /** The emoji panel's sections: a name, and its emoji space separated. */
  export const categories: ReadonlyArray<readonly [string, string]>
  /** Each emoji and its names, space separated, the emoji first. */
  export const words: ReadonlyArray<string>
}

/** What this build is when nothing stamped it (web/src/build.ts). */
declare const __CRM_CHAT_BUILD__: string
