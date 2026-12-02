import { useEffect, useState } from 'react';

/** How many polls of history a metric card keeps. At the slowest poll rate
 * this is roughly a minute of shape, which is all a sparkline needs. */
const MAX_SAMPLES = 36;

/** Recent samples for one metric, oldest first.
 *
 * The card only gets the shape of recent history, so this appends on every
 * distinct reading and never re-samples on reorder: the hook lives in the page,
 * not in the card. A metric that does not move stays a single point (drawn as a
 * flat line) rather than a sawtooth of repeated identical samples. */
export function useSeries(value: number | null | undefined, max = MAX_SAMPLES): number[] {
  const [series, setSeries] = useState<number[]>([]);

  useEffect(() => {
    if (value == null || !Number.isFinite(value)) return;
    setSeries((prev) => (prev.at(-1) === value ? prev : [...prev, value].slice(-max)));
  }, [value, max]);

  return series;
}
