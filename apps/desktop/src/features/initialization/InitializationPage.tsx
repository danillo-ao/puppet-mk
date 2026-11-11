import { useState } from "react";
import { useTranslation } from "react-i18next";
import { RotateCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Mode } from "@/domain/settings";
import { useLanMaster } from "@/features/mode/useLanMaster";
import { cn } from "@/lib/utils";

// Lamp colour per role, as in the sidebar (DESIGN.md: --signal on a master, --puppet on a puppet).
const lamp: Record<Mode, string> = { master: "bg-signal", puppet: "bg-(--puppet)" };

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
    <main className="grid min-h-screen place-items-center overflow-y-auto px-6 py-10">
      <section className="w-full max-w-[760px]">
        <p className="font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase">{t("init.eyebrow")}</p>
        <h1 className="mt-2 text-[26px] leading-tight font-bold text-balance">{t("init.title")}</h1>
        <p className="mt-1 max-w-[68ch] text-muted-foreground">{t("init.lead")}</p>

        <div role="group" aria-label={t("pages.settings.mode")} className="mt-7 grid gap-3 sm:grid-cols-2">
          {(["master", "puppet"] as const).map((mode) => {
            const unavailable = mode === "master" && (scanning || !!master);
            const s = status(mode);
            return (
              <button
                key={mode}
                type="button"
                disabled={unavailable || pending !== null}
                aria-describedby={`init-${mode}-status`}
                onClick={() => choose(mode)}
                className={cn(
                  "flex flex-col items-start gap-3 rounded-lg border bg-card p-5 text-left transition-[border-color,scale,opacity] duration-150 ease-(--ease-out) outline-none hover:border-input focus-visible:ring-3 focus-visible:ring-ring/50 active:scale-[0.97] disabled:pointer-events-none",
                  unavailable && "opacity-50",
                  pending === mode && "border-input",
                )}
              >
                <span className="flex items-center gap-2.5 text-base font-bold">
                  <span aria-hidden className={cn("size-2.5 rounded-full", lamp[mode])} />
                  {t(`role.${mode}`)}
                </span>
                <span className="text-sm text-muted-foreground">{t(`init.${mode}`)}</span>
                <span id={`init-${mode}-status`} className={cn("mt-auto text-sm font-semibold", s.tone)}>
                  {pending === mode ? t("init.status.saving") : s.text}
                </span>
              </button>
            );
          })}
        </div>

        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t pt-4">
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
