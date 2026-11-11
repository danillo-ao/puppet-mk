import { useTranslation } from "react-i18next";
import type { SectionProps } from "@/app/App";
import { Page } from "@/components/layout/PageHeader";
import type { Mode } from "@/domain/settings";
import { cn } from "@/lib/utils";

const modes: Mode[] = ["master", "puppet"];

export function SettingsPage({ settings, onModeChange }: SectionProps) {
  const { t } = useTranslation();
  const current = settings?.client.mode;
  return (
    <Page title={t("pages.settings.title")} lead={t("pages.settings.lead")}>
      <div className="flex items-start justify-between gap-8 border-t py-5">
        <div>
          <p className="font-semibold">{t("pages.settings.mode")}</p>
          <p className="mt-1 max-w-[52ch] text-sm text-muted-foreground">{t("pages.settings.modeHint")}</p>
        </div>
        <div role="radiogroup" aria-label={t("pages.settings.mode")} className="flex shrink-0 rounded-lg border bg-muted p-0.5">
          {modes.map((m) => (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={current === m}
              disabled={!settings}
              onClick={() => current !== m && onModeChange(m)}
              className={cn(
                "rounded-md px-4 py-1.5 text-sm font-semibold text-muted-foreground transition-[color,background-color,scale] duration-150 ease-(--ease-out) active:scale-[0.97] disabled:opacity-50",
                current === m && "bg-card text-foreground shadow-[0_1px_2px_rgb(0_0_0/0.15)]",
              )}
            >
              {t(`role.${m}`)}
            </button>
          ))}
        </div>
      </div>
    </Page>
  );
}
