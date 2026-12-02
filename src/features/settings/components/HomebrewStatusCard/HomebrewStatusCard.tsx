import { Beer, CircleCheck, RefreshCw, TriangleAlert } from 'lucide-react';
import { useAppContext } from '@/shared/tauri';
import { Spinner } from '@/shared/ui/Spinner';
import { Button } from '@/shared/ui/Button';
import { cn } from '@/shared/lib/cn';
import { useUpdateHomebrew } from '@/features/settings/api/useUpdateHomebrew';
import { SettingsSection } from '@/features/settings/components/SettingsSection';

/** Homebrew's state on this machine. Windows has no Homebrew — packages there
 * come from winget — so a "not detected" warning about a tool that cannot exist
 * is noise: the card only appears on Windows when Homebrew really is installed. */
export const HomebrewStatusCard = () => {
  const { data, isPending } = useAppContext();
  const update = useUpdateHomebrew();

  const detected = Boolean(data?.brewPrefix);
  if (data?.platform === 'windows' && !detected) return null;

  return (
    <SettingsSection
      icon={Beer}
      title="Homebrew"
      description="The package manager behind the Services and Packages tabs on macOS."
      action={
        detected ? (
          <Button
            variant="secondary"
            size="sm"
            disabled={update.isPending}
            onClick={() => update.mutate()}
          >
            <RefreshCw className={cn('h-4 w-4', update.isPending && 'animate-spin')} />
            Update Homebrew
          </Button>
        ) : undefined
      }
    >
      {isPending ? (
        <Spinner />
      ) : (
        <>
          <div className="flex items-center gap-2">
            {detected ? (
              <CircleCheck className="h-4 w-4 text-running" />
            ) : (
              <TriangleAlert className="h-4 w-4 text-warn" />
            )}
            <span className="text-sm text-fg">
              {detected ? `Installed · v${data?.brewVersion ?? '—'}` : 'Homebrew not detected'}
            </span>
          </div>

          {detected && (
            <dl className="mt-4 grid grid-cols-[5rem_1fr] gap-y-1.5 text-xs">
              <dt className="text-fg-muted">Prefix</dt>
              <dd className="font-mono text-fg">{data?.brewPrefix}</dd>
              <dt className="text-fg-muted">Platform</dt>
              <dd className="text-fg">
                {data?.platform} · {data?.arch}
              </dd>
            </dl>
          )}

          {!detected && (
            <p className="mt-3 text-xs text-fg-muted">
              Install Homebrew and restart Nexus to manage formulae from this app.
            </p>
          )}
        </>
      )}
    </SettingsSection>
  );
};
