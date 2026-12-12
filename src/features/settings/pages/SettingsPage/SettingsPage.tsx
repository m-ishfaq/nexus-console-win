import { Activity, Check, Keyboard, Palette, Settings2, Timer, Wand2 } from 'lucide-react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import {
  setTheme,
  setLayout,
  setEnabledModules,
  setPollInterval,
} from '@/shared/state/settingsSlice';
import { MODULES, useEnabledModules, useModuleEnabled } from '@/shared/modules';
import { hydrateNotepad, isDirty } from '@/shared/state/notepadSlice';
import { confirmBulk } from '@/shared/tauri';
import { cn } from '@/shared/lib/cn';
import { Button } from '@/shared/ui/Button';
import { SegmentedControl } from '@/shared/ui/SegmentedControl';
import { AppLockSection } from '@/features/settings/components/AppLockSection';
import { ConfigBackupSection } from '@/features/settings/components/ConfigBackupSection';
import { FeaturePicker } from '@/features/settings/components/FeaturePicker';
import { HomebrewStatusCard } from '@/features/settings/components/HomebrewStatusCard';
import { ManagedServicesEditor } from '@/features/settings/components/ManagedServicesEditor';
import { SettingsRow, SettingsSection } from '@/features/settings/components/SettingsSection';
import { AutomationCard } from '@/features/archiver/components/AutomationCard';
import { POLL_OPTIONS, THEME_OPTIONS, LAYOUT_OPTIONS } from './SettingsPage.config';

const statCard =
  'flex items-baseline gap-1.5 rounded-lg border border-border/70 bg-list/30 px-2.5 py-1';

const GLOBAL_SHORTCUTS: [string, string][] = [
  ['Ctrl + `', 'Show or hide the terminal panel'],
  ['Ctrl + Shift + `', 'Maximize or restore the terminal'],
  ['Ctrl + Shift + Q', 'Quit Nexus completely (the window X only hides it)'],
  ['Ctrl + 1…9 / Ctrl + ,', 'Jump to a tab / open Settings (Cmd on macOS builds)'],
  ['Ctrl + F', "Focus the current page's search field, when it has one"],
];

const NOTEPAD_SHORTCUTS: [string, string][] = [
  ['Ctrl + N / Ctrl + W', 'New tab / close tab'],
  ['Ctrl + Tab', 'Next tab (Shift for previous)'],
  ['Ctrl + S / Ctrl + O', 'Save / open files'],
  ['Ctrl + Z / Ctrl + Y', 'Undo / redo'],
  ['Ctrl + F', 'Find and replace'],
];

const ShortcutGroup = ({ label, rows }: { label: string; rows: [string, string][] }) => (
  <div className="min-w-0">
    <p className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">{label}</p>
    <div className="mt-1.5 divide-y divide-border/70">
      {rows.map(([keys, what]) => (
        <div key={keys} className="flex flex-wrap items-center gap-x-2 gap-y-1 py-1.5">
          <kbd className="rounded border border-border bg-paper px-1.5 py-0.5 font-mono text-[10.5px] text-fg shadow-xs">
            {keys}
          </kbd>
          <span className="text-[11.5px] text-fg-muted">{what}</span>
        </div>
      ))}
    </div>
  </div>
);

/** One page, four job groups: what runs (Features), how it looks, how often it
 * refreshes, and the background jobs that touch your files. Every panel shares
 * `SettingsSection`, so the grid reads as one surface instead of loose boxes. */
