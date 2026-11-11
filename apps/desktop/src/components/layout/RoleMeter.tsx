import type { CSSProperties } from "react";
import type { Mode } from "@/domain/settings";
import { cn } from "@/lib/utils";

const heights = [40, 60, 80, 100, 70];

/** Five-bar signal meter in the current text colour; the sweep direction tells the role. */
export function RoleMeter({ role, className }: { role: Mode; className?: string }) {
  return (
    <span aria-hidden data-role={role} className={cn("meter flex h-4 items-end gap-[3px]", className)}>
      {heights.map((h, i) => (
        <span key={i} style={{ "--i": i, height: `${h}%` } as CSSProperties} />
      ))}
    </span>
  );
}
