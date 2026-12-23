import { type LockState, hideShownWords, keepLockState } from './lockNotices'
import { inApp, invoke } from './telegram'

/** Tells whichever shows notifications here how the lock stands. */
export const tellLockState = async (state: LockState): Promise<void> => {
  const bridge: unknown = Reflect.get(globalThis, 'CrmAndroid')
  if (typeof bridge === 'object' && bridge !== null) {
    const tell: unknown = Reflect.get(bridge, 'lockState')
    if (typeof tell === 'function') {
      Reflect.apply(tell, bridge, [state.hides, state.locked, state.idle])
    }
    return
  }
  if (inApp()) {
    await invoke('desktop_lock_state', {
      hides: state.hides,
      locked: state.locked,
    })
    return
  }
  if ('caches' in globalThis) {
    await keepLockState(state)
    if (state.hides && state.locked && 'serviceWorker' in navigator) {
      await hideShownWords()
    }
  }
}
