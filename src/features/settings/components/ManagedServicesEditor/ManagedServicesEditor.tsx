import { useState } from 'react';
import { Plug, Plus, Trash2 } from 'lucide-react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { removeManaged } from '@/shared/state/serviceIntentSlice';
import { Button } from '@/shared/ui/Button';
// Deep imports — the services barrel re-exports ServicesPage and would chain it
// into this chunk (defeats the per-tab lazy split).
import { ConnectServiceModal } from '@/features/services/components/ConnectServiceModal';
import { iconFor } from '@/features/services/components/ServiceCard';
import { SettingsSection } from '@/features/settings/components/SettingsSection';

export const ManagedServicesEditor = () => {
  const managed = useAppSelector((s) => s.serviceIntent.managed);
  const dispatch = useAppDispatch();
  const [addOpen, setAddOpen] = useState(false);

  return (
    <SettingsSection
      icon={Plug}
      title="Managed services"
      description="Services Nexus keeps in view, even when they're stopped."
      action={
        <Button size="sm" onClick={() => setAddOpen(true)}>
          <Plus className="h-4 w-4" />
          Add service
        </Button>
      }
    >
      {managed.length === 0 ? (
        <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-border bg-list/40 px-4 py-7 text-center">
          <span className="flex h-9 w-9 items-center justify-center rounded-lg bg-paper text-fg-subtle ring-1 ring-border/60">
            <Plug className="h-4 w-4" aria-hidden />
          </span>
          <p className="text-sm font-medium text-fg">No managed services yet</p>
          <p className="max-w-sm text-xs text-fg-muted">
            Pin a service here to keep it in view even when it&rsquo;s stopped.
          </p>
        </div>
      ) : (
        <ul className="grid grid-cols-1 gap-2 sm:grid-cols-2 2xl:grid-cols-3">
          {managed.map((m) => {
            const Icon = iconFor(m.formula);
            return (
              <li
                key={m.formula}
                className="flex items-center gap-2.5 rounded-lg border border-border/60 bg-list/50 px-2.5 py-2 transition-colors hover:border-accent/40 hover:bg-list"
              >
                <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-paper text-fg-muted ring-1 ring-border/50">
                  <Icon className="h-4 w-4" />
                </div>
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[13px] font-medium text-fg">{m.displayName}</p>
                  <p className="truncate font-mono text-[11px] text-fg-muted" title={m.formula}>
                    {m.formula}
                  </p>
                </div>
                <button
                  type="button"
                  aria-label={`Remove ${m.displayName}`}
                  onClick={() => dispatch(removeManaged(m.formula))}
                  className="shrink-0 rounded-md p-1.5 text-fg-subtle transition-colors hover:bg-danger-soft hover:text-danger"
                >
                  <Trash2 className="h-4 w-4" />
                </button>
              </li>
            );
          })}
        </ul>
      )}

      <ConnectServiceModal open={addOpen} onOpenChange={setAddOpen} />
    </SettingsSection>
  );
};
