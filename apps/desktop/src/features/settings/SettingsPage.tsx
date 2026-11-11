import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { SectionProps } from "@/app/App";
import { Page } from "@/components/layout/PageHeader";
import { SettingRow } from "@/components/layout/SettingRow";
import type { Mode } from "@/domain/settings";
import { useLanMaster } from "@/features/mode/useLanMaster";
import { cn } from "@/lib/utils";
import { GeneralSettingsForm } from "./GeneralSettingsForm";
import { SystemSection } from "./SystemSection";

const modes: Mode[] = ["master", "puppet"];

export function SettingsPage({ settings, onModeChange, onSettingsChange }: SectionProps) {
  const { t } = useTranslation();
  const current = settings?.client.mode;
  const { master } = useLanMaster();
  const [pending, setPending] = useState(false);
  const masterTaken = current !== "master" && !!master;
  const change = (m: Mode) => {
    setPending(true);
    onModeChange(m).finally(() => setPending(false));
  };
  return (
    <Page title={t("pages.settings.title")} lead={t("pages.settings.lead")}>
      <SettingRow
        label={t("pages.settings.mode")}
        hint={t("pages.settings.modeHint")}
        extra={
          masterTaken && (
            <p className="mt-1 text-sm font-semibold text-warn">{t("init.status.taken", { name: master.name })}</p>
          )
        }
      >
        <div role="radiogroup" aria-label={t("pages.settings.mode")} className="flex shrink-0 rounded-lg border bg-muted p-0.5">
          {modes.map((m) => (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={current === m}
              disabled={!settings || pending || (m === "master" && masterTaken)}
              onClick={() => current !== m && change(m)}
              className={cn(
                "rounded-md px-4 py-1.5 text-sm font-semibold text-muted-foreground transition-[color,background-color,scale] duration-150 ease-(--ease-out) active:scale-[0.97] disabled:opacity-50",
                current === m && "bg-card text-foreground shadow-[0_1px_2px_rgb(0_0_0/0.15)]",
              )}
            >
              {t(`role.${m}`)}
            </button>
          ))}
        </div>
      </SettingRow>
      {settings && (
        <>
          <SystemSection os={settings.client.os} />
          <GeneralSettingsForm settings={settings} onSettingsChange={onSettingsChange} />
        </>
      )}
    </Page>
  );
}
