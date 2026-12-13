/**
 * A timing line for the Android app's log, beside the client's own (`diag!`
 * in crates/telegram): what the page did while sending media, and when.
 * Logcat stamps each line, so the gaps between them show where a slow send
 * spent its time. Durations, sizes and counts only, never contents.
 *
 * A release WebView keeps the page's console out of logcat, so the line
 * goes through the app's bridge (`CrmAndroid.log` in MainActivity.kt).
 * Elsewhere it is dropped.
 */
export const diag = (line: string): void => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge !== 'object' || bridge === null) {
    return
  }
  const log: unknown = Reflect.get(bridge, 'log')
  if (typeof log === 'function') {
    Reflect.apply(log, bridge, [`crm-chat: page ${line}`])
  }
}

/** Milliseconds since `start` (a `performance.now()`), whole. */
export const since = (start: number): number =>
  Math.round(performance.now() - start)
