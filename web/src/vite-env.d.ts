/// <reference types="vite/client" />

/** The Apple emoji images the build has, space separated (vite.config.ts). */
declare module 'virtual:apple-emoji' {
  const names: string
  export default names
  /** The emoji panel's sections: a name, and its emoji space separated. */
  export const categories: ReadonlyArray<readonly [string, string]>
}

/** What this build is: version, commit and date (vite.config.ts `define`). */
declare const __CRM_CHAT_BUILD__: string
