import * as RadixTooltip from '@radix-ui/react-tooltip';

interface TooltipProps {
  children: React.ReactNode;
  title: string;
}

/** Shared text tooltip. Uses the app-wide `Tooltip.Provider` (AppProviders), so
 * it inherits the standard delay and portal behaviour — no clipping in scroll
 * containers. */
export const Tooltip = ({ children, title }: TooltipProps) => (
  <RadixTooltip.Root>
    <RadixTooltip.Trigger asChild>{children}</RadixTooltip.Trigger>
    <RadixTooltip.Portal>
      <RadixTooltip.Content
        sideOffset={6}
        className="nx-pop z-[var(--z-tooltip)] max-w-72 rounded-md border border-border bg-paper px-2.5 py-1.5 font-mono text-xs break-all text-fg-muted shadow-sm"
      >
        {title}
        <RadixTooltip.Arrow className="fill-paper" />
      </RadixTooltip.Content>
    </RadixTooltip.Portal>
  </RadixTooltip.Root>
);
