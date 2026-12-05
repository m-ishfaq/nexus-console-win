import { useState } from 'react';
import {
  MODULES,
  isModuleAvailable,
  useModuleAvailabilityDeps,
  type ModuleId,
  type ModuleRequirement,
} from '@/shared/modules';
import { cn } from '@/shared/lib/cn';
import type { FeaturePickerProps } from './FeaturePicker.types';

const MIN_MESSAGE = 'Keep at least one feature on.';

/** What the user would have to install, in words they recognise. */
const REQUIRED_TOOL: Record<ModuleRequirement, string> = {
  claude: 'Claude Code',
  opencode: 'OpenCode',
  qoder: 'Qoder',
  freebuff: 'Freebuff',
  cursor: 'Cursor',
};

/** The module cards — shared by the first-run screen and Settings → Features, so
 * the two surfaces can never drift apart.
 *
 * Each card is a real (visually hidden) checkbox wrapped in its label, the same
 * idiom as `shared/ui/Checkbox`: native semantics and keyboard behaviour for free,
 * with the card as pure presentation.
 *
 * The min-one rule is enforced here rather than in each surface: unchecking the
 * last feature is refused with an inline line instead of silently doing nothing
 * (the reducer refuses it too — this is the explanation, not the guard). */
export const FeaturePicker = ({ value, onChange }: FeaturePickerProps) => {
  const deps = useModuleAvailabilityDeps();
  const [blocked, setBlocked] = useState(false);

  const toggle = (id: ModuleId) => {
    const next = value.includes(id) ? value.filter((v) => v !== id) : [...value, id];
    if (next.length === 0) {
      setBlocked(true);
      return;
    }
    setBlocked(false);
    onChange(next);
  };

  return (
    <>
      <div className="grid grid-cols-1 gap-x-4 gap-y-1 md:grid-cols-2 2xl:grid-cols-3">
        {/* Modules hidden from the sidebar are still real modules, but offering
            a toggle for something the nav never shows is noise. */}
        {MODULES.filter((m) => !m.hiddenFromNav).map((m) => {
          const available = isModuleAvailable(m.id, deps);
          const checked = value.includes(m.id) && available;
          const Icon = m.icon;
          const detail = available
            ? (m.background ?? 'Nothing runs in the background.')
            : `${REQUIRED_TOOL[m.requires ?? 'claude']} was not found on this machine.`;
          return (
            <label
              key={m.id}
              aria-label={m.label}
              className={cn('block', available ? 'cursor-pointer' : 'cursor-not-allowed')}
            >
              <input
                type="checkbox"
                className="peer sr-only"
                checked={checked}
                disabled={!available}
                onChange={() => toggle(m.id)}
                aria-label={m.label}
              />
              <span
                className={cn(
                  'flex items-center gap-3 rounded-lg border px-2.5 py-2 transition-colors duration-[var(--duration-fast)]',
                  'peer-focus-visible:ring-2 peer-focus-visible:ring-accent peer-focus-visible:ring-offset-1 peer-focus-visible:ring-offset-paper',
                  checked
                    ? 'border-accent/40 bg-accent-soft/70'
                    : 'border-transparent hover:border-border hover:bg-list/50',
                  available ? undefined : 'opacity-60',
                )}
              >
                <span
                  className={cn(
                    'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg transition-colors',
                    checked ? 'bg-accent text-accent-fg' : 'bg-list text-fg-muted',
                  )}
                >
                  <Icon className="h-4 w-4" />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-center gap-1.5">
                    <span className="truncate text-[13px] leading-tight font-semibold text-fg">
                      {m.label}
                    </span>
                    {!available && (
                      <span className="rounded-full bg-warn-soft px-1.5 py-0.5 text-[9px] font-semibold tracking-wide text-warn uppercase">
                        Unavailable
                      </span>
                    )}
                  </span>
                  <span className="mt-0.5 block truncate text-[11px] leading-snug text-fg-muted">
                    {m.blurb}
                  </span>
                  <span
                    className="mt-0.5 flex items-center gap-1.5 text-[10.5px] leading-snug text-fg-subtle"
                    title={detail}
                  >
                    <span
                      aria-hidden
                      className={cn(
                        'h-1.5 w-1.5 shrink-0 rounded-full',
                        available ? 'bg-accent/60' : 'bg-warn',
                      )}
                    />
                    <span className="truncate">{detail}</span>
                  </span>
                </span>
                <span
                  aria-hidden
                  className={cn(
                    'relative h-5 w-9 shrink-0 rounded-full transition-colors',
                    checked ? 'bg-accent' : 'bg-border-strong/70',
                  )}
                >
                  <span
                    className={cn(
                      'absolute top-0.5 h-4 w-4 rounded-full bg-white shadow-sm transition-[left] duration-150',
                      checked ? 'left-[18px]' : 'left-0.5',
                    )}
                  />
                </span>
              </span>
            </label>
          );
        })}
      </div>

      {/* aria-live so the refusal is announced, not just drawn. */}
      <p aria-live="polite" className="min-h-4 text-xs text-warn">
        {blocked ? MIN_MESSAGE : ''}
      </p>
    </>
  );
};
