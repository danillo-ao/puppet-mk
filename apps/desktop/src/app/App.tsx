import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Info, Keyboard, Laptop, LayoutDashboard, Monitor, Network, Settings as SettingsIcon, Users } from "lucide-react";
import { toast } from "sonner";
import { listen } from "@tauri-apps/api/event";
import { Toaster } from "@/components/ui/sonner";
import { RoleMeter } from "@/components/layout/RoleMeter";
import { cn } from "@/lib/utils";
import type { Mode, Settings } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { DashboardPage } from "@/features/dashboard/DashboardPage";
import { ClientsPage } from "@/features/clients/ClientsPage";
import { DisplaysPage } from "@/features/displays/DisplaysPage";
import { NetworkPage } from "@/features/network/NetworkPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { AboutPage } from "@/features/about/AboutPage";
import { useAutoUpdate } from "@/features/about/updater";
import { InitializationPage } from "@/features/initialization/InitializationPage";

const sections = [
  { id: "dashboard", icon: LayoutDashboard, Page: DashboardPage },
  { id: "clients", icon: Users, Page: ClientsPage },
  { id: "displays", icon: Monitor, Page: DisplaysPage },
  { id: "network", icon: Network, Page: NetworkPage },
  { id: "settings", icon: SettingsIcon, Page: SettingsPage },
  { id: "about", icon: Info, Page: AboutPage },
] as const;

export type SectionId = (typeof sections)[number]["id"];

export type SectionProps = {
  settings: Settings | null;
  onNavigate: (id: SectionId) => void;
  onModeChange: (mode: Mode) => Promise<void>;
  onSettingsChange: (settings: Settings) => void;
};

export function App() {
  const { t, i18n } = useTranslation();
  // The tray reopens a closed window at a section through the URL hash (tray.rs `show`).
  const [active, setActive] = useState<SectionId>(() => {
    const hash = location.hash.slice(1);
    return sections.some((s) => s.id === hash) ? (hash as SectionId) : "dashboard";
  });
  const [settings, setSettings] = useState<Settings | null>(null);

  const fail = (e: unknown) => {
    toast.error(t("errors.backend", { message: String(e) }));
  };

  useEffect(() => {
    backend.getSettings().then(setSettings, fail);
    backend.setTrayLanguage(i18n.language).catch(fail);
  }, []);

  // Spec 7: the tray menu opens a section (e.g. "Display Manager").
  useEffect(() => {
    const off = listen<string>("navigate", ({ payload }) => {
      if (sections.some((s) => s.id === payload)) setActive(payload as SectionId);
    });
    return () => void off.then((f) => f());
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

  const index = sections.findIndex((s) => s.id === active);
  const master = mode === "master";
  const RoleIcon = master ? Keyboard : Laptop;

  return (
    <>
    <div className="grid h-screen grid-cols-[224px_1fr] overflow-hidden">
      <aside className="flex flex-col gap-6 border-r bg-[color-mix(in_srgb,var(--sidebar),var(--role)_5%)] px-3 py-4 text-sidebar-foreground transition-[background-color] duration-500">
        {/* The faceplate: master is a solid plate (in control), a puppet an outlined one (controlled). */}
        <div
          key={mode}
          className={cn(
            "relative overflow-hidden rounded-xl p-3.5 animate-in fade-in zoom-in-95 duration-500 ease-(--ease-out)",
            master
              ? "bg-linear-145 from-role to-[color-mix(in_srgb,var(--role),black_22%)] text-role-foreground shadow-[0_10px_28px_-14px_var(--role)]"
              : "border border-dashed border-role/45 bg-role/8 text-foreground",
          )}
        >
          <div className="flex items-center justify-between gap-2">
            <span className={cn("font-mono text-[10px] tracking-[0.16em] uppercase", master ? "opacity-80" : "text-muted-foreground")}>
              {t("role.thisMachine")}
            </span>
            <RoleMeter role={mode} className={master ? undefined : "text-role"} />
          </div>
          <p className={cn("mt-3 flex items-center gap-2 text-lg leading-none font-extrabold tracking-[-0.01em]", !master && "text-role")}>
            <RoleIcon aria-hidden className="size-[18px]" strokeWidth={2.25} />
            {t(`role.${mode}`)}
          </p>
          <p className="mt-2 truncate text-sm font-semibold">{settings?.client.name ?? "—"}</p>
          <p className={cn("text-xs", master ? "opacity-80" : "text-muted-foreground")}>{t(`role.${mode}Tag`)}</p>
        </div>

        <nav aria-label="Sections" className="relative flex flex-col gap-0.5">
          <span
            aria-hidden
            className="absolute inset-x-0 top-0 h-9 rounded-lg border bg-card shadow-[0_1px_3px_rgb(0_0_0/0.08)] transition-transform duration-300 ease-(--ease-out)"
            style={{ transform: `translateY(${index * 38}px)` }}
          >
            <span className="absolute top-2.5 bottom-2.5 left-0 w-[3px] rounded-r-full bg-role" />
          </span>
          {sections.map(({ id, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => setActive(id)}
              aria-current={active === id ? "page" : undefined}
              className="group relative flex h-9 items-center gap-3 rounded-lg px-3 text-left text-sm font-medium text-muted-foreground transition-colors duration-150 hover:text-sidebar-foreground aria-[current=page]:font-semibold aria-[current=page]:text-sidebar-foreground"
            >
              <Icon
                className="size-4 transition-[color,scale] duration-200 ease-(--ease-out) group-hover:scale-110 group-aria-[current=page]:text-role"
                strokeWidth={1.9}
              />
              {t(`nav.${id}`)}
            </button>
          ))}
        </nav>

        <p className="mt-auto px-3 font-mono text-[10px] tracking-[0.18em] text-muted-foreground/70 uppercase">Puppet MK</p>
      </aside>
      <main className="relative overflow-y-auto">
        {/* Role tint: a hairline and a soft glow in the role colour across the top of the content. */}
        <div aria-hidden className="pointer-events-none sticky top-0 z-20 h-0.5 bg-linear-to-r from-role via-role/50 to-transparent" />
        <div
          aria-hidden
          className="pointer-events-none absolute inset-x-0 top-0 h-72 bg-[radial-gradient(70%_100%_at_85%_0%,color-mix(in_srgb,var(--role)_11%,transparent),transparent)]"
        />
        <div className="relative px-8 pt-6 pb-10">
          <Page
            key={active}
            settings={settings}
            onNavigate={setActive}
            onModeChange={onModeChange}
            onSettingsChange={setSettings}
          />
        </div>
      </main>
    </div>
    <Toaster position="bottom-right" />
    </>
  );
}
