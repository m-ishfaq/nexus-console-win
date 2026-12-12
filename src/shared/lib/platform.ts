/** True when the Tauri webview itself is running on Windows. This is for window
 * chrome only (custom titlebar vs the native macOS traffic lights); every real
 * OS difference still lives in Rust under `src-tauri/src/platform/`.
 *
 * Checked synchronously so the chrome never flashes the native frame's layout
 * before the app context query resolves. `__TAURI_INTERNALS__` keeps plain-web
 * dev from rendering controls that could not work. */
export const isWindows =
  typeof navigator !== 'undefined' &&
  /Windows/i.test(navigator.userAgent) &&
  typeof window !== 'undefined' &&
  '__TAURI_INTERNALS__' in window;
