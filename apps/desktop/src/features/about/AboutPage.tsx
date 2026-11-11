import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import type { SectionProps } from "@/app/App";
import { Page, Panel } from "@/components/layout/PageHeader";
import { SettingRow } from "@/components/layout/SettingRow";
import { RotateCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { RoleMeter } from "@/components/layout/RoleMeter";
import { cn } from "@/lib/utils";
import { checkForUpdate, installUpdate, useUpdateState } from "./updater";

export function AboutPage({ settings }: SectionProps) {
  const { t } = useTranslation();
  const [version, setVersion] = useState<string>();
  const update = useUpdateState();
  useEffect(() => {
    getVersion().then(setVersion, () => setVersion("dev"));
  }, []);

  const hint =
    update.status === "available" || update.status === "installing"
      ? t(`updates.status.${update.status}`, { version: update.version })
      : update.status === "error"
        ? t("updates.status.error", { message: update.message })
        : t(`updates.status.${update.status}`);

  return (
    <Page title={t("pages.about.title")} lead={t("pages.about.lead")}>
      <div className="relative overflow-hidden rounded-xl border bg-card px-5 py-6">
        <div
          aria-hidden
          className="pointer-events-none absolute inset-0 bg-[radial-gradient(80%_140%_at_100%_0%,color-mix(in_srgb,var(--role)_14%,transparent),transparent)]"
        />
        <div className="relative flex items-center gap-4">
          <span className="grid size-12 place-items-center rounded-xl bg-role text-role-foreground shadow-[0_8px_20px_-10px_var(--role)]">
            <RoleMeter role={settings?.client.mode ?? "puppet"} className="h-5" />
          </span>
          <div>
            <p className="text-xl font-extrabold tracking-[-0.01em]">Puppet MK</p>
            <p className="mt-0.5 font-mono text-xs text-muted-foreground">{version && t("pages.about.version", { version })}</p>
          </div>
        </div>
      </div>

      <Panel title={t("general.updates")}>
        <div aria-live="polite">
          <SettingRow label={t("updates.title")} hint={hint}>
            {update.status === "available" ? (
              <Button onClick={() => void installUpdate()}>{t("updates.install")}</Button>
            ) : update.status === "installing" ? (
              <Button disabled>
                {update.progress === null
                  ? t("updates.installingButton")
                  : t("updates.installingPercent", { percent: Math.round(update.progress * 100) })}
              </Button>
            ) : (
              <Button variant="outline" disabled={update.status === "checking"} onClick={() => void checkForUpdate()}>
                <RotateCw className={cn(update.status === "checking" && "motion-safe:animate-spin")} />
                {t("general.checkUpdates")}
              </Button>
            )}
          </SettingRow>
          {update.status === "installing" && (
            <div className="h-1 bg-muted">
              <div
                className={cn(
                  "h-full bg-role transition-[width] duration-300 ease-(--ease-out)",
                  update.progress === null && "w-1/3 motion-safe:animate-pulse",
                )}
                style={update.progress === null ? undefined : { width: `${update.progress * 100}%` }}
              />
            </div>
          )}
        </div>
      </Panel>
    </Page>
  );
}
