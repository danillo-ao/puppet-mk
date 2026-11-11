import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Info, Monitor, Network, Settings as SettingsIcon, Users } from "lucide-react";
import { toast } from "sonner";
import { Toaster } from "@/components/ui/sonner";
import type { Mode, Settings } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { ClientsPage } from "@/features/clients/ClientsPage";
import { DisplaysPage } from "@/features/displays/DisplaysPage";
import { NetworkPage } from "@/features/network/NetworkPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { AboutPage } from "@/features/about/AboutPage";
import { useAutoUpdate } from "@/features/about/updater";
import { InitializationPage } from "@/features/initialization/InitializationPage";

const sections = [
  { id: "clients", icon: Users, Page: ClientsPage },
  { id: "displays", icon: Monitor, Page: DisplaysPage },
  { id: "network", icon: Network, Page: NetworkPage },
  { id: "settings", icon: SettingsIcon, Page: SettingsPage },
  { id: "about", icon: Info, Page: AboutPage },
] as const;

export type SectionProps = {
  settings: Settings | null;
  onModeChange: (mode: Mode) => Promise<void>;
  onSettingsChange: (settings: Settings) => void;
};

export function App() {
  const { t } = useTranslation();
  const [active, setActive] = useState<(typeof sections)[number]["id"]>("clients");
  const [settings, setSettings] = useState<Settings | null>(null);

  const fail = (e: unknown) => {
    toast.error(t("errors.backend", { message: String(e) }));
  };

  useEffect(() => {
    backend.getSettings().then(setSettings, fail);
  }, []);

  useAutoUpdate(settings?.general.updates);

  const mode = settings?.client.mode ?? "puppet";
  useEffect(() => {
    // On <html> so --role (and the focus ring derived from it) applies everywhere, portals included.
    document.documentElement.dataset.mode = mode;
  }, [mode]);

  const onModeChange = (next: Mode) => backend.setMode(next).then(setSettings, fail);
  const { Page } = sections.find((s) => s.id === active)!;

  if (settings && !settings.initialized) {
    return (
      <>
        <InitializationPage onChoose={onModeChange} />
        <Toaster position="bottom-right" />
      </>
    );
  }

  return (
    <>
    <div className="grid h-screen grid-cols-[236px_1fr] overflow-hidden">
      <aside className="flex flex-col gap-7 border-r bg-sidebar px-4 py-6 text-sidebar-foreground">
        <div className="px-2">
          <p className="font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase">
            {t("role.thisMachine")}
          </p>
          <p className="mt-2 flex items-center gap-2.5 text-base font-bold">
            <span aria-hidden className="size-2.5 shrink-0 rounded-full bg-role" />
            <span className="truncate">{settings?.client.name ?? "—"}</span>
          </p>
          <p className="mt-0.5 pl-5 text-sm font-semibold text-role">{t(`role.${mode}`)}</p>
        </div>
        <nav aria-label="Sections" className="flex flex-col gap-0.5">
          {sections.map(({ id, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => setActive(id)}
              aria-current={active === id ? "page" : undefined}
              className="flex items-center gap-3 rounded-md px-3 py-2 text-left text-sm text-muted-foreground transition-colors duration-150 hover:bg-sidebar-accent hover:text-sidebar-foreground aria-[current=page]:bg-sidebar-accent aria-[current=page]:font-semibold aria-[current=page]:text-sidebar-foreground"
            >
              <Icon className="size-4" strokeWidth={1.75} />
              {t(`nav.${id}`)}
            </button>
          ))}
        </nav>
      </aside>
      <main className="overflow-y-auto px-11 py-8">
        <Page settings={settings} onModeChange={onModeChange} onSettingsChange={setSettings} />
      </main>
    </div>
    <Toaster position="bottom-right" />
    </>
  );
}