export const SettingsPage = () => {
  const dispatch = useAppDispatch();
  const theme = useAppSelector((s) => s.settings.theme);
  const layout = useAppSelector((s) => s.settings.layout);
  const pollMs = useAppSelector((s) => s.settings.pollIntervalMs);
  const enabledModules = useEnabledModules();
  const doctorOn = useModuleEnabled('doctor');
  const claudeOn = useModuleEnabled('claude');

  const automationNeeds = [!doctorOn && 'Doctor', !claudeOn && 'Agents'].filter(
    (label): label is string => Boolean(label),
  );

  const drafts = useAppSelector((s) => s.notepad.docs);
  const unsavedDrafts = drafts.filter(isDirty).length;

  // `enabledModules` includes modules with no sidebar row; the header and the
  // band both talk about features the user can actually see and toggle.
  const visibleModules = MODULES.filter((m) => !m.hiddenFromNav);
  const enabledVisible = visibleModules.filter((m) => enabledModules.includes(m.id)).length;

  const clearDrafts = async () => {
    const confirmed = await confirmBulk({
      title: 'Close every Notepad draft?',
      message:
        'Tabs that were never saved to a file are discarded. Files on disk are not touched. This cannot be undone.',
      action: 'Discard drafts',
      destructive: true,
    }).catch(() => false);
    if (confirmed) dispatch(hydrateNotepad(null));
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <Settings2 className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Settings</h1>
            <p className="truncate text-sm text-fg-muted tabular-nums">
              Features, appearance, refresh cadence and background jobs
              <span className="text-fg-subtle">
                {' '}
                · {enabledVisible} of {visibleModules.length} features on
              </span>
            </p>
          </div>
        </div>
        <p className="flex items-center gap-1.5 rounded-full border border-border bg-paper px-2.5 py-1 text-xs text-fg-muted">
          <Check className="h-3.5 w-3.5 text-running" aria-hidden />
          Saved automatically
        </p>
      </header>

      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper px-6 py-2.5">
        <dl className="flex flex-wrap items-center gap-1.5">
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Features
            </dt>
            <dd className="text-sm font-semibold text-fg tabular-nums">
              {enabledVisible}
              <span className="text-fg-subtle">/{visibleModules.length}</span>
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Theme
            </dt>
            <dd className="text-sm font-semibold text-fg capitalize">{theme}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Layout
            </dt>
            <dd className="text-sm font-semibold text-fg capitalize">{layout}</dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Poll
            </dt>
            <dd className="text-sm font-semibold text-accent tabular-nums">
              {Math.round(pollMs / 1000)}s
            </dd>
          </div>
          <div className={statCard}>
            <dt className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
              Drafts
            </dt>
            <dd
              className={cn(
                'text-sm font-semibold tabular-nums',
                unsavedDrafts > 0 ? 'text-warn' : 'text-fg',
              )}
            >
              {drafts.length}
            </dd>
          </div>
        </dl>
        <p className="hidden text-[11px] text-fg-subtle lg:block">
          Every change is written to this machine immediately.
        </p>
      </div>

      <div className="min-h-0 flex-1 overflow-auto">
        <div className="flex w-full flex-col gap-4 p-6 xl:gap-5">
          {/* First, because it decides what the rest of the app even shows. */}
          <SettingsSection
            icon={Activity}
            title="Features"
            description="Turning a feature off stops its background work right away. Your data stays — managed services, archives and history are untouched."
          >
            <FeaturePicker
              value={enabledModules}
              onChange={(next) => dispatch(setEnabledModules(next))}
            />
          </SettingsSection>

          {/* Three compact cards share one row, so no column is left with a
              tall empty gutter beside it. Homebrew only renders on macOS. */}
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-3 xl:gap-5">
            <SettingsSection
              icon={Palette}
              title="Appearance"
              description="How Nexus Console looks on this machine."
            >
              <div className="divide-y divide-border">
                <SettingsRow
                  label="Theme"
                  description="Match your system, or force light or dark."
                  control={
                    <SegmentedControl
                      ariaLabel="Theme"
                      value={theme}
                      options={THEME_OPTIONS}
                      onChange={(v) => dispatch(setTheme(v))}
                    />
                  }
                />
                <SettingsRow
                  label="Service layout"
                  description="Cards or rows on the Services tab."
                  control={
                    <SegmentedControl
                      ariaLabel="Default layout"
                      value={layout}
                      options={LAYOUT_OPTIONS}
                      onChange={(v) => dispatch(setLayout(v))}
                    />
                  }
                />
              </div>
            </SettingsSection>

            <SettingsSection
              icon={Timer}
              title="Refresh cadence"
              description="How often open pages re-read services, ports and processes."
            >
              <div className="divide-y divide-border">
                <SettingsRow
                  label="Poll interval"
                  description="Faster updates cost more CPU; each page pauses while the window is hidden."
                  control={
                    <SegmentedControl
                      ariaLabel="Poll interval"
                      value={String(pollMs)}
                      options={POLL_OPTIONS}
                      onChange={(v) => dispatch(setPollInterval(Number(v)))}
                    />
                  }
                />
              </div>
            </SettingsSection>

            <SettingsSection
              icon={Wand2}
              title="Tray automation"
              description="Jobs the app runs on a schedule while it sits in the tray."
            >
              <AutomationCard />
              {automationNeeds.length > 0 && (
                <p className="mt-3 rounded-lg bg-list px-3 py-2 text-xs text-fg-muted">
                  Needs the {automationNeeds.join(' and ')} feature switched on above — the
                  scheduler skips a job whose feature is off.
                </p>
              )}
            </SettingsSection>

            <HomebrewStatusCard />
          </div>

          {/* Full-width so the long shortcut list can spread into columns
              instead of forcing the cards above it into a tall empty gutter. */}
          <SettingsSection
            icon={Keyboard}
            title="Shortcuts & drafts"
            description="Keys that work anywhere, and the Notepad drafts kept on this machine."
          >
            <div className="grid gap-x-6 gap-y-4 md:grid-cols-2 xl:grid-cols-3">
              <ShortcutGroup label="Global" rows={GLOBAL_SHORTCUTS} />
              <ShortcutGroup label="Notepad" rows={NOTEPAD_SHORTCUTS} />
              <div className="flex flex-col rounded-lg border border-border/60 bg-list/40 p-3">
                <p className="text-[10px] font-medium tracking-wider text-fg-subtle uppercase">
                  Drafts
                </p>
                <p className="mt-1 text-sm font-medium text-fg">Notepad drafts</p>
                <p className="mt-0.5 text-xs text-fg-muted">
                  {drafts.length === 0
                    ? 'No open documents.'
                    : `${drafts.length} open tab${drafts.length === 1 ? '' : 's'} · ${unsavedDrafts} unsaved · kept on disk until you save or close them.`}
                </p>
                <Button
                  variant="secondary"
                  size="sm"
                  className="mt-auto self-start"
                  disabled={drafts.length === 0}
                  onClick={() => void clearDrafts()}
                >
                  Close all drafts
                </Button>
              </div>
            </div>
          </SettingsSection>

          <AppLockSection />

          <ManagedServicesEditor />

          <ConfigBackupSection />
        </div>
      </div>
    </div>
  );
};
