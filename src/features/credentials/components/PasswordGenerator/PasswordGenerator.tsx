import { useEffect, useState } from 'react';
import { Copy, RefreshCw, Wand2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/shared/ui/Button';
import { Checkbox } from '@/shared/ui/Checkbox';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import { CHARACTER_SETS, type CharacterSetId } from '../../api/credential.schema';
import { generatePassword } from '../../api/useCredentials';
import { CLIPBOARD_CLEAR_SECS, copySecret } from '../../lib/clipboard';

const errorText = (error: unknown) =>
  error instanceof Error ? error.message : 'The generator failed';

const TOGGLES: Record<CharacterSetId, string> = {
  uppercase: 'A–Z',
  lowercase: 'a–z',
  numbers: '0–9',
  symbols: '!@#$',
};

/** Generate a strong password locally. Every selected set is guaranteed at
 * least one character; the rest is drawn from the union and shuffled. */
export const PasswordGenerator = ({
  open,
  onClose,
  onUse,
}: {
  open: boolean;
  onClose: () => void;
  /** When provided, a "Use this password" button hands the value back. */
  onUse?: (password: string) => void;
}) => {
  const [length, setLength] = useState(20);
  const [uppercase, setUppercase] = useState(true);
  const [lowercase, setLowercase] = useState(true);
  const [numbers, setNumbers] = useState(true);
  const [symbols, setSymbols] = useState(true);
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [nonce, setNonce] = useState(0);

  const anySet = uppercase || lowercase || numbers || symbols;

  useEffect(() => {
    if (!open || !anySet) {
      setPassword('');
      setBusy(false);
      return;
    }
    let cancelled = false;
    setBusy(true);
    generatePassword({ length, uppercase, lowercase, numbers, symbols })
      .then((value) => {
        if (!cancelled) setPassword(value);
      })
      .catch((error) => {
        if (!cancelled) toast.error(errorText(error));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, length, uppercase, lowercase, numbers, symbols, anySet, nonce]);

  const copy = () => {
    if (!password) return;
    void copySecret(password)
      .then(() =>
        toast.success('Password copied', {
          description: `The clipboard clears in ${CLIPBOARD_CLEAR_SECS} seconds.`,
        }),
      )
      .catch((error) => toast.error(errorText(error)));
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) onClose();
      }}
      title="Generate a password"
      description="Generated on this machine with the operating system's random source."
    >
      <div className="min-h-0 flex-1 space-y-4 overflow-auto">
        <div className="flex items-center justify-between gap-3 rounded-xl border border-border bg-list/60 px-3 py-2.5">
          <code className="min-w-0 font-mono text-sm break-all text-fg">
            {busy ? '…' : password || 'Pick at least one character set'}
          </code>
          <div className="flex shrink-0 items-center gap-1">
            <Button
              variant="ghost"
              size="icon"
              aria-label="Copy generated password"
              disabled={!password || busy}
              onClick={copy}
            >
              <Copy className="h-4 w-4" />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Generate another password"
              disabled={!anySet || busy}
              onClick={() => setNonce((current) => current + 1)}
            >
              <RefreshCw className="h-4 w-4" />
            </Button>
          </div>
        </div>

        <label className="block space-y-2">
          <span className="flex items-center justify-between text-xs font-medium text-fg-muted">
            <span>Length</span>
            <span className="text-fg tabular-nums">{length}</span>
          </span>
          <input
            type="range"
            min={8}
            max={64}
            step={1}
            value={length}
            aria-label="Password length"
            onChange={(event) => setLength(Number(event.target.value))}
            className="w-full accent-accent"
          />
          <span className="flex justify-between text-[11px] text-fg-subtle">
            <span>8</span>
            <span>64</span>
          </span>
        </label>

        <div className="grid grid-cols-2 gap-2">
          {CHARACTER_SETS.map((set) => {
            const checked =
              set.id === 'uppercase'
                ? uppercase
                : set.id === 'lowercase'
                  ? lowercase
                  : set.id === 'numbers'
                    ? numbers
                    : symbols;
            const toggle = (next: boolean) => {
              if (set.id === 'uppercase') setUppercase(next);
              else if (set.id === 'lowercase') setLowercase(next);
              else if (set.id === 'numbers') setNumbers(next);
              else setSymbols(next);
            };
            return (
              <div
                key={set.id}
                className="flex items-center gap-2.5 rounded-lg border border-border px-3 py-2 text-sm text-fg"
              >
                <Checkbox checked={checked} onChange={toggle} ariaLabel={set.label} />
                <button
                  type="button"
                  onClick={() => toggle(!checked)}
                  className="flex flex-1 items-center justify-between gap-2 text-left"
                >
                  <span>{set.label}</span>
                  <span className="font-mono text-[11px] text-fg-subtle">{TOGGLES[set.id]}</span>
                </button>
              </div>
            );
          })}
        </div>

        {!anySet && (
          <p className="text-xs text-danger">Pick at least one character set to generate.</p>
        )}
      </div>

      <div className="mt-4 flex items-center justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onClose}>
          Close
        </Button>
        {onUse ? (
          <Button
            size="sm"
            disabled={!password || busy}
            onClick={() => {
              onUse(password);
              onClose();
            }}
          >
            <Wand2 className="h-3.5 w-3.5" />
            Use this password
          </Button>
        ) : (
          <Button size="sm" disabled={!password || busy} onClick={copy}>
            {busy ? <Spinner /> : <Copy className="h-3.5 w-3.5" />}
            {busy ? 'Generating…' : 'Copy password'}
          </Button>
        )}
      </div>
    </Dialog>
  );
};
