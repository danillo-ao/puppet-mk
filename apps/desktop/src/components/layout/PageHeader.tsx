import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

// Shared page frame so every section keeps the same rhythm and measure.
export function Page({ title, lead, children }: { title: string; lead: string; children?: ReactNode }) {
  return (
    <section className="mx-auto w-full max-w-[860px]">
      <header className="rise">
        <h1 className="text-[28px] leading-tight font-extrabold tracking-[-0.02em] text-balance">{title}</h1>
        <p className="mt-1 max-w-[68ch] text-[15px] text-muted-foreground">{lead}</p>
      </header>
      <div className="stagger mt-6 grid gap-6">{children}</div>
    </section>
  );
}

export function EmptyState({ children }: { children: ReactNode }) {
  return <p className="px-5 py-9 text-center text-sm text-balance text-muted-foreground">{children}</p>;
}

/** A titled group of rows: engraved label above, one rounded card of seam-separated rows below. */
export function Panel({
  title,
  hint,
  action,
  children,
  className,
}: {
  title?: string;
  hint?: ReactNode;
  action?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn("min-w-0", className)}>
      {(title || action) && (
        <div className={cn("mb-2 flex min-h-7 items-end gap-4 px-1", title ? "justify-between" : "justify-end")}>
          {title && (
            <h2 className="font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase">{title}</h2>
          )}
          {action}
        </div>
      )}
      {hint && <p className="-mt-1 mb-2.5 max-w-[68ch] px-1 text-sm text-muted-foreground">{hint}</p>}
      <div className="divide-y overflow-hidden rounded-xl border bg-card shadow-[0_1px_2px_rgb(0_0_0/0.04)]">
        {children}
      </div>
    </section>
  );
}
