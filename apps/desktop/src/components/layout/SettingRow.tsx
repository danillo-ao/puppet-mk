import type { ReactNode } from "react";

/** Every checkbox is an on/off setting, drawn as a switch (see `.switch` in index.css). */
export const checkbox = "switch outline-none focus-visible:ring-3 focus-visible:ring-role/30";
const control =
  "h-8 rounded-lg border bg-background text-sm outline-none transition-[border-color,box-shadow] duration-150 ease-(--ease-out) hover:border-muted-foreground/40 focus-visible:border-role focus-visible:ring-3 focus-visible:ring-role/20 disabled:pointer-events-none disabled:opacity-50";
export const field = `${control} px-2.5`;
export const select = `${control} select cursor-pointer pr-8 pl-2.5`;

/** One labelled setting: text on the left, its control on the right. */
export function SettingRow({
  label,
  hint,
  htmlFor,
  extra,
  children,
}: {
  label: string;
  hint?: string;
  /** id of the control, so clicking the label focuses/toggles it. */
  htmlFor?: string;
  extra?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-6 px-4 py-3 transition-colors duration-150 hover:bg-muted/30">
      <div className="min-w-0">
        <label htmlFor={htmlFor} className="text-[14px] font-semibold">
          {label}
        </label>
        {hint && <p className="mt-0.5 max-w-[56ch] text-[13px] leading-snug text-muted-foreground">{hint}</p>}
        {extra}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}
