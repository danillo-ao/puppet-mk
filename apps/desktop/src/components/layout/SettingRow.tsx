import type { ReactNode } from "react";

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
    <div className="flex items-start justify-between gap-8 border-t py-5">
      <div>
        <label htmlFor={htmlFor} className="font-semibold">
          {label}
        </label>
        {hint && <p className="mt-1 max-w-[52ch] text-sm text-muted-foreground">{hint}</p>}
        {extra}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}
