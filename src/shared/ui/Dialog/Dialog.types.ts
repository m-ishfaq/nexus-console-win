import type { ReactNode } from 'react';

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  /** Wider panel for long-form content (transcripts, logs). */
  wide?: boolean;
  /** Extra-wide, tall panel for work surfaces that need a full window
   * (the database browser). */
  size?: 'md' | 'lg' | 'xl';
  children: ReactNode;
}
