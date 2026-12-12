//! WebView2 host settings that Tauri's window config does not expose.
//!
//! WebView2 inherits the Edge browser's accelerator keys by default: Ctrl+P
//! prints the frontend, Ctrl+R / F5 reload it (losing every unsaved Redux
//! value), and Ctrl+Shift+I / F12 opens DevTools. A packaged desktop utility
//! should not behave like a browser, so release builds turn those host-level
//! shortcuts off. Page `keydown` handlers still receive the keys, so Nexus's
//! own Ctrl+F / Ctrl+1…9 shortcuts keep working.
//!
//! Debug builds keep the accelerators: reload and DevTools are useful while
//! developing the UI.

use tauri::WebviewWindow;

pub fn disable_browser_accelerators(window: &WebviewWindow) {
    if cfg!(debug_assertions) {
        return;
    }
    let _ = window.with_webview(|webview| {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
        use windows::core::Interface;

        let controller = webview.controller();
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return;
        };
        let Ok(settings) = (unsafe { core.Settings() }) else {
            return;
        };
        // Settings3 arrived with WebView2 Runtime 88; if the machine is older
        // than that the cast fails and the app simply keeps the old behaviour.
        let Ok(settings3) = settings.cast::<ICoreWebView2Settings3>() else {
            return;
        };
        let _ = unsafe { settings3.SetAreBrowserAcceleratorKeysEnabled(false) };
    });
}
