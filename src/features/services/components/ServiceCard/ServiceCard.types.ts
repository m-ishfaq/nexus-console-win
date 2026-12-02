import type { DragEvent } from 'react';
import type { ReconciledService } from '@/shared/brew';

/** Drag-to-reorder wiring, supplied by ServiceGrid. It lives on a grip button
 * instead of the card wrapper: a draggable ancestor makes Chromium withhold the
 * click from every button inside it, so Start/Stop/Menu silently did nothing. */
export interface ServiceCardDragHandle {
  onDragStart: (event: DragEvent<HTMLElement>) => void;
  onDragEnd: () => void;
}

export interface ServiceCardProps {
  service: ReconciledService;
  /** The full visible list, so dependency status can be resolved. */
  services?: ReconciledService[];
  dragHandle?: ServiceCardDragHandle;
}
