import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { Page } from "@/components/layout/PageHeader";

export function AboutPage() {
  const { t } = useTranslation();
  const [version, setVersion] = useState<string>();
  useEffect(() => {
    getVersion().then(setVersion, () => setVersion("dev"));
  }, []);
  return (
    <Page title={t("pages.about.title")} lead={t("pages.about.lead")}>
      <p className="font-mono text-sm">{version && t("pages.about.version", { version })}</p>
    </Page>
  );
}
