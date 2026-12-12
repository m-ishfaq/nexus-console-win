import { useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  HardDrive,
  Info,
  Lock,
  RefreshCw,
  Trash2,
} from 'lucide-react';
import { toast } from 'sonner';
import { cn } from '@/shared/lib/cn';
import { formatBytes } from '@/shared/lib/format';
import { IpcError } from '@/shared/tauri';
import { Button } from '@/shared/ui/Button';
import { Checkbox } from '@/shared/ui/Checkbox';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { SegmentedControl } from '@/shared/ui/SegmentedControl';
import { Spinner } from '@/shared/ui/Spinner';
import { useTempClean, useTempScan } from '../../api/temp';
import type { FixedDrive, TempCleanReport, TempLocation } from '../../api/temp.schema';

const AGE_OPTIONS = [
  { value: '0', label: 'Everything' },
  { value: '86400', label: 'Older than 1 day' },
  { value: '604800', label: 'Older than 7 days' },
] as const;

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

const DriveRow = ({ drive }: { drive: FixedDrive }) => {
  const used = Math.max(0, drive.totalBytes - drive.freeBytes);
  const percent = drive.totalBytes > 0 ? Math.round((used / drive.totalBytes) * 100) : 0;
  return (
    <li className="flex flex-wrap items-center gap-3 border-b border-border px-4 py-3 last:border-0">
      <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-list text-fg-muted ring-1 ring-border">
        <HardDrive className="h-4 w-4" aria-hidden />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-baseline gap-2">
          <span className="text-sm font-medium text-fg">{drive.letter}</span>
          {drive.label && <span className="truncate text-xs text-fg-muted">{drive.label}</span>}
        </div>
        <div className="mt-1.5 h-1.5 w-full max-w-md overflow-hidden rounded-full bg-list">
          <div
            className={cn('h-full rounded-full', percent >= 90 ? 'bg-danger' : 'bg-accent')}
            style={{ width: `${percent}%` }}
          />
        </div>
      </div>
      <p className="text-xs text-fg-muted tabular-nums">
        {formatBytes(drive.freeBytes)} free of {formatBytes(drive.totalBytes)}
      </p>
    </li>
  );
};

const LocationRow = ({
  location,
  checked,
  onToggle,
}: {
  location: TempLocation;
  checked: boolean;
  onToggle: (next: boolean) => void;
}) => {
  const selectable = location.accessible && location.files > 0;
  return (
    <li
      className={cn(
        'flex flex-wrap items-center gap-3 border-b border-border px-4 py-3 transition-colors last:border-0',
        selectable && 'hover:bg-list/30',
      )}
    >
      <Checkbox
        checked={checked}
        disabled={!selectable}
        onChange={onToggle}
        ariaLabel={`Clean ${location.label}`}
      />
      <span
        aria-hidden
        className={cn(
          'flex h-9 w-9 shrink-0 items-center justify-center rounded-lg ring-1',
          location.accessible
            ? 'bg-warn-soft text-warn ring-warn/20'
            : 'bg-list text-fg-subtle ring-border',
        )}
      >
        {location.accessible ? <FolderOpen className="h-4 w-4" /> : <Lock className="h-4 w-4" />}
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-sm font-medium text-fg">{location.label}</span>
          {location.drive && (
            <span className="rounded-full bg-list px-2 py-0.5 text-[11px] text-fg-subtle">
              {location.drive}
            </span>
          )}
          <span className="rounded-full bg-list px-2 py-0.5 text-[11px] text-fg-subtle">
            {location.kind}
          </span>
          {!location.accessible && (
            <span className="flex items-center gap-1 rounded-full bg-danger-soft px-2 py-0.5 text-[11px] text-danger">
              <Lock className="h-3 w-3" /> unreadable
            </span>
          )}
        </div>
        <p className="mt-0.5 truncate font-mono text-xs text-fg-muted">{location.path}</p>
        {location.note && (
          <p className="mt-1 flex items-start gap-1.5 text-xs text-fg-subtle">
            <Info className="mt-0.5 h-3 w-3 shrink-0" /> {location.note}
          </p>
        )}
      </div>
      <div className="text-right">
        <p className="text-sm font-semibold text-fg tabular-nums">
          {location.accessible ? formatBytes(location.bytes) : '—'}
        </p>
        <p className="text-[11px] text-fg-subtle tabular-nums">
          {location.accessible
            ? `${location.files} file${location.files === 1 ? '' : 's'}`
            : 'access denied'}
        </p>
      </div>
    </li>
  );
};

