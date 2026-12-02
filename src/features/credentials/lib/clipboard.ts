import {
  clear as clearClipboard,
  readText,
  writeSecret,
} from '@tauri-apps/plugin-clipboard-manager';

/** How long a copied password stays on the clipboard. Long enough to paste,
 * short enough that it is not sitting there tomorrow. */
export const CLIPBOARD_CLEAR_SECS = 30;

let pending: ReturnType<typeof setTimeout> | null = null;

/** Copy a password and schedule a clipboard wipe. `writeSecret` marks the value
 * so Windows keeps it out of clipboard history and cloud sync (macOS/Linux
 * clipboard managers are asked to skip it). Copying again resets the timer. */
export async function copySecret(value: string): Promise<void> {
  await writeSecret(value);
  if (pending) clearTimeout(pending);
  pending = setTimeout(() => {
    pending = null;
    void (async () => {
      try {
        // Only wipe what we put there — never someone else's clipboard.
        if ((await readText()) === value) await clearClipboard();
      } catch {
        // The clipboard may be locked by another app; nothing to recover.
      }
    })();
  }, CLIPBOARD_CLEAR_SECS * 1000);
}
