import { useTranslation } from "react-i18next";
import type { SectionProps } from "@/app/App";
import { Page, SectionLabel } from "@/components/layout/PageHeader";
import { cn } from "@/lib/utils";
import { ClientSettingsForm } from "@/features/clients/ClientSettingsForm";
import { PuppetManager } from "@/features/clients/PuppetManager";

/** Spec 3: a puppet sees only its own settings; the master also manages its puppets. */
export function ClientsPage({ settings, onSettingsChange }: SectionProps) {
  const { t } = useTranslation();
  const master = settings?.client.mode === "master";
  return (
    <Page title={t("pages.clients.title")} lead={t(master ? "pages.clients.lead" : "pages.clients.puppetLead")}>
      {settings && (
        <>
          {master && <PuppetManager settings={settings} onSettingsChange={onSettingsChange} />}
          <SectionLabel className={cn(!master && "mt-0")}>{t("clientSettings.title")}</SectionLabel>
          <ClientSettingsForm settings={settings} onSettingsChange={onSettingsChange} />
        </>
      )}
    </Page>
  );
}
