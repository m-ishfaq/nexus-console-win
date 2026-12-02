import { useState } from 'react';
import { Play, Plus } from 'lucide-react';
import { toast } from 'sonner';
import {
  useCreateProfile,
  useDeleteProfile,
  useProfiles,
  useStartProfile,
  useStopPreview,
  useStopProfile,
  useUpdateProfile,
} from '../../api/useProfiles';
import { useProjectRuns, useProjects } from '@/features/projects/api/useProjects';
import { useServices } from '@/shared/brew';
import { confirmBulk } from '@/shared/tauri/confirm';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { EmptyState } from '@/shared/ui/EmptyState';
import { ErrorPanel } from '@/shared/ui/ErrorPanel';
import { Spinner } from '@/shared/ui/Spinner';
import { ProfileCard } from '../../components/ProfileCard';
import { ProfileEditor } from '../../components/ProfileEditor';
import { StopProfileDialog } from '../../components/StopProfileDialog';
import type { Profile, ProfileInput, ProfileRun } from '../../api/profiles.schema';

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

/** Startup profiles: a name, projects, the services they need, ordering between
 * profiles, and what to open once everything is up. Starting, stopping, service
 * checks and the editor/browser launches all happen in Rust. */
export const ProfilesPage = () => {
  const profiles = useProfiles();
  const projects = useProjects();
  const runs = useProjectRuns();
  const servicesQuery = useServices();
  const create = useCreateProfile();
  const update = useUpdateProfile();
  const remove = useDeleteProfile();
  const start = useStartProfile();
  const stop = useStopProfile();

  const [editor, setEditor] = useState<
    { mode: 'create' } | { mode: 'edit'; profile: Profile } | null
  >(null);
  const [lastRun, setLastRun] = useState<{ name: string; run: ProfileRun; verb: string } | null>(
    null,
  );
  const [stopping, setStopping] = useState<Profile | null>(null);
  const preview = useStopPreview(stopping?.id ?? null);

  const rows = profiles.data ?? [];
  const services = (servicesQuery.data ?? [])
    .map((service) => ({ name: service.name, running: service.status === 'started' }))
    .sort((a, b) => a.name.localeCompare(b.name));

  const runPort = (path: string) => runs.data?.find((run) => run.path === path)?.port ?? null;
  const dependencyName = (id: string) => rows.find((profile) => profile.id === id)?.name ?? id;

  const runningCount = rows.filter((profile) => profile.running).length;
  const autoStartCount = rows.filter((profile) => profile.autoStart).length;
  const linkedProjects = new Set(rows.flatMap((profile) => profile.projects)).size;
  const linkedServices = new Set(rows.flatMap((profile) => profile.services)).size;

  const save = (input: ProfileInput) => {
    const options = {
      onSuccess: () => setEditor(null),
    };
    if (editor?.mode === 'edit') {
      update.mutate({ id: editor.profile.id, input }, options);
    } else {
      create.mutate(input, options);
    }
  };

  const applyRun = (profile: Profile, result: ProfileRun, verb: string) => {
    setLastRun({ name: profile.name, run: result, verb });
    const parts: string[] = [];
    if (result.done.length > 0) parts.push(`${result.done.length} project(s)`);
    if (result.servicesStarted.length > 0)
      parts.push(`service(s) started: ${result.servicesStarted.join(', ')}`);
    if (result.servicesStopped.length > 0)
      parts.push(`service(s) stopped: ${result.servicesStopped.join(', ')}`);
    if (result.servicesKept.length > 0)
      parts.push(`left running: ${result.servicesKept.join(', ')}`);
    if (result.openedUrl) parts.push(result.openedUrl);
    if (result.failed.length > 0) parts.push(`${result.failed.length} failed`);
    toast.success(`“${profile.name}” ${verb}`, {
      description: parts.join(' · ') || undefined,
    });
  };

  const toggle = (profile: Profile) => {
    if (profile.running) {
      // Stopping opens the dialog first: the user decides whether the services
      // this profile started go down with it.
      setStopping(profile);
      return;
    }
    start.mutate(
      { id: profile.id },
      { onSuccess: (result) => applyRun(profile, result, 'started') },
    );
  };

  const confirmStop = (stopServices: boolean) => {
    if (!stopping) return;
    stop.mutate(
      { id: stopping.id, stopServices, confirmed: stopServices },
      {
        onSuccess: (result) => {
          applyRun(stopping, result, 'stopped');
          setStopping(null);
        },
      },
    );
  };

  const onDelete = async (profile: Profile) => {
    const confirmed = await confirmBulk({
      title: `Delete “${profile.name}”?`,
      message:
        'Only the saved profile is removed — its projects, services and any running processes stay exactly as they are. This cannot be undone.',
      action: 'Delete profile',
      destructive: true,
    });
    if (confirmed) remove.mutate({ id: profile.id });
  };

  const busy = start.isPending || stop.isPending;
  const saving = create.isPending || update.isPending;

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <Play className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Profiles</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">
              {profiles.isPending
                ? 'Reading profiles…'
                : `${rows.length} profile${rows.length === 1 ? '' : 's'} · ${runningCount} running · services first, then projects in order`}
            </p>
          </div>
        </div>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => setEditor(editor ? null : { mode: 'create' })}
        >
          <Plus className="h-3.5 w-3.5" />
          New profile
        </Button>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Profiles
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{rows.length}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Running
            </dt>
            <dd className="text-sm font-semibold text-running tabular-nums">{runningCount}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Projects
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{linkedProjects}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Services
            </dt>
            <dd className="text-sm font-semibold text-accent-2 tabular-nums">{linkedServices}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Auto-start
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">{autoStartCount}</dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          A profile starts services and projects in order — stopping asks first.
        </p>
      </div>

      <div className="min-h-0 flex-1 space-y-4 overflow-auto p-6">
        {editor && (
          <ProfileEditor
            key={editor.mode === 'edit' ? editor.profile.id : 'new'}
            mode={editor.mode}
            initial={editor.mode === 'edit' ? editor.profile : undefined}
            projects={projects}
            profiles={rows}
            services={services}
            saving={saving}
            onCancel={() => setEditor(null)}
            onSubmit={save}
          />
        )}

        {lastRun && (lastRun.run.failed.length > 0 || lastRun.run.warnings.length > 0) && (
          <section className="rounded-xl border border-border bg-paper px-4 py-3 text-sm shadow-card">
            <p className="text-fg">
              “{lastRun.name}” {lastRun.verb}
              {lastRun.run.servicesRunning.length > 0 &&
                ` · already running: ${lastRun.run.servicesRunning.join(', ')}`}
            </p>
            {lastRun.run.failed.length > 0 && (
              <ul className="mt-1 space-y-0.5">
                {lastRun.run.failed.map((failure) => (
                  <li key={failure} className="text-xs text-danger">
                    {failure}
                  </li>
                ))}
              </ul>
            )}
            {lastRun.run.warnings.length > 0 && (
              <ul className="mt-1 space-y-0.5">
                {lastRun.run.warnings.map((warning) => (
                  <li key={warning} className="text-xs text-fg-muted">
                    {warning}
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}

        <section className="overflow-hidden rounded-xl border border-border bg-paper shadow-card">
          {!profiles.isPending && rows.length > 0 && (
            <div className="flex items-center justify-between gap-3 border-b border-border bg-list/30 px-4 py-2">
              <h2 className="text-[10.5px] font-medium tracking-wider text-fg-subtle uppercase">
                Startup profiles
              </h2>
              <span className="text-[11px] text-fg-subtle tabular-nums">
                {runningCount} of {rows.length} running
              </span>
            </div>
          )}
          {profiles.isPending ? (
            <div className="flex items-center gap-2 px-4 py-6 text-sm text-fg-muted">
              <Spinner /> Reading profiles…
            </div>
          ) : profiles.isError ? (
            <div className="p-4">
              <ErrorPanel
                error={profiles.error}
                fallback="Could not read profiles"
                onRetry={() => void profiles.refetch()}
              />
            </div>
          ) : rows.length === 0 ? (
            <EmptyState
              icon={<Play className="h-8 w-8" />}
              title="No profiles yet"
              description="A profile starts services and a group of projects in one go — then optionally opens your editor and the site."
            />
          ) : (
            <ul>
              {rows.map((profile) => (
                <ProfileCard
                  key={profile.id}
                  profile={profile}
                  projects={projects}
                  services={services}
                  dependencyName={dependencyName}
                  runPort={runPort}
                  busy={busy}
                  onToggle={() => toggle(profile)}
                  onEdit={() => setEditor({ mode: 'edit', profile })}
                  onDelete={() => void onDelete(profile)}
                />
              ))}
            </ul>
          )}
        </section>

        <p className={cn('text-xs text-fg-subtle', rows.length > 0 && 'pl-1')}>
          Stopping asks first, and a service is only stopped when this profile started it and no
          other running profile is using it — two Laravel profiles can share one MySQL.
        </p>

        {stopping && (
          <StopProfileDialog
            profile={stopping}
            preview={preview.data}
            pending={stop.isPending}
            error={
              preview.isError
                ? preview.error instanceof Error
                  ? preview.error.message
                  : 'Could not check this profile\u2019s services'
                : null
            }
            onCancel={() => setStopping(null)}
            onConfirm={confirmStop}
          />
        )}
      </div>
    </div>
  );
};
