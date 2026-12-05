import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { cn } from '@/shared/lib/cn';

/** One settings panel. Every section on this page uses it, so the icon column,
 * title baseline and spacing line up across the whole grid — the page was a set
 * of unrelated boxes before. */
export const SettingsSection = ({
  icon: Icon,
  title,
  description,
  action,
  className,
  children,
}: {
  icon: LucideIcon;
  title: string;
  description?: string;
  /** Optional control pinned to the header (a button, usually). */
  action?: ReactNode;
  className?: string;
  children: ReactNode;
}) => (
  <section
    className={cn(
      'flex min-w-0 flex-col rounded-xl border border-border bg-paper p-4 shadow-card',
      className,
    )}
  >
    <header className="mb-3 flex flex-wrap items-start justify-between gap-x-3 gap-y-2">
      <div className="flex min-w-0 items-start gap-2.5">
        <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent ring-1 ring-accent/15">
          <Icon className="h-4 w-4" aria-hidden />
        </span>
        <div className="min-w-0">
          <h2 className="text-sm font-semibold tracking-tight text-fg">{title}</h2>
          {description && (
            <p className="mt-0.5 max-w-[44rem] text-xs leading-relaxed text-fg-muted">
              {description}
            </p>
          )}
        </div>
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </header>
    {children}
  </section>
);

/** Label + explanation on the left, its control on the right. */
export const SettingsRow = ({
  label,
  description,
  control,
  className,
}: {
  label: string;
  description?: string;
  control: ReactNode;
  className?: string;
}) => (
  <div
    className={cn('flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-2.5', className)}
  >
    <div className="min-w-0">
      <p className="text-sm font-medium text-fg">{label}</p>
      {description && <p className="mt-0.5 text-xs text-fg-muted">{description}</p>}
    </div>
    <div className="shrink-0">{control}</div>
  </div>
);