const ReportBanner = ({ report }: { report: TempCleanReport }) => (
  <div className="rounded-xl border border-running/30 bg-running-soft/50 px-4 py-3">
    <p className="flex items-center gap-2 text-sm font-medium text-fg">
      <CheckCircle2 className="h-4 w-4 text-running" />
      Freed {formatBytes(report.freedBytes)} · {report.removedFiles} file
      {report.removedFiles === 1 ? '' : 's'} removed
    </p>
    <p className="mt-1 text-xs text-fg-muted">
      {report.cleanedLabels.length} temp folder{report.cleanedLabels.length === 1 ? '' : 's'}{' '}
      cleaned.
      {report.skippedRecent > 0 && ` ${report.skippedRecent} too new.`}
      {report.skippedLocked > 0 && ` ${report.skippedLocked} in use or access denied.`}
      {report.unreadableFolders > 0 && ` ${report.unreadableFolders} folder(s) unreadable.`}
    </p>
    {report.errors.length > 0 && (
      <ul className="mt-1 space-y-0.5 text-xs text-warn">
        {report.errors.map((error) => (
          <li key={error}>{error}</li>
        ))}
      </ul>
    )}
  </div>
);

/** The temp cleaner, embedded inside the Files page. It keeps its own scan so
 * opening the tab always measures the current state, and the Rust command still
 * owns the age filter, the lock gate and the native confirmation. */
