import { useState } from 'react';
import { FolderTree, Sparkles, Trash2 } from 'lucide-react';
import { SegmentedControl } from '@/shared/ui/SegmentedControl';
import { TempCleanupPanel } from '../../components/TempCleanupPanel/TempCleanupPanel';
import { FileBrowserPanel } from './FileBrowserPanel';

const TABS = [
  { value: 'browse', label: 'Browse' },
  { value: 'temp', label: 'Temp cleanup' },
] as const;

type FilesTab = (typeof TABS)[number]['value'];

/** One page for storage: browse every attached drive like Explorer, or switch
 * to the temp cleaner that already lives behind the app lock. */
export const FilesPage = () => {
  const [tab, setTab] = useState<FilesTab>('browse');

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-paper/50 px-6 py-4 backdrop-blur-xl">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent shadow-xs">
            <FolderTree className="h-5 w-5" aria-hidden />
          </span>
          <div className="min-w-0">
            <h1 className="text-lg font-semibold tracking-tight text-fg">Files</h1>
            <p className="truncate text-sm text-fg-muted">
              Every attached drive, in one place — deletes go to the Recycle Bin
            </p>
          </div>
        </div>
        <SegmentedControl value={tab} options={TABS} onChange={setTab} ariaLabel="Files view" />
      </header>

      {tab === 'browse' ? (
        <FileBrowserPanel />
      ) : (
        <>
          <div className="flex items-center gap-2 border-b border-border bg-paper px-6 py-2 text-[11px] text-fg-subtle">
            <Trash2 className="h-3.5 w-3.5 text-warn" />
            Temp cleanup deletes only inside the temp folders it lists. Prefer Browse when you need
            to inspect a file first.
            <Sparkles className="ml-auto h-3.5 w-3.5 text-accent" aria-hidden />
          </div>
          <TempCleanupPanel />
        </>
      )}
    </div>
  );
};
