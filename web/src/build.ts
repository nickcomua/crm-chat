/**
 * What this build is, for the menu's last line: the version, the commit and
 * its date. The Nix builds stamp it outside the page, so a new commit only
 * re-stamps the website and the apps instead of rebuilding them
 * (`buildStamp` in flake.nix): the website's build.js and the desktop app's
 * initialization script (desktop/src/lib.rs) set `crmChatBuild`, and the
 * Android app answers `CrmAndroid.build()` (MainActivity.kt). `vite dev`
 * and the tests fall back to `__CRM_CHAT_BUILD__` (vite.config.ts).
 */
export const buildLabel = (): string => {
  const stamped: unknown = Reflect.get(globalThis, 'crmChatBuild')
  if (typeof stamped === 'string' && stamped !== '') {
    return stamped
  }
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge === 'object' && bridge !== null) {
    const build: unknown = Reflect.get(bridge, 'build')
    if (typeof build === 'function') {
      const answer: unknown = Reflect.apply(build, bridge, [])
      if (typeof answer === 'string' && answer !== '') {
        return answer
      }
    }
  }
  return __CRM_CHAT_BUILD__
}
