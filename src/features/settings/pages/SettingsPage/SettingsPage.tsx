import { Activity, Check, Keyboard, Palette, Timer, Wand2 } from 'lucide-react';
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
import { Button } from '@/shared/ui/Button';
import { SegmentedControl } from '@/shared/ui/SegmentedControl';
import { ConfigBackupSection } from '@/features/settings/components/ConfigBackupSection';
import { FeaturePicker } from '@/features/settings/components/FeaturePicker';
import { HomebrewStatusCard } from '@/features/settings/components/HomebrewStatusCard';
import { ManagedServicesEditor } from '@/features/settings/components/ManagedServicesEditor';
import { SettingsRow, SettingsSection } from '@/features/settings/components/SettingsSection';
import { AutomationCard } from '@/features/archiver/components/AutomationCard';
import { POLL_OPTIONS, THEME_OPTIONS, LAYOUT_OPTIONS } from './SettingsPage.config';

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
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-fg">Settings</h1>
          <p className="text-sm text-fg-muted tabular-nums">
            Features, appearance, refresh cadence and background jobs
            <span className="text-fg-subtle">
              {' '}
              · {enabledModules.length} of {MODULES.filter((m) => !m.hiddenFromNav).length} features
              on
            </span>
          </p>
        </div>
        <p className="flex items-center gap-1.5 rounded-full border border-border bg-paper px-2.5 py-1 text-xs text-fg-muted">
          <Check className="h-3.5 w-3.5 text-running" aria-hidden />
          Saved automatically
        </p>
      </header>

      <div className="min-h-0 flex-1 overflow-auto">
        <div className="mx-auto flex w-full max-w-[86rem] flex-col gap-4 p-6 xl:gap-6 xl:p-8">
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

          <div className="grid grid-cols-1 items-start gap-4 xl:grid-cols-2 xl:gap-6">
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

            <SettingsSection
              icon={Keyboard}
              title="Shortcuts & drafts"
              description="Keys that work anywhere, and the Notepad drafts kept on this machine."
            >
              <div className="divide-y divide-border">
                {[
                  ['Ctrl + `', 'Show or hide the terminal panel'],
                  ['Ctrl + Shift + `', 'Maximize or restore the terminal'],
                  ['Ctrl + Shift + Q', 'Quit Nexus completely (the window X only hides it)'],
                  ['Ctrl + N / Ctrl + W', 'Notepad: new tab / close tab'],
                  ['Ctrl + Tab', 'Notepad: next tab (Shift for previous)'],
                  ['Ctrl + S / Ctrl + O', 'Notepad: save / open files'],
                  ['Ctrl + Z / Ctrl + Y', 'Notepad: undo / redo'],
                  ['Ctrl + F', 'Notepad: find and replace'],
                  ['Cmd + 1…9 / Cmd + ,', 'Jump to a tab / open Settings (macOS builds)'],
                ].map(([keys, what]) => (
                  <div
                    key={keys}
                    className="flex flex-wrap items-center justify-between gap-2 py-2"
                  >
                    <span className="flex items-center gap-2 text-sm text-fg">
                      <kbd className="rounded bg-list px-1.5 py-0.5 font-mono text-xs">{keys}</kbd>
                      <span className="text-fg-muted">{what}</span>
                    </span>
                  </div>
                ))}
                <SettingsRow
                  label="Notepad drafts"
                  description={
                    drafts.length === 0
                      ? 'No open documents.'
                      : `${drafts.length} open tab${drafts.length === 1 ? '' : 's'} · ${unsavedDrafts} unsaved · kept on disk until you save or close them.`
                  }
                  control={
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={drafts.length === 0}
                      onClick={() => void clearDrafts()}
                    >
                      Close all drafts
                    </Button>
                  }
                />
              </div>
            </SettingsSection>

            <HomebrewStatusCard />

            <ManagedServicesEditor />

            <ConfigBackupSection />
          </div>
        </div>
      </div>
    </div>
  );
};
