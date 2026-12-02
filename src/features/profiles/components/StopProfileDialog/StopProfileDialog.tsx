import { useState } from 'react';
import { Database, ShieldCheck } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import { Dialog } from '@/shared/ui/Dialog';
import { Spinner } from '@/shared/ui/Spinner';
import type { Profile, ProfileServices } from '../../api/profiles.schema';

/** Stopping a profile stops its projects. Services are a separate, deliberate
 * choice: they are shared infrastructure, so the dialog shows exactly which ones
 * this profile brought up alone, and which stay because another running profile
 * still relies on them. */
export const StopProfileDialog = ({
  profile,
  preview,
  pending,
  error,
  onCancel,
  onConfirm,
}: {
  profile: Profile;
  preview: ProfileServices | undefined;
  pending: boolean;
  error: string | null;
  onCancel: () => void;
  onConfirm: (stopServices: boolean) => void;
}) => {
  const [stopServices, setStopServices] = useState(false);
  const stoppable = preview?.stoppable ?? [];
  const kept = preview?.kept ?? [];
  const keptProjects = preview?.keptProjects ?? [];
  const loading = preview === undefined && !error;
  const quoted = (names: string[]) => names.map((name) => `“${name}”`).join(', ');

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={`Stop “${profile.name}”?`}
      description="Its projects are stopped in reverse order and the console and editor windows this profile opened are closed. Services are only stopped if you say so."
    >
      <div className="min-h-0 flex-1 space-y-4 overflow-auto">
        <section className="rounded-lg border border-border p-3">
          <p className="text-xs font-medium text-fg">Projects</p>
          <p className="mt-1 text-sm text-fg-muted">
            {profile.projects.length} project{profile.projects.length === 1 ? '' : 's'} will be
            stopped. Their saved files and folders are untouched.
          </p>
          {keptProjects.length > 0 && (
            <div className="mt-2 flex items-start gap-1.5 text-xs text-fg-muted">
              <ShieldCheck className="mt-0.5 h-3.5 w-3.5 shrink-0 text-running" aria-hidden />
              <div>
                <p>
                  Kept running — another profile still uses{' '}
                  {keptProjects.length === 1 ? 'this project' : 'these projects'}:
                </p>
                <ul className="mt-1 space-y-0.5">
                  {keptProjects.map((entry) => (
                    <li key={entry.project} className="break-all">
                      <span className="font-mono text-[11px] text-fg">{entry.project}</span>
                      {entry.usedBy.length > 0
                        ? ` — used by ${quoted(entry.usedBy)}`
                        : ' — still used by another profile'}
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          )}
        </section>

        <section className="rounded-lg border border-border p-3">
          <p className="flex items-center gap-1.5 text-xs font-medium text-fg">
            <Database className="h-3.5 w-3.5 text-fg-subtle" aria-hidden />
            Services
          </p>
          {loading ? (
            <p className="mt-2 flex items-center gap-2 text-sm text-fg-muted">
              <Spinner /> Checking what this profile started…
            </p>
          ) : error ? (
            <p className="mt-2 text-sm text-danger">{error}</p>
          ) : stoppable.length === 0 && kept.length === 0 ? (
            <p className="mt-2 text-sm text-fg-muted">
              This profile did not start any service — nothing extra to stop.
            </p>
          ) : (
            <>
              {stoppable.length > 0 ? (
                <label className="mt-2 flex cursor-pointer items-start gap-2 text-sm">
                  <input
                    type="checkbox"
                    checked={stopServices}
                    onChange={() => setStopServices((value) => !value)}
                    className="mt-0.5"
                  />
                  <span className="text-fg">
                    Also stop {stoppable.length} service{stoppable.length === 1 ? '' : 's'} this
                    profile started
                    <span className="mt-0.5 block text-xs text-fg-muted">
                      {stoppable.join(', ')} — nothing else running is using them.
                    </span>
                  </span>
                </label>
              ) : (
                <p className="mt-2 text-sm text-fg-muted">
                  Every service this profile started is still needed elsewhere.
                </p>
              )}
              {kept.length > 0 && (
                <div className="mt-2 flex items-start gap-1.5 text-xs text-fg-muted">
                  <ShieldCheck className="mt-0.5 h-3.5 w-3.5 shrink-0 text-running" aria-hidden />
                  <div>
                    <p>
                      Left running — another running profile still needs{' '}
                      {kept.length === 1 ? 'it' : 'them'}:
                    </p>
                    <ul className="mt-1 space-y-0.5">
                      {kept.map((entry) => (
                        <li key={entry.service}>
                          <span className="text-fg">{entry.service}</span>
                          {entry.usedBy.length > 0
                            ? ` — needed by ${quoted(entry.usedBy)}`
                            : ' — still owned by another profile\u2019s start'}
                        </li>
                      ))}
                    </ul>
                  </div>
                </div>
              )}
            </>
          )}
        </section>
      </div>

      <div className="mt-4 flex items-center justify-end gap-2">
        <Button variant="ghost" size="sm" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant="secondary"
          size="sm"
          disabled={pending || loading}
          onClick={() => onConfirm(stopServices && stoppable.length > 0)}
        >
          {pending
            ? 'Stopping…'
            : stopServices && stoppable.length > 0
              ? 'Stop both'
              : 'Stop projects'}
        </Button>
      </div>
    </Dialog>
  );
};
