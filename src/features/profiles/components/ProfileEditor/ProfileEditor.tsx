import { useState, type ReactNode } from 'react';
import { Code2, Globe2, Server, Layers, TerminalSquare } from 'lucide-react';
import { Button } from '@/shared/ui/Button';
import type { ProjectRecord } from '@/shared/state/projectsSlice';
import type { Profile, ProfileInput } from '../../api/profiles.schema';

/** Editors the launcher knows. The id is what Rust validates against. */
const EDITORS: { id: string; label: string }[] = [
  { id: 'vscode', label: 'VS Code' },
  { id: 'cursor', label: 'Cursor' },
  { id: 'qoder', label: 'Qoder' },
];

const Checkbox = ({
  checked,
  label,
  hint,
  disabled,
  onChange,
}: {
  checked: boolean;
  label: string;
  hint?: string;
  disabled?: boolean;
  onChange: () => void;
}) => (
  <label
    className={`flex items-start gap-2 rounded-md px-2 py-1 text-sm ${
      disabled ? 'cursor-default opacity-60' : 'cursor-pointer hover:bg-list'
    }`}
  >
    <input
      type="checkbox"
      checked={checked}
      disabled={disabled}
      onChange={onChange}
      className="mt-0.5"
    />
    <span className={disabled ? 'text-fg-subtle' : 'text-fg'}>
      {label}
      {hint && <span className="ml-1 text-xs text-fg-subtle">{hint}</span>}
    </span>
  </label>
);

const Fieldset = ({
  icon,
  title,
  hint,
  children,
}: {
  icon: ReactNode;
  title: string;
  hint?: string;
  children: ReactNode;
}) => (
  <fieldset className="rounded-lg border border-border">
    <legend className="ml-2 flex items-center gap-1.5 px-1 text-xs font-medium text-fg">
      {icon}
      {title}
    </legend>
    {hint && <p className="px-3 pb-1 text-[11px] text-fg-subtle">{hint}</p>}
    <div className="p-2">{children}</div>
  </fieldset>
);

/** Create/edit form for one profile. Everything a profile can do is chosen
 * here: projects, services to bring up, dependencies, and whether to open an
 * editor and the browser once it has started. */
