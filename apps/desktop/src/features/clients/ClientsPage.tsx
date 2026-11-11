import { useTranslation } from "react-i18next";
import { EmptyState, Page } from "@/components/layout/PageHeader";

export function ClientsPage() {
  const { t } = useTranslation();
  return (
    <Page title={t("pages.clients.title")} lead={t("pages.clients.lead")}>
      <EmptyState>{t("pages.clients.empty")}</EmptyState>
    </Page>
  );
}
