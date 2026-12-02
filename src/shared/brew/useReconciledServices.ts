import { useMemo } from 'react';
import { useAppSelector } from '@/shared/state/hooks';
import { useAppContext } from '@/shared/tauri';
import { useServices } from './useServices';
import { reconcile } from './reconcile';

/** The Services-tab view model: managed registry + intent × live brew data. */
export function useReconciledServices() {
  const query = useServices();
  const { data: context } = useAppContext();
  const managed = useAppSelector((s) => s.serviceIntent.managed);
  const intent = useAppSelector((s) => s.serviceIntent.intent);
  // See reconcile(): on Windows the live list is what exists, so a pinned name
  // that disappeared must not linger as an installable "Not installed" card.
  const keepMissing = context?.platform !== 'windows';

  const services = useMemo(
    () => reconcile(managed, query.data ?? [], intent, { keepMissing }),
    [managed, query.data, intent, keepMissing],
  );

  return { ...query, services };
}
