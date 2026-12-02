import { useEffect } from 'react';
import { useAppDispatch, useAppSelector } from '@/shared/state/hooks';
import { retainManaged, seedManaged } from '@/shared/state/serviceIntentSlice';
import { formulaDisplayName } from '@/shared/lib/format';
import { useAppContext } from '@/shared/tauri';
import { useServices } from './useServices';

/** First run (per machine): seed the managed list from the services that
 * actually exist here — no hardcoded defaults. Runs once, after intent hydrates.
 *
 * On Windows it also *prunes* names the machine no longer reports: the service
 * list there is the SCM/XAMPP reality, so a stale pin (for example Docker's
 * `com.docker.service` helper, which an older build seeded before it was
 * filtered out) would otherwise sit in the list forever as a card whose Install
 * action has no package behind it. */
export function useSeedManagedServices(): void {
  const dispatch = useAppDispatch();
  const { data: context } = useAppContext();
  const hydrated = useAppSelector((s) => s.serviceIntent.hydrated);
  const seeded = useAppSelector((s) => s.serviceIntent.seeded);
  const managed = useAppSelector((s) => s.serviceIntent.managed);
  const { data } = useServices();

  useEffect(() => {
    if (hydrated && !seeded && data && data.length > 0) {
      dispatch(
        seedManaged(
          data.map((d) => ({ formula: d.name, displayName: formulaDisplayName(d.name) })),
        ),
      );
    }
  }, [hydrated, seeded, data, dispatch]);

  useEffect(() => {
    if (context?.platform !== 'windows') return;
    if (!hydrated || !seeded || !data || data.length === 0) return;
    const live = new Set(data.map((d) => d.name));
    const stale = managed.some((m) => !live.has(m.formula));
    if (stale) dispatch(retainManaged([...live]));
  }, [context?.platform, hydrated, seeded, data, managed, dispatch]);
}
