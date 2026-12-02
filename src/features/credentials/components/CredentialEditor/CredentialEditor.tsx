import { useState } from 'react';
import { Eye, EyeOff, ShieldCheck, Trash2, Wand2 } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import type { Credential, CredentialInput } from '../../api/credential.schema';
import { PasswordGenerator } from '../PasswordGenerator';

const field =
  'w-full rounded-lg border border-border bg-paper px-2.5 py-1.5 text-sm text-fg outline-none focus-visible:ring-2 focus-visible:ring-accent';
const label = 'text-xs font-medium text-fg-muted';

const parseTags = (raw: string) =>
  raw
    .split(',')
    .map((tag) => tag.trim())
    .filter(Boolean);

/** Create or edit one vault entry. A blank password keeps whatever the OS vault
 * already holds; the password itself is never read back into this form. */
export const CredentialEditor = ({
  credential,
  pending,
  onCancel,
  onSave,
}: {
  credential: Credential | null;
  pending: boolean;
  onCancel: () => void;
  onSave: (input: CredentialInput) => void;
}) => {
  const [title, setTitle] = useState(credential?.title ?? '');
  const [username, setUsername] = useState(credential?.username ?? '');
  const [url, setUrl] = useState(credential?.url ?? '');
  const [notes, setNotes] = useState(credential?.notes ?? '');
  const [tags, setTags] = useState(credential?.tags.join(', ') ?? '');
  const [password, setPassword] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [removePassword, setRemovePassword] = useState(false);
  const [generatorOpen, setGeneratorOpen] = useState(false);

  const submit = () => {
    const input: CredentialInput = {
      id: credential?.id,
      title,
      username,
      url: url.trim() ? url.trim() : null,
      notes: notes.trim() ? notes.trim() : null,
      tags: parseTags(tags),
    };
    if (removePassword) {
      input.password = '';
    } else if (password) {
      input.password = password;
    }
    onSave(input);
  };

  const canSave = title.trim().length > 0 && !pending;

  return (
    <>
      <Dialog
        open
        onOpenChange={(open) => {
          if (!open) onCancel();
        }}
        title={credential ? `Edit “${credential.title}”` : 'New vault entry'}
        description="Passwords are stored in the Windows credential vault, never in the configuration file."
        wide
      >
        <div className="min-h-0 flex-1 space-y-3 overflow-auto">
          <label className="block space-y-1">
            <span className={label}>Title</span>
            <input
              className={field}
              value={title}
              onChange={(event) => setTitle(event.target.value)}
              placeholder="Production database"
            />
          </label>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <label className="block space-y-1">
              <span className={label}>Username</span>
              <input
                className={field}
                value={username}
                onChange={(event) => setUsername(event.target.value)}
                placeholder="admin"
                autoComplete="off"
              />
            </label>
            <label className="block space-y-1">
              <span className={label}>URL (optional)</span>
              <input
                className={field}
                value={url}
                onChange={(event) => setUrl(event.target.value)}
                placeholder="https://example.com"
                autoComplete="off"
              />
            </label>
          </div>

          <label className="block space-y-1">
            <span className={label}>
              Password{' '}
              {credential?.hasPassword && !removePassword
                ? '(leave blank to keep the saved one)'
                : '(optional)'}
            </span>
            <div className="flex items-center gap-1.5">
              <input
                className={field}
                type={showPassword ? 'text' : 'password'}
                value={password}
                disabled={removePassword}
                onChange={(event) => setPassword(event.target.value)}
                autoComplete="new-password"
                placeholder={removePassword ? 'Will be removed on save' : '••••••••'}
              />
              <Button
                variant="ghost"
                size="icon"
                aria-label={showPassword ? 'Hide password' : 'Show password'}
                disabled={removePassword}
                onClick={() => setShowPassword((current) => !current)}
              >
                {showPassword ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
              </Button>
              <Button
                variant="ghost"
                size="icon"
                aria-label="Generate a password"
                disabled={removePassword}
                onClick={() => setGeneratorOpen(true)}
              >
                <Wand2 className="h-4 w-4" />
              </Button>
            </div>
            {credential?.hasPassword && (
              <button
                type="button"
                className="mt-1 inline-flex items-center gap-1 text-[11px] text-fg-subtle hover:text-danger"
                onClick={() => {
                  setRemovePassword((current) => !current);
                  setPassword('');
                }}
              >
                <Trash2 className="h-3 w-3" />
                {removePassword ? 'Keep the saved password after all' : 'Remove the saved password'}
              </button>
            )}
          </label>

          <label className="block space-y-1">
            <span className={label}>Tags (comma separated)</span>
            <input
              className={field}
              value={tags}
              onChange={(event) => setTags(event.target.value)}
              placeholder="database, api, ssh"
              autoComplete="off"
            />
          </label>

          <label className="block space-y-1">
            <span className={label}>Notes (optional)</span>
            <textarea
              className={`${field} min-h-24 resize-y`}
              value={notes}
              onChange={(event) => setNotes(event.target.value)}
              placeholder="Anything you need to remember about this login."
            />
          </label>
        </div>

        <div className="mt-4 flex items-center justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button size="sm" disabled={!canSave} onClick={submit}>
            {pending ? <Spinner /> : <ShieldCheck className="h-3.5 w-3.5" />}
            {pending ? 'Saving…' : credential ? 'Save changes' : 'Save entry'}
          </Button>
        </div>
      </Dialog>

      <PasswordGenerator
        open={generatorOpen}
        onClose={() => setGeneratorOpen(false)}
        onUse={(generated) => {
          setRemovePassword(false);
          setPassword(generated);
          setShowPassword(true);
        }}
      />
    </>
  );
};
