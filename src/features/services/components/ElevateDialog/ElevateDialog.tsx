import { useState } from 'react';
import { ShieldAlert } from 'lucide-react';
import { Dialog } from '@/shared/ui/Dialog';
import { Button } from '@/shared/ui/Button';
import { Spinner } from '@/shared/ui/Spinner/Spinner';
import { IpcError } from '@/shared/tauri';
import { useElevatedServiceAction, type ElevatedServiceAction } from '@/shared/brew';

export interface ElevationRequest {
  name: string;
  displayName: string;
  action: ElevatedServiceAction;
}

const VERBS: Record<ElevatedServiceAction, string> = {
  start: 'start',
  stop: 'stop',
  restart: 'restart',
};

/**
 * Shown only after Windows refused an unelevated service action. The button runs
 * that single operation behind one UAC prompt — never a persistent elevated app
 * (D-007). Cancelling leaves the service exactly as it was.
 */
export const ElevateDialog = ({
  request,
  onClose,
}: {
  request: ElevationRequest | null;
  onClose: () => void;
}) => {
  const elevate = useElevatedServiceAction();
  const [error, setError] = useState<string | null>(null);

  if (!request) return null;

  const close = () => {
    setError(null);
    onClose();
  };

  const approve = async () => {
    setError(null);
    try {
      await elevate.mutateAsync({ name: request.name, action: request.action });
      close();
    } catch (e) {
      setError(e instanceof IpcError ? e.message : 'The elevated action failed');
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close();
      }}
      title="Administrator approval needed"
      description={`${request.displayName} · ${request.name}`}
    >
      <div className="mb-3 flex items-start gap-2 rounded-lg border border-border bg-list px-3 py-2 text-xs text-fg-muted">
        <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-fg-subtle" />
        <span>
          Windows will ask you to approve this one action in a system prompt. Nexus Console itself
          keeps running without administrator rights.
        </span>
      </div>
      <p className="text-sm text-fg-muted">
        Approve to {VERBS[request.action]} <span className="font-mono text-fg">{request.name}</span>
        .
      </p>
      {error && (
        <p className="mt-3 rounded-md bg-danger-soft px-3 py-2 text-sm text-danger" role="alert">
          {error}
        </p>
      )}
      <div className="mt-4 flex justify-end gap-2">
        <Button variant="secondary" size="sm" onClick={close} disabled={elevate.isPending}>
          Cancel
        </Button>
        <Button size="sm" disabled={elevate.isPending} onClick={() => void approve()}>
          {elevate.isPending && <Spinner className="h-3.5 w-3.5 text-current" />}
          Approve with UAC…
        </Button>
      </div>
    </Dialog>
  );
};
