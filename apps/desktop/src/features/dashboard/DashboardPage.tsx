import { useCallback, useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { ArrowRight, RotateCw, TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import type { SectionId, SectionProps } from "@/app/App";
import { EmptyState, Page, Panel } from "@/components/layout/PageHeader";
import { SettingRow } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { Peer, ServiceState, SystemStatus } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { Keys } from "@/features/settings/KeyRecorder";
import { cn } from "@/lib/utils";

/** Same pace as the tray icon and the daemon's settings watch. */
const POLL_MS = 2000;

const dot: Record<ServiceState, string> = {
  connected: "bg-ok",
  running: "bg-warn motion-safe:animate-pulse",
  stopped: "bg-destructive",
};

/** Spec 8: the first page: is it working, who is around, and the commands used most. */
export function DashboardPage({ settings, onNavigate }: SectionProps) {
  const { t } = useTranslation();
  const fail = useCallback((e: unknown) => toast.error(t("errors.backend", { message: String(e) })), [t]);
  const [service, setService] = useState<ServiceState | null>(null);
  const [restarting, setRestarting] = useState(false);
  // null while scanning (~2.5 s).
  const [seen, setSeen] = useState<Peer[] | null>(null);
  const [system, setSystem] = useState<SystemStatus | null>(null);

  useEffect(() => {
    const read = () => backend.getServiceState().then(setService, () => setService("stopped"));
    read();
    const id = setInterval(read, POLL_MS);
    return () => clearInterval(id);
  }, []);
  useEffect(() => {
    backend.discoverPeers().then(setSeen, () => setSeen([]));
    backend.getSystemStatus().then(setSystem, fail);
  }, [fail]);

  const restart = () => {
    setRestarting(true);
    backend
      .restartService()
      .then(() => toast.success(t(service === "stopped" ? "dashboard.started" : "dashboard.restarted")), fail)
      // The service is back within one poll; keep the spinner until then.
      .finally(() => setTimeout(() => setRestarting(false), POLL_MS + 500));
  };

  if (!settings) return <Page title={t("pages.dashboard.title")} lead={t("pages.dashboard.lead")} />;
  const { client, general, layout, network } = settings;
  const master = client.mode === "master";
  const missing = system?.permissions.filter((p) => !p.granted) ?? [];
  const online = new Set(seen?.map((p) => p.client.id));
  const lanMaster = seen?.find((p) => p.client.mode === "master")?.client;
  const remote = layout.displays.filter((d) => d.client !== client.id);
  const ignored = remote.filter((d) => !d.enabled).length;
  const go = (id: SectionId) => (
    <Button variant="ghost" size="sm" onClick={() => onNavigate(id)}>
      {t(`dashboard.open.${id}`)}
      <ArrowRight />
    </Button>
  );

  return (
    <Page title={t("pages.dashboard.title")} lead={t("pages.dashboard.lead")}>
      <div className="relative overflow-hidden rounded-xl border bg-card px-5 py-5" aria-live="polite">
        <div
          aria-hidden
          className="pointer-events-none absolute inset-0 bg-[radial-gradient(80%_140%_at_100%_0%,color-mix(in_srgb,var(--role)_14%,transparent),transparent)]"
        />
        <div className="relative flex flex-wrap items-center justify-between gap-4">
          <div className="min-w-0">
            <p className="font-mono text-[11px] tracking-[0.14em] text-muted-foreground uppercase">{t("dashboard.service")}</p>
            <p className="mt-1.5 flex items-center gap-2.5 text-xl font-extrabold tracking-[-0.01em]">
              <span aria-hidden className={cn("size-2.5 rounded-full bg-muted-foreground/40", service && dot[service])} />
              {service ? t(`dashboard.state.${service}`) : t("dashboard.checking")}
            </p>
            <p className="mt-1 max-w-[56ch] text-[13px] text-muted-foreground">
              {service && t(`dashboard.stateHint.${service}.${client.mode}`)}
            </p>
          </div>
          <Button variant="outline" disabled={!service || restarting} onClick={restart}>
            <RotateCw className={cn(restarting && "motion-safe:animate-spin")} />
            {t(service === "stopped" ? "dashboard.start" : "dashboard.restart")}
          </Button>
        </div>
      </div>

      {missing.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-warn/30 bg-warn/8 px-4 py-3">
          <p className="flex items-center gap-2.5 text-sm font-semibold text-warn">
            <TriangleAlert aria-hidden className="size-4 shrink-0" />
            {t("dashboard.permissions", {
              names: missing.map((p) => t(`general.permission.${p.kind}`)).join(", "),
            })}
          </p>
          <Button size="sm" onClick={() => onNavigate("settings")}>
            {t("general.grant")}
          </Button>
        </div>
      )}

      <div className="grid gap-6 [grid-template-columns:repeat(auto-fit,minmax(320px,1fr))]">
        <Panel title={t(master ? "puppets.title" : "role.master")} action={go("clients")}>
          {master ? (
            settings.puppets.length === 0 ? (
              <EmptyState>{t("pages.clients.empty")}</EmptyState>
            ) : (
              settings.puppets.map((p) => (
                <SettingRow key={p.client.id} label={p.client.name} hint={`${t(`os.${p.client.os}`)} · ${p.address}`}>
                  <Presence state={seen === null ? "checking" : online.has(p.client.id) ? "online" : "offline"} />
                </SettingRow>
              ))
            )
          ) : (
            <SettingRow
              label={lanMaster?.name ?? (seen === null ? t("puppets.checking") : t("dashboard.noMaster"))}
              hint={lanMaster ? t(`os.${lanMaster.os}`) : t("dashboard.noMasterHint")}
            >
              <Presence state={seen === null ? "checking" : lanMaster ? "online" : "offline"} />
            </SettingRow>
          )}
        </Panel>

        <Panel title={t("nav.displays")} action={go("displays")}>
          <SettingRow label={t("dashboard.screens")} hint={ignored ? t("dashboard.ignored", { count: ignored }) : undefined}>
            <Value>{layout.displays.length}</Value>
          </SettingRow>
          <SettingRow label={t("displays.profiles")}>
            <Value>{settings.active_profile ?? t("dashboard.noProfile")}</Value>
          </SettingRow>
        </Panel>

        <Panel title={t("general.shortcuts")} action={go("settings")}>
          {(["next_display", "pause_sharing"] as const).map((k) => (
            <SettingRow key={k} label={t(`general.shortcut.${k}`)}>
              {general.shortcuts[k] ? <Keys value={general.shortcuts[k]} os={client.os} /> : <Value muted>{t("general.notSet")}</Value>}
            </SettingRow>
          ))}
          <SettingRow label={t("general.panicKey")}>
            <Keys value={general.panic.key} os={client.os} />
            <Value muted>{t("general.times", { count: general.panic.count })}</Value>
          </SettingRow>
        </Panel>

        <Panel title={t("nav.network")} action={go("network")}>
          <SettingRow label={t("pages.network.interface")}>
            <Value>{network.interface ?? t("pages.network.all")}</Value>
          </SettingRow>
          <SettingRow label={t("dashboard.encryption")}>
            <Value muted={!network.password}>{t(network.password ? "dashboard.on" : "dashboard.off")}</Value>
          </SettingRow>
        </Panel>
      </div>
    </Page>
  );
}

function Value({ children, muted }: { children: ReactNode; muted?: boolean }) {
  return <span className={cn("max-w-48 truncate text-sm font-semibold", muted && "font-medium text-muted-foreground")}>{children}</span>;
}

function Presence({ state }: { state: "checking" | "online" | "offline" }) {
  const { t } = useTranslation();
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs font-semibold",
        state === "online" ? "border-ok/30 bg-ok/10 text-ok" : "border-border text-muted-foreground",
      )}
    >
      <span
        aria-hidden
        className={cn(
          "size-1.5 rounded-full",
          state === "online" ? "bg-ok" : "bg-muted-foreground/50",
          state === "checking" && "motion-safe:animate-pulse",
        )}
      />
      {t(`puppets.${state}`)}
    </span>
  );
}
