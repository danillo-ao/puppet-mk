import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Keyboard, Laptop, RotateCw } from "lucide-react";
import type { CSSProperties } from "react";
import { RoleMeter } from "@/components/layout/RoleMeter";
import { Button } from "@/components/ui/button";
import type { Mode } from "@/domain/settings";
import { useLanMaster } from "@/features/mode/useLanMaster";
import { cn } from "@/lib/utils";

// Each card wears its own role colour, as the sidebar faceplate will once chosen.
const roleColor: Record<Mode, string> = { master: "var(--master)", puppet: "var(--puppet)" };
const roleIcon: Record<Mode, typeof Keyboard> = { master: Keyboard, puppet: Laptop };

/** First launch (spec 1): pick this client's mode. Both options always show; master is
 *  disabled when another client already holds it. */
export function InitializationPage({ onChoose }: { onChoose: (mode: Mode) => Promise<void> }) {
  const { t } = useTranslation();
  const { scanning, master, rescan } = useLanMaster();
  const [pending, setPending] = useState<Mode | null>(null);

  const choose = (mode: Mode) => {
    setPending(mode);
    onChoose(mode).finally(() => setPending(null));
  };

  const status = (mode: Mode) => {
    if (mode === "puppet") return { tone: "text-ok", text: t("init.status.puppet") };
    if (scanning) return { tone: "text-muted-foreground", text: t("init.status.scanning") };
    if (master) return { tone: "text-warn", text: t("init.status.taken", { name: master.name }) };
    return { tone: "text-ok", text: t("init.status.free") };
  };

  return (
    <main className="relative grid min-h-screen place-items-center overflow-y-auto px-6 py-10">
      {/* Both worlds side by side: master warmth on the left, puppet cool on the right. */}
      <div
        aria-hidden
        className="pointer-events-none fixed inset-0 bg-[radial-gradient(45%_60%_at_15%_10%,color-mix(in_srgb,var(--master)_12%,transparent),transparent),radial-gradient(45%_60%_at_85%_90%,color-mix(in_srgb,var(--puppet)_12%,transparent),transparent)]"
      />
      <section className="relative w-full max-w-[760px]">
        <div className="rise">
          <p className="font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase">{t("init.eyebrow")}</p>
          <h1 className="mt-2 text-[32px] leading-tight font-extrabold tracking-[-0.02em] text-balance">{t("init.title")}</h1>
          <p className="mt-1 max-w-[68ch] text-[15px] text-muted-foreground">{t("init.lead")}</p>
        </div>

        <div role="group" aria-label={t("pages.settings.mode")} className="stagger mt-8 grid gap-4 sm:grid-cols-2">
          {(["master", "puppet"] as const).map((mode) => {
            const unavailable = mode === "master" && (scanning || !!master);
            const s = status(mode);
            const Icon = roleIcon[mode];
            return (
              <button
                key={mode}
                type="button"
                disabled={unavailable || pending !== null}
                aria-describedby={`init-${mode}-status`}
                onClick={() => choose(mode)}
                style={{ "--role": roleColor[mode] } as CSSProperties}
                className={cn(
                  "group relative flex flex-col items-start gap-3 overflow-hidden rounded-2xl border bg-card p-5 text-left shadow-[0_1px_2px_rgb(0_0_0/0.05)] transition-[border-color,box-shadow,translate,scale,opacity] duration-300 ease-(--ease-out) outline-none hover:-translate-y-1 hover:border-role/50 hover:shadow-[0_18px_40px_-20px_var(--role)] focus-visible:ring-3 focus-visible:ring-role/30 active:scale-[0.98] disabled:pointer-events-none",
                  unavailable && "opacity-50",
                  pending === mode && "border-role",
                )}
              >
                <span
                  aria-hidden
                  className="absolute inset-x-0 top-0 h-1 origin-left scale-x-0 bg-role transition-transform duration-500 ease-(--ease-out) group-hover:scale-x-100"
                />
                <span className="flex w-full items-center justify-between">
                  <span
                    className={cn(
                      "grid size-11 place-items-center rounded-xl",
                      mode === "master" ? "bg-role text-role-foreground" : "border border-dashed border-role/50 bg-role/10 text-role",
                    )}
                  >
                    <Icon aria-hidden className="size-5" strokeWidth={2.25} />
                  </span>
                  <RoleMeter role={mode} className="text-role" />
                </span>
                <span className="text-xl font-extrabold tracking-[-0.01em]">{t(`role.${mode}`)}</span>
                <span className="text-sm text-muted-foreground">{t(`init.${mode}`)}</span>
                <span id={`init-${mode}-status`} className={cn("mt-auto flex items-center gap-2 pt-1 text-sm font-semibold", s.tone)}>
                  <span aria-hidden className={cn("size-1.5 rounded-full bg-current", ((mode === "master" && scanning) || pending === mode) && "motion-safe:animate-pulse")} />
                  {pending === mode ? t("init.status.saving") : s.text}
                </span>
              </button>
            );
          })}
        </div>

        <div className="rise mt-6 flex flex-wrap items-center justify-between gap-3 border-t pt-4 [animation-delay:200ms]">
          <p className="text-sm text-muted-foreground">{t("init.changeLater")}</p>
          <Button variant="ghost" size="sm" onClick={rescan} disabled={scanning}>
            <RotateCw className={cn(scanning && "motion-safe:animate-spin")} />
            {t("init.rescan")}
          </Button>
        </div>
      </section>
    </main>
  );
}