export const ProfileEditor = ({
  mode,
  initial,
  projects,
  profiles,
  services,
  saving,
  onCancel,
  onSubmit,
}: {
  mode: 'create' | 'edit';
  initial?: Profile;
  projects: ProjectRecord[];
  profiles: Profile[];
  services: { name: string; running: boolean }[];
  saving: boolean;
  onCancel: () => void;
  onSubmit: (input: ProfileInput) => void;
}) => {
  const [name, setName] = useState(initial?.name ?? '');
  const [projectPaths, setProjectPaths] = useState<string[]>(initial?.projects ?? []);
  const [serviceNames, setServiceNames] = useState<string[]>(initial?.services ?? []);
  const [dependencies, setDependencies] = useState<string[]>(initial?.dependencies ?? []);
  const [openInIde, setOpenInIde] = useState(initial?.openInIde ?? false);
  const [ide, setIde] = useState<string>(initial?.ide ?? 'vscode');
  const [openInBrowser, setOpenInBrowser] = useState(initial?.openInBrowser ?? false);
  const [openInTerminal, setOpenInTerminal] = useState(initial?.openInTerminal ?? false);
  const [autoStart, setAutoStart] = useState(initial?.autoStart ?? false);

  const toggle = (list: string[], value: string) =>
    list.includes(value) ? list.filter((item) => item !== value) : [...list, value];

  const canSubmit = name.trim() !== '' && projectPaths.length > 0 && !saving;

  return (
    <section className="rounded-xl border border-border bg-paper">
      <header className="border-b border-border px-4 py-3">
        <h2 className="text-sm font-semibold text-fg">
          {mode === 'create' ? 'New profile' : `Edit “${initial?.name ?? ''}”`}
        </h2>
        <p className="text-xs text-fg-muted">
          Starting this profile brings up its services, then its projects in order.
        </p>
      </header>

      <div className="space-y-3 p-4">
        <label className="block">
          <span className="text-xs text-fg-subtle">Name</span>
          <input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="Full stack"
            className="mt-1 w-full rounded-lg border border-border bg-paper px-3 py-1.5 text-sm text-fg outline-none placeholder:text-fg-subtle focus:ring-2 focus:ring-accent"
          />
        </label>

        <Fieldset icon={<Layers className="h-3.5 w-3.5 text-fg-subtle" />} title="Projects">
          {projects.length === 0 ? (
            <p className="px-2 py-1 text-sm text-fg-muted">
              Add projects on the Projects tab first.
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-x-4 sm:grid-cols-2">
              {projects.map((project) => (
                <Checkbox
                  key={project.path}
                  checked={projectPaths.includes(project.path)}
                  disabled={project.missing === true}
                  label={project.name}
                  hint={project.missing ? 'folder missing' : (project.kind ?? undefined)}
                  onChange={() => setProjectPaths((list) => toggle(list, project.path))}
                />
              ))}
            </div>
          )}
        </Fieldset>

        <Fieldset
          icon={<Server className="h-3.5 w-3.5 text-fg-subtle" />}
          title="Services to start first"
          hint="Only started when they are not already running. They stay running when the profile stops."
        >
          {services.length === 0 ? (
            <p className="px-2 py-1 text-sm text-fg-muted">
              No services reported by this machine right now.
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-x-4 sm:grid-cols-2">
              {services.map((service) => (
                <Checkbox
                  key={service.name}
                  checked={serviceNames.includes(service.name)}
                  label={service.name}
                  hint={service.running ? 'running' : undefined}
                  onChange={() => setServiceNames((list) => toggle(list, service.name))}
                />
              ))}
            </div>
          )}
        </Fieldset>

        {profiles.filter((profile) => profile.id !== initial?.id).length > 0 && (
          <Fieldset
            icon={<Layers className="h-3.5 w-3.5 text-fg-subtle" />}
            title="Start after (optional)"
            hint="Those profiles start first, including their own dependencies."
          >
            <div className="grid grid-cols-1 gap-x-4 sm:grid-cols-2">
              {profiles
                .filter((profile) => profile.id !== initial?.id)
                .map((profile) => (
                  <Checkbox
                    key={profile.id}
                    checked={dependencies.includes(profile.id)}
                    label={profile.name}
                    onChange={() => setDependencies((list) => toggle(list, profile.id))}
                  />
                ))}
            </div>
          </Fieldset>
        )}

        <Fieldset
          icon={<Code2 className="h-3.5 w-3.5 text-fg-subtle" />}
          title="After starting"
          hint="Applied to the first project in this profile."
        >
          <div className="flex flex-wrap items-center gap-4 px-2 py-1">
            <label className="flex items-center gap-2 text-sm text-fg">
              <input
                type="checkbox"
                checked={openInIde}
                onChange={() => setOpenInIde((open) => !open)}
              />
              Open in editor
              <select
                value={ide}
                disabled={!openInIde}
                onChange={(event) => setIde(event.target.value)}
                aria-label="Editor"
                className="rounded-md border border-border bg-paper px-2 py-1 text-xs text-fg disabled:opacity-50"
              >
                {EDITORS.map((editor) => (
                  <option key={editor.id} value={editor.id}>
                    {editor.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex items-center gap-2 text-sm text-fg">
              <input
                type="checkbox"
                checked={openInBrowser}
                onChange={() => setOpenInBrowser((open) => !open)}
              />
              <Globe2 className="h-3.5 w-3.5 text-fg-subtle" aria-hidden />
              Open dev server in browser
            </label>
            <label className="flex items-center gap-2 text-sm text-fg">
              <input
                type="checkbox"
                checked={openInTerminal}
                onChange={() => setOpenInTerminal((open) => !open)}
              />
              <TerminalSquare className="h-3.5 w-3.5 text-fg-subtle" aria-hidden />
              Open a separate cmd window
            </label>
          </div>
        </Fieldset>

        <Fieldset
          icon={<Layers className="h-3.5 w-3.5 text-fg-subtle" />}
          title="When Nexus starts"
        >
          <Checkbox
            checked={autoStart}
            label="Start this profile when Nexus launches"
            hint="once, after the window opens"
            onChange={() => setAutoStart((value) => !value)}
          />
        </Fieldset>

        <div className="flex items-center gap-2">
          <Button
            size="sm"
            disabled={!canSubmit}
            onClick={() =>
              onSubmit({
                name,
                projects: projectPaths,
                dependencies,
                services: serviceNames,
                openInIde,
                ide: openInIde ? ide : null,
                openInBrowser,
                openInTerminal,
                autoStart,
              })
            }
          >
            {saving ? 'Saving…' : mode === 'create' ? 'Save profile' : 'Save changes'}
          </Button>
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
        </div>
      </div>
    </section>
  );
};
