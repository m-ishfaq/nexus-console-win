import { useEffect, useState } from 'react';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import {
  Clock3,
  Copy,
  ExternalLink,
  Eye,
  EyeOff,
  KeyRound,
  Pencil,
  ShieldCheck,
  ShieldAlert,
  StickyNote,
  Trash2,
  UserRound,
} from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { formatRelative } from '@/shared/lib/format';
import { Button } from '@/shared/ui/Button';
import { Checkbox } from '@/shared/ui/Checkbox';
import { Spinner } from '@/shared/ui/Spinner';
import { Tooltip } from '@/shared/ui/Tooltip';
import { ipcVoid, CMD } from '@/shared/tauri';
import type { Credential } from '../../api/credential.schema';
import { useRevealCredential } from '../../api/useCredentials';
import { CLIPBOARD_CLEAR_SECS, copySecret } from '../../lib/clipboard';

const REVEAL_SECS = 15;

const errorText = (error: unknown) =>
  error instanceof Error ? error.message : 'The command failed';

const hostOf = (url: string) => url.replace(/^https?:\/\//i, '').replace(/\/$/, '');

const iconButton = 'h-8 w-8';

/** One entry: identity on the left, actions on the right. The password is only
 * fetched when the user reveals or copies it, and hides itself again after
 * fifteen seconds. */
export const CredentialRow = ({
  credential,
  onEdit,
  onDelete,
  deleting,
  selected,
  onSelectChange,
}: {
  credential: Credential;
  onEdit: () => void;
  onDelete: () => void;
  deleting: boolean;
  selected: boolean;
  onSelectChange: (selected: boolean) => void;
}) => {
  const reveal = useRevealCredential();
  const [secret, setSecret] = useState<string | null>(null);
  const [secondsLeft, setSecondsLeft] = useState(0);

  // A saved edit invalidates anything currently on screen.
  useEffect(() => {
    setSecret(null);
    setSecondsLeft(0);
  }, [credential.id, credential.updatedMs]);

  useEffect(() => {
    if (!secret) return;
    if (secondsLeft <= 0) {
      setSecret(null);
      return;
    }
    const timer = setTimeout(() => setSecondsLeft((current) => current - 1), 1000);
    return () => clearTimeout(timer);
  }, [secret, secondsLeft]);

  const toggleReveal = () => {
    if (secret) {
      setSecret(null);
      setSecondsLeft(0);
      return;
    }
    reveal.mutate(credential.id, {
      onSuccess: (value) => {
        setSecret(value);
        setSecondsLeft(REVEAL_SECS);
      },
      onError: (error) => toast.error(errorText(error)),
    });
  };

  const copyPassword = () => {
    reveal.mutate(credential.id, {
      onSuccess: (value) => {
        void copySecret(value)
          .then(() =>
            toast.success('Password copied', {
              description: `The clipboard clears in ${CLIPBOARD_CLEAR_SECS} seconds.`,
            }),
          )
          .catch((error) => toast.error(errorText(error)));
      },
      onError: (error) => toast.error(errorText(error)),
    });
  };

  const copyUsername = () => {
    void writeText(credential.username)
      .then(() => toast.success('Username copied'))
      .catch((error) => toast.error(errorText(error)));
  };

  const openUrl = () => {
    if (!credential.url) return;
    void ipcVoid(CMD.OPEN_EXTERNAL_URL, { url: credential.url }).catch((error) =>
      toast.error(errorText(error)),
    );
  };

  return (
    <li
      className={cn(
        'group rounded-xl border bg-paper shadow-card transition-colors hover:border-border-strong',
        selected ? 'border-accent/50 bg-accent-soft/20' : 'border-border',
      )}
    >
      <div className="flex flex-wrap items-start gap-3 px-4 py-3">
        <Checkbox
          checked={selected}
          onChange={onSelectChange}
          ariaLabel={`Select ${credential.title}`}
        />
        <span className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent">
          <KeyRound className="h-4 w-4" aria-hidden />
        </span>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="truncate text-sm font-semibold text-fg">{credential.title}</span>
            {credential.tags.map((tag) => (
              <span
                key={tag}
                className="rounded-full bg-list px-2 py-0.5 text-[10.5px] font-medium text-fg-muted"
              >
                {tag}
              </span>
            ))}
            {credential.hasPassword ? (
              <span className="inline-flex items-center gap-1 rounded-full bg-running-soft px-1.5 py-0.5 text-[10px] font-medium text-running">
                <ShieldCheck className="h-3 w-3" aria-hidden />
                saved
              </span>
            ) : (
              <span className="inline-flex items-center gap-1 rounded-full bg-warn-soft px-1.5 py-0.5 text-[10px] font-medium text-warn">
                <ShieldAlert className="h-3 w-3" aria-hidden />
                no password
              </span>
            )}
          </div>

          <div className="mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-fg-subtle">
            <span className="inline-flex min-w-0 items-center gap-1.5">
              <UserRound className="h-3.5 w-3.5 shrink-0" aria-hidden />
              <span className="truncate font-mono text-fg-muted">
                {credential.username || 'no username'}
              </span>
            </span>
            {credential.url && (
              <button
                type="button"
                onClick={openUrl}
                className="inline-flex max-w-full items-center gap-1.5 truncate transition-colors hover:text-accent focus-visible:ring-2 focus-visible:ring-accent focus-visible:outline-none"
                title={credential.url}
              >
                <ExternalLink className="h-3.5 w-3.5 shrink-0" aria-hidden />
                <span className="truncate">{hostOf(credential.url)}</span>
              </button>
            )}
            <span title={new Date(credential.updatedMs).toLocaleString()}>
              updated {formatRelative(credential.updatedMs)}
            </span>
          </div>

          {credential.notes && (
            <p className="mt-1 flex items-start gap-1.5 text-xs text-fg-muted">
              <StickyNote className="mt-0.5 h-3.5 w-3.5 shrink-0 text-fg-subtle" aria-hidden />
              <span className="line-clamp-1">{credential.notes}</span>
            </p>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <Button
            variant={secret ? 'primaryOutline' : 'secondary'}
            size="sm"
            className="h-8"
            disabled={!credential.hasPassword || reveal.isPending}
            onClick={toggleReveal}
            aria-pressed={secret !== null}
          >
            {secret ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
            {secret ? 'Hide' : 'Reveal'}
          </Button>

          <Tooltip title="Copy username">
            <Button
              variant="ghost"
              size="icon"
              className={iconButton}
              disabled={!credential.username}
              onClick={copyUsername}
              aria-label="Copy username"
            >
              <UserRound className="h-4 w-4" />
            </Button>
          </Tooltip>

          <Tooltip title={`Copy password (clipboard clears in ${CLIPBOARD_CLEAR_SECS}s)`}>
            <Button
              variant="ghost"
              size="icon"
              className={iconButton}
              disabled={!credential.hasPassword || reveal.isPending}
              onClick={copyPassword}
              aria-label="Copy password"
            >
              {reveal.isPending ? <Spinner /> : <Copy className="h-4 w-4" />}
            </Button>
          </Tooltip>

          <span className="mx-0.5 h-5 w-px bg-border" aria-hidden />

          <Tooltip title="Edit entry">
            <Button
              variant="ghost"
              size="icon"
              className={iconButton}
              onClick={onEdit}
              aria-label={`Edit ${credential.title}`}
            >
              <Pencil className="h-4 w-4" />
            </Button>
          </Tooltip>

          <Tooltip title="Delete entry">
            <Button
              variant="dangerGhost"
              size="icon"
              className={iconButton}
              disabled={deleting}
              onClick={onDelete}
              aria-label={`Delete ${credential.title}`}
            >
              {deleting ? <Spinner /> : <Trash2 className="h-4 w-4" />}
            </Button>
          </Tooltip>
        </div>
      </div>

      {secret !== null && (
        <div className="mx-4 mb-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-accent/30 bg-accent-soft px-3 py-2">
          <code className="min-w-0 font-mono text-sm break-all text-fg">{secret}</code>
          <span className="flex shrink-0 items-center gap-1.5 text-[11px] text-fg-muted tabular-nums">
            <Clock3 className="h-3.5 w-3.5" aria-hidden />
            hides in {secondsLeft}s
          </span>
        </div>
      )}
    </li>
  );
};