export const TempCleanupPanel = () => {
  const { data, isPending, isError, error, refetch, isFetching } = useTempScan();
  const clean = useTempClean();
  const [selected, setSelected] = useState<string[]>([]);
  const [age, setAge] = useState<string>('86400');
  const [lastReport, setLastReport] = useState<TempCleanReport | null>(null);

  const locations = data?.locations ?? [];
  const selectableIds = locations
    .filter((location) => location.accessible && location.files > 0)
    .map((location) => location.id);
  // A refresh can remove a folder; never keep a stale id selected.
  const chosen = selected.filter((id) => selectableIds.includes(id));
  const allSelected = selectableIds.length > 0 && chosen.length === selectableIds.length;
  const ordered = [...locations].sort(
    (a, b) => b.bytes - a.bytes || a.label.localeCompare(b.label),
  );
  const unreadable = locations.filter((location) => !location.accessible).length;
  const drives = data?.drives ?? [];

  const toggle = (id: string, next: boolean) =>
    setSelected((prev) =>
      next ? [...new Set([...prev, id])] : prev.filter((candidate) => candidate !== id),
    );

  const runClean = () => {
    if (chosen.length === 0) return;
    clean.mutate(
      { ids: chosen, minAgeSecs: Number(age) },
      {
        onSuccess: (report) => {
          setLastReport(report);
          setSelected([]);
          toast.success(
            `Freed ${formatBytes(report.freedBytes)} from ${report.removedFiles} file${
              report.removedFiles === 1 ? '' : 's'
            }`,
          );
        },
        onError: (e) => {
          if (e instanceof IpcError && e.kind === 'cancelled') return;
          toast.error(e instanceof Error ? e.message : 'Could not clean the temp folders');
        },
      },
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Drives
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{drives.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Temp folders
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{locations.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Reclaimable
            </dt>
            <dd className="text-sm font-semibold text-warn tabular-nums">
              {formatBytes(data?.totalBytes ?? 0)}
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Files
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">
              {(data?.totalFiles ?? 0).toLocaleString()}
            </dd>
          </div>
          {unreadable > 0 && (
            <div className={statCard}>
              <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                Unreadable
              </dt>
              <dd className="text-sm font-semibold text-danger tabular-nums">{unreadable}</dd>
            </div>
          )}
        </dl>
        <div className="flex items-center gap-2">
          <p className="hidden text-[11px] text-fg-subtle lg:block">
            {data ? `Scanned in ${(data.scannedMs / 1000).toFixed(1)} s` : 'Scanning…'}
          </p>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void refetch()}
            disabled={isFetching}
          >
            <RefreshCw className={cn('h-3.5 w-3.5', isFetching && 'animate-spin')} /> Refresh
          </Button>
        </div>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        {isPending ? (
          <div className="flex h-40 items-center justify-center">
            <Spinner />
          </div>
        ) : isError ? (
          <ErrorPanel
            error={error}
            fallback="Could not scan temp folders"
            onRetry={() => void refetch()}
          />
        ) : (
          <>
            {data?.warning && (
              <p className="flex items-start gap-2 rounded-xl border border-warn/30 bg-warn-soft/50 px-4 py-3 text-sm text-fg">
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-warn" />
                {data.warning}
              </p>
            )}

            {lastReport && <ReportBanner report={lastReport} />}

            <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border bg-paper px-4 py-3 shadow-card">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-xs text-fg-muted">Keep files newer than</span>
                <SegmentedControl
                  value={age}
                  options={AGE_OPTIONS}
                  onChange={setAge}
                  ariaLabel="Minimum age of files to delete"
                />
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setSelected(allSelected ? [] : selectableIds)}
                  disabled={selectableIds.length === 0}
                >
                  {allSelected ? 'Deselect all' : 'Select all'}
                </Button>
                <Button
                  variant="danger"
                  size="sm"
                  onClick={runClean}
                  disabled={chosen.length === 0 || clean.isPending}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {clean.isPending
                    ? 'Cleaning…'
                    : `Clean selected${chosen.length > 0 ? ` (${chosen.length})` : ''}`}
                </Button>
              </div>
            </div>

            {locations.length === 0 ? (
              <div className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                <EmptyState
                  icon={<Trash2 className="h-8 w-8" />}
                  title="No temp folders found"
                  description="Windows did not report a Temp or tmp folder on the fixed drives it can see."
                />
              </div>
            ) : (
              <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                <div className="flex items-center justify-between border-b border-border bg-list/30 px-4 py-2">
                  <h2 className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                    Temp folders
                  </h2>
                  <span className="text-[11px] text-fg-subtle tabular-nums">
                    {selectableIds.length} selectable · {chosen.length} selected
                  </span>
                </div>
                <ul>
                  {ordered.map((location) => (
                    <LocationRow
                      key={location.id}
                      location={location}
                      checked={chosen.includes(location.id)}
                      onToggle={(next) => toggle(location.id, next)}
                    />
                  ))}
                </ul>
              </section>
            )}

            {drives.length > 0 && (
              <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
                <div className="flex items-center justify-between border-b border-border bg-list/30 px-4 py-2">
                  <h2 className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                    Fixed drives
                  </h2>
                  <span className="text-[11px] text-fg-subtle">Local disks only</span>
                </div>
                <ul>
                  {drives.map((drive) => (
                    <DriveRow key={drive.letter} drive={drive} />
                  ))}
                </ul>
              </section>
            )}

            <p className="flex items-start gap-1.5 text-xs text-fg-muted">
              <Info className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              Nexus deletes only inside the folders listed above; the folders themselves stay.
              Jumps/symlinks, Nexus&apos;s own temp entries, files opened in another app, and files
              newer than the chosen age are skipped. Cleaning temp files frees disk space — it does
              not make the machine faster.
            </p>
          </>
        )}
      </div>
    </div>
  );
};
