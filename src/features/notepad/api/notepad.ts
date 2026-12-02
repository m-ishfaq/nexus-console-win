import { z } from 'zod';
import { CMD, ipc, ipcVoid } from '@/shared/tauri';
import { textFileSchema, type TextEncoding, type TextEol } from './notepad.schema';

/** Read a text file, with encoding + line ending detection done in Rust. */
export const notepadOpen = (path: string) => ipc(CMD.NOTEPAD_OPEN, { path }, textFileSchema);

/** Write a text file atomically (temp + rename), preserving encoding and EOL. */
export const notepadSave = (params: {
  path: string;
  content: string;
  encoding: TextEncoding;
  eol: TextEol;
}) => ipc(CMD.NOTEPAD_SAVE, params, textFileSchema);

/** Native multi-select open dialog. An empty list = the user cancelled. */
export const notepadPickFiles = () => ipc(CMD.NOTEPAD_PICK_FILES, undefined, z.array(z.string()));

/** Native open dialog. `null` = the user cancelled. */
export const notepadPickFile = () => ipc(CMD.NOTEPAD_PICK_FILE, undefined, z.string().nullable());

/** Native save-as dialog. `null` = the user cancelled. */
export const notepadPickSavePath = (suggestedName?: string) =>
  ipc(CMD.NOTEPAD_PICK_SAVE_PATH, { suggestedName: suggestedName ?? null }, z.string().nullable());

/** Hand the current file to Windows' Notepad. */
export const notepadOpenExternal = (path: string) => ipcVoid(CMD.NOTEPAD_OPEN_EXTERNAL, { path });
