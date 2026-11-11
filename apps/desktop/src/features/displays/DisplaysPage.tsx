import { useTranslation } from "react-i18next";
import { EmptyState, Page } from "@/components/layout/PageHeader";

export function DisplaysPage() {
  const { t } = useTranslation();
  return (
    <Page title={t("pages.displays.title")} lead={t("pages.displays.lead")}>
      <EmptyState>{t("pages.displays.empty")}</EmptyState>
    </Page>
  );
}
