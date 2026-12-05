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
  // Import accepts plaintext JSON/CSV, so the passphrase is optional there and
  // only needed when the picked file is an encrypted .nxvault.
  const passphraseOk = exporting ? longEnough : passphrase.length === 0 || longEnough;
  const matches = !exporting || passphrase === confirm;
  const canSubmit = passphraseOk && matches && !pending;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={exporting ? 'Export the vault' : 'Import a vault'}
      description={
        exporting
          ? 'The file is sealed with Argon2id and AES-256-GCM. Keep this passphrase safe — without it the export cannot be opened.'
          : 'Choose an encrypted .nxvault, a .json export, or a .csv file. JSON and CSV are plain text, so they never need a passphrase.'
      }
    >
      <div className="min-h-0 flex-1 space-y-3 overflow-auto">
        {!exporting && (
          <div className="flex flex-wrap items-center gap-1.5 text-[10.5px] text-fg-subtle">
            {['.nxvault', '.json', '.csv'].map((extension) => (
              <span
                key={extension}
                className="rounded border border-border bg-list px-1.5 py-0.5 font-mono"
              >
                {extension}
              </span>
            ))}
          </div>
        )}

        <label className="block space-y-1">
          <span className={label}>
            {exporting ? 'Passphrase' : 'Passphrase (only for .nxvault)'}
          </span>
          <input
            className={field}
            type="password"
            value={passphrase}
            onChange={(event) => setPassphrase(event.target.value)}
            autoComplete="new-password"
            placeholder={exporting ? 'At least 8 characters' : 'Leave blank for JSON or CSV'}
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
            : 'Existing entries with the same title and username are skipped, never overwritten. Plain JSON/CSV files are read as-is and are not deleted for you.'}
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
