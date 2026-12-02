import { useState } from 'react';
import { Download, Upload } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';

export type VaultTransferMode = 'export' | 'import';

const field =
  'w-full rounded-lg border border-border bg-paper px-2.5 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent';
const label = 'text-xs font-medium text-fg-muted';

/** Passphrase prompt for the encrypted vault export/import. The passphrase
 * never leaves the app — Rust derives the key and drops it after use. */
export const PassphraseDialog = ({
  mode,
  pending,
  onCancel,
  onSubmit,
}: {
  mode: VaultTransferMode;
  pending: boolean;
  onCancel: () => void;
  onSubmit: (passphrase: string) => void;
}) => {
  const [passphrase, setPassphrase] = useState('');
  const [confirm, setConfirm] = useState('');

  const exporting = mode === 'export';
  const longEnough = passphrase.length >= 8;
  const matches = !exporting || passphrase === confirm;
  const canSubmit = longEnough && matches && !pending;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={exporting ? 'Export the vault' : 'Import a vault export'}
      description={
        exporting
          ? 'The file is sealed with Argon2id and AES-256-GCM. Keep this passphrase safe — without it the export cannot be opened.'
          : 'Choose the export file next, then enter the passphrase it was sealed with.'
      }
    >
      <div className="min-h-0 flex-1 space-y-3 overflow-auto">
        <label className="block space-y-1">
          <span className={label}>Passphrase</span>
          <input
            className={field}
            type="password"
            value={passphrase}
            onChange={(event) => setPassphrase(event.target.value)}
            autoComplete="new-password"
            placeholder="At least 8 characters"
          />
        </label>

        {exporting && (
          <label className="block space-y-1">
            <span className={label}>Repeat the passphrase</span>
            <input
              className={field}
              type="password"
              value={confirm}
              onChange={(event) => setConfirm(event.target.value)}
              autoComplete="new-password"
            />
            {confirm.length > 0 && !matches && (
              <span className="text-[11px] text-danger">The two passphrases differ.</span>
            )}
          </label>
        )}

        <p className="text-[11px] text-fg-subtle">
          {exporting
            ? 'Anyone with the file and this passphrase can read every saved password.'
            : 'Existing entries with the same title and username are skipped, never overwritten.'}
        </p>
      </div>

      <div className="mt-4 flex items-center justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" disabled={!canSubmit} onClick={() => onSubmit(passphrase)}>
          {pending ? <Spinner /> : exporting ? <Download /> : <Upload />}
          {pending
            ? exporting
              ? 'Exporting…'
              : 'Importing…'
            : exporting
              ? 'Export'
              : 'Choose file'}
        </Button>
      </div>
    </Dialog>
  );
};
