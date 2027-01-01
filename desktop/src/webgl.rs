//! WebGL on the Linux desktop, which the map draws with. WebKitGTK aborts
//! its web process, and the whole page with it, when a page asks for WebGL
//! and there is no EGL display (`PlatformDisplayDefault::create`, 2.54): no
//! graphics driver, a bare X server. So the shell looks first, and without
//! one turns WebGL off: the page then says that the map could not be
//! loaded, and the rest of it works.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

use tauri::Manager;
use webkit2gtk::{SettingsExt, WebViewExt};

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

type HasEgl = unsafe extern "C" fn() -> bool;
type GetDisplay = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type Initialize = unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_uint;

/// A symbol of a library the process has loaded; `None` when it has none.
fn loaded(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: a null handle (RTLD_DEFAULT) looks through what is loaded.
    let symbol = unsafe { dlsym(std::ptr::null_mut(), name.as_ptr()) };
    (!symbol.is_null()).then_some(symbol)
}

/// Whether EGL's default display opens, asked through libepoxy, which GTK
/// loads and WebKitGTK asks too.
fn egl_works() -> bool {
    let (Some(has), Some(get), Some(initialize)) = (
        loaded(c"epoxy_has_egl"),
        loaded(c"epoxy_eglGetDisplay"),
        loaded(c"epoxy_eglInitialize"),
    ) else {
        return false;
    };
    // SAFETY: libepoxy's own declarations (epoxy/egl.h): the first is a
    // function, the others are variables that hold one. It aborts on an EGL
    // call without libEGL, hence `has` first.
    unsafe {
        if !std::mem::transmute::<*mut c_void, HasEgl>(has)() {
            return false;
        }
        let display = (*get.cast::<GetDisplay>())(std::ptr::null_mut());
        !display.is_null()
            && (*initialize.cast::<Initialize>())(
                display,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) != 0
    }
}

/// Turns WebGL off in every window's page when it would take it down.
pub(crate) fn guard(app: &tauri::App) {
    if egl_works() {
        return;
    }
    eprintln!("crm-chat: no EGL display, so no maps");
    for window in app.webview_windows().values() {
        let _ = window.with_webview(|webview| {
            if let Some(settings) = webview.inner().settings() {
                settings.set_enable_webgl(false);
            }
        });
    }
}
