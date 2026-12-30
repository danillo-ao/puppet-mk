import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { SectionProps } from "@/app/App";
import { Page, Panel } from "@/components/layout/PageHeader";
import { SettingRow, select } from "@/components/layout/SettingRow";
import type { Mode } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { chooseLanguage, languageChoice, languages, type LanguageChoice } from "@/i18n";
import { useLanMaster } from "@/features/mode/useLanMaster";
import { cn } from "@/lib/utils";
import { GeneralSettingsForm } from "./GeneralSettingsForm";
import { SystemSection } from "./SystemSection";

const modes: Mode[] = ["master", "puppet"];

export function SettingsPage({ settings, onModeChange, onSettingsChange }: SectionProps) {
  const { t, i18n } = useTranslation();
  const [language, setLanguage] = useState(languageChoice);
  const pickLanguage = (choice: LanguageChoice) => {
    setLanguage(choice);
    // The tray menu reads the same locale files; tell it which one.
    chooseLanguage(choice).then(() => backend.setTrayLanguage(i18n.language)).catch(() => undefined);
  };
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
      <Panel>
        <SettingRow
          label={t("pages.settings.mode")}
          hint={t("pages.settings.modeHint")}
          extra={
            masterTaken && (
              <p className="mt-1 text-sm text-muted-foreground">{t("pages.settings.masterElsewhere", { name: master.name })}</p>
            )
          }
        >
          <div
            role="radiogroup"
            aria-label={t("pages.settings.mode")}
            className="relative grid shrink-0 grid-cols-2 rounded-lg border bg-muted p-0.5"
          >
            {current && (
              <span
                aria-hidden
                className="absolute inset-y-0.5 left-0.5 w-[calc(50%-2px)] rounded-md bg-role shadow-[0_1px_3px_rgb(0_0_0/0.2)] transition-[translate,background-color] duration-300 ease-(--ease-out)"
                style={{ translate: current === "puppet" ? "100% 0" : "0 0" }}
              />
            )}
            {modes.map((m) => (
              <button
                key={m}
                type="button"
                role="radio"
                aria-checked={current === m}
                disabled={!settings || pending || (m === "master" && masterTaken)}
                onClick={() => current !== m && change(m)}
                className={cn(
                  "relative z-10 min-w-24 rounded-md px-4 py-1.5 text-sm font-semibold text-muted-foreground transition-[color,scale] duration-200 ease-(--ease-out) not-disabled:hover:text-foreground active:scale-[0.97] disabled:opacity-50",
                  current === m && "text-role-foreground not-disabled:hover:text-role-foreground",
                )}
              >
                {t(`role.${m}`)}
              </button>
            ))}
          </div>
        </SettingRow>
        <SettingRow htmlFor="language" label={t("pages.settings.language")} hint={t("pages.settings.languageHint")}>
          <select
            id="language"
            value={language}
            onChange={(e) => pickLanguage(e.target.value as LanguageChoice)}
            className={`${select} w-48`}
          >
            <option value="system">{t("pages.settings.languageSystem")}</option>
            {languages.map((l) => (
              <option key={l} value={l} lang={l}>
                {t(`languages.${l}`)}
              </option>
            ))}
          </select>
        </SettingRow>
      </Panel>
      {settings && (
        <>
          <SystemSection settings={settings} onSettingsChange={onSettingsChange} />
          <GeneralSettingsForm settings={settings} onSettingsChange={onSettingsChange} />
        </>
      )}
    </Page>
  );
}
