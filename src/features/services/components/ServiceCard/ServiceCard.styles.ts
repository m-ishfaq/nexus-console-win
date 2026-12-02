/** One neutral card shell; status is carried by the tinted icon + StatusChip,
 * not the border, so every card reads with equal visual weight.
 * The card grows to fill its grid cell so action rows line up across a row. */
export const cardStyles =
  'relative flex h-full min-h-48 flex-col rounded-xl border border-border bg-paper p-4 shadow-card transition-[border-color,box-shadow] duration-200 hover:border-border-strong hover:shadow-raised';
