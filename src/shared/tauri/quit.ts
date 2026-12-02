import { CMD } from './commands';
import { ipcVoid } from './invoke';
import { IpcError } from './ipc-error';

/** Quit the whole app. Closing the window only hides Nexus in the tray; this
 * runs the same native confirmation and cleanup as the tray's Quit item.
 *
 * Resolves `false` when the user cancels the confirmation (a `cancelled` IPC
 * error), so callers do not need to treat a deliberate cancel as a failure. */
export async function quitApp(): Promise<boolean> {
  try {
    await ipcVoid(CMD.QUIT_APP);
    return true;
  } catch (error) {
    if (error instanceof IpcError && error.kind === 'cancelled') return false;
    throw error;
  }
}
