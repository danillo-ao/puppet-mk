import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { Page, SectionLabel } from "@/components/layout/PageHeader";
import { SettingRow } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import { checkForUpdate, installUpdate, useUpdateState } from "./updater";

export function AboutPage() {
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
      <p className="font-mono text-sm">{version && t("pages.about.version", { version })}</p>

      <SectionLabel>{t("general.updates")}</SectionLabel>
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
              {t("general.checkUpdates")}
            </Button>
          )}
        </SettingRow>
      </div>
    </Page>
  );
}
