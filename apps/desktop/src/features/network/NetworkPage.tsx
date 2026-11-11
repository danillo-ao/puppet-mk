import { useTranslation } from "react-i18next";
import { EmptyState, Page } from "@/components/layout/PageHeader";

export function NetworkPage() {
  const { t } = useTranslation();
  return (
    <Page title={t("pages.network.title")} lead={t("pages.network.lead")}>
      <EmptyState>{t("pages.network.empty")}</EmptyState>
    </Page>
  );
}
