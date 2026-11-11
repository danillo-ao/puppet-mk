import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

// Shared page frame so every section keeps the same rhythm and measure.
export function Page({ title, lead, children }: { title: string; lead: string; children?: ReactNode }) {
  return (
    <section className="max-w-[980px]">
      <h1 className="text-[26px] leading-tight font-bold text-balance">{title}</h1>
      <p className="mt-1 mb-7 max-w-[68ch] text-muted-foreground">{lead}</p>
      {children}
    </section>
  );
}

export function EmptyState({ children }: { children: ReactNode }) {
  return (
    <p className="rounded-lg border border-dashed px-5 py-10 text-center text-sm text-muted-foreground">
      {children}
    </p>
  );
}

/** Small mono label that splits a page into sections. */
export function SectionLabel({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <h2 className={cn("mt-8 mb-1 font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase", className)}>
      {children}
    </h2>
  );
}
