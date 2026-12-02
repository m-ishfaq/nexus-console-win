import { useId } from 'react';

interface SparklineProps {
  /** Oldest first. One sample is drawn as a flat line; zero draws nothing. */
  values: number[];
  /** Fixed scale for a metric with real bounds (e.g. 0–100 for a percent).
   * Omit to scale to the samples themselves, padded so a flat line still sits
   * in the middle instead of hugging an edge. */
  min?: number;
  max?: number;
  className?: string;
}

const WIDTH = 100;
const HEIGHT = 32;

/** A quiet line for one metric's recent history. No axes, no labels: the number
 * above it is the value, this is only the shape of the last minute. */
export const Sparkline = ({ values, min, max, className }: SparklineProps) => {
  const areaId = useId();
  const lineId = useId();
  const samples = values.length === 1 ? [values[0], values[0]] : values;

  if (samples.length < 2) {
    return <div className={className ?? 'h-8'} aria-hidden />;
  }

  const low = min ?? Math.min(...samples);
  const high = max ?? Math.max(...samples);
  // A flat count should read as a centred line, not a bar glued to the floor.
  const span = high - low || 1;
  const pad = min != null && max != null ? 0 : span === 1 ? 0.5 : span * 0.15;
  const floor = low - pad;
  const ceiling = high + pad;

  const coords = samples.map((value, index) => {
    const x = (index / (samples.length - 1)) * WIDTH;
    const clamped = Math.min(ceiling, Math.max(floor, value));
    const y = HEIGHT - 2 - ((clamped - floor) / (ceiling - floor)) * (HEIGHT - 5);
    return { x, y };
  });
  const points = coords.map(({ x, y }) => `${x.toFixed(2)},${y.toFixed(2)}`).join(' ');

  return (
    <svg
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      preserveAspectRatio="none"
      className={className ?? 'h-8 w-full'}
      aria-hidden
    >
      <defs>
        <linearGradient id={areaId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="var(--color-accent-2)" stopOpacity="0.28" />
          <stop offset="100%" stopColor="var(--color-accent-2)" stopOpacity="0" />
        </linearGradient>
        <linearGradient id={lineId} x1="0" y1="0" x2="1" y2="0">
          <stop offset="0%" stopColor="var(--color-accent)" />
          <stop offset="100%" stopColor="var(--color-accent-2)" />
        </linearGradient>
      </defs>
      {/* Baseline: gives the line a floor to sit on even when it is flat. */}
      <line
        x1="0"
        y1={HEIGHT - 1}
        x2={WIDTH}
        y2={HEIGHT - 1}
        stroke="var(--color-border-strong)"
        strokeOpacity="0.45"
        strokeWidth="1"
        vectorEffect="non-scaling-stroke"
      />
      <polygon points={`0,${HEIGHT} ${points} ${WIDTH},${HEIGHT}`} fill={`url(#${areaId})`} />
      <polyline
        points={points}
        fill="none"
        stroke={`url(#${lineId})`}
        strokeWidth="1.75"
        strokeLinejoin="round"
        strokeLinecap="round"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
};
