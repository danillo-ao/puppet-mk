import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Pencil, RotateCw, TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import type { SectionProps } from "@/app/App";
import { Page, Panel } from "@/components/layout/PageHeader";
import { SettingRow, field, select } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { NetworkInterface } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { cn } from "@/lib/utils";

type Row = { name: string | null; label: string; detail: string; missing?: boolean };

/** Spec 2: by default every interface is used; the user can pin Puppet MK to one. */
export function NetworkPage({ settings, onSettingsChange }: SectionProps) {
  const { t } = useTranslation();
  const [interfaces, setInterfaces] = useState<NetworkInterface[] | null>(null);
  const [pending, setPending] = useState(false);
  const fail = useCallback((e: unknown) => toast.error(t("errors.backend", { message: String(e) })), [t]);

  const refresh = useCallback(() => {
    setInterfaces(null);
    backend.listNetworkInterfaces().then(setInterfaces, fail);
  }, [fail]);
  useEffect(refresh, [refresh]);

  const selected = settings?.network.interface ?? null;
  const choose = (name: string | null) => {
    if (name === selected) return;
    setPending(true);
    backend.setNetworkInterface(name).then(onSettingsChange, fail).finally(() => setPending(false));
  };

  // One row per interface name; its addresses joined.
  const byName = new Map<string, Row>();
  for (const i of interfaces ?? []) {
    const row = byName.get(i.name);
    if (row) row.detail += `, ${i.ip}`;
    else byName.set(i.name, { name: i.name, label: i.label, detail: i.label === i.name ? i.ip : `${i.name} · ${i.ip}` });
  }
  const rows: Row[] = [{ name: null, label: t("pages.network.all"), detail: t("pages.network.allHint") }, ...byName.values()];
  // While loading, keep the saved choice listed so the select still shows it.
  if (selected && !byName.has(selected)) {
    rows.push({ name: selected, label: selected, detail: interfaces ? t("pages.network.missing") : "", missing: !!interfaces });
  }
  const current = rows.find((r) => r.name === selected) ?? rows[0];

  return (
    <Page title={t("pages.network.title")} lead={t("pages.network.lead")}>
      <Panel
        action={
          <Button variant="ghost" size="sm" onClick={refresh} disabled={!interfaces}>
            <RotateCw className={cn(!interfaces && "motion-safe:animate-spin")} />
            {t("pages.network.refresh")}
          </Button>
        }
      >
        <SettingRow
          htmlFor="network-interface"
          label={t("pages.network.interface")}
          hint={t("pages.network.interfaceHint")}
          extra={
            <p
              key={current.name ?? ""}
              aria-live="polite"
              className={cn(
                "mt-2 flex items-center gap-2 text-[13px] animate-in fade-in duration-300",
                current.missing ? "font-semibold text-warn" : current.name ? "font-mono text-role" : "text-muted-foreground",
              )}
            >
              <span aria-hidden className={cn("size-1.5 shrink-0 rounded-full", current.missing ? "bg-warn" : "bg-role")} />
              {interfaces?.length === 0 ? t("pages.network.none") : current.detail}
            </p>
          }
        >
          <select
            id="network-interface"
            value={selected ?? ""}
            disabled={!settings || pending || !interfaces}
            aria-busy={!interfaces}
            onChange={(e) => choose(e.target.value || null)}
            className={`${select} w-60`}
          >
            {rows.map((r) => (
              <option key={r.name ?? ""} value={r.name ?? ""}>
                {r.name && r.label !== r.name ? `${r.label} (${r.name})` : r.label}
              </option>
            ))}
          </select>
        </SettingRow>
      </Panel>
      {settings && (
        <PasswordForm key={settings.network.password} saved={settings.network.password} onSaved={onSettingsChange} />
      )}
      {settings && (
        <PortsForm
          key={`${settings.network.discovery_port}:${settings.network.session_port}`}
          discovery={settings.network.discovery_port}
          session={settings.network.session_port}
          onSaved={onSettingsChange}
        />
      )}
    </Page>
  );
}

/** Locked behind Edit: a mismatch with the other clients silently splits the LAN. */
function PortsForm({
  discovery,
  session,
  onSaved,
}: {
  discovery: number;
  session: number;
  onSaved: SectionProps["onSettingsChange"];
}) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState(false);
  const [ports, setPorts] = useState({ discovery: String(discovery), session: String(session) });
  const [pending, setPending] = useState(false);
  const d = Number(ports.discovery);
  const s = Number(ports.session);
  const valid = [d, s].every((p) => Number.isInteger(p) && p >= 1024 && p <= 65535) && d !== s;
  const changed = d !== discovery || s !== session;
  const cancel = () => {
    setPorts({ discovery: String(discovery), session: String(session) });
    setEditing(false);
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    setPending(true);
    backend
      .setNetworkPorts(d, s)
      .then((saved) => {
        onSaved(saved);
        toast.success(t("pages.network.portsSaved"));
      }, (err) => toast.error(t("errors.backend", { message: String(err) })))
      .finally(() => setPending(false));
  };
  const input = (id: string, key: keyof typeof ports) => (
    <input
      id={id}
      type="number"
      inputMode="numeric"
      min={1024}
      max={65535}
      value={ports[key]}
      disabled={!editing || pending}
      onChange={(e) => setPorts((p) => ({ ...p, [key]: e.target.value }))}
      className={`${field} w-28 font-mono`}
    />
  );
  return (
    <Panel
      action={
        !editing && (
          <Button variant="ghost" size="sm" onClick={() => setEditing(true)}>
            <Pencil />
            {t("pages.network.portsEdit")}
          </Button>
        )
      }
    >
      <form onSubmit={submit}>
        <SettingRow htmlFor="network-discovery-port" label={t("pages.network.discoveryPort")} hint={t("pages.network.discoveryPortHint")}>
          {input("network-discovery-port", "discovery")}
        </SettingRow>
        <SettingRow htmlFor="network-session-port" label={t("pages.network.sessionPort")} hint={t("pages.network.sessionPortHint")}>
          {input("network-session-port", "session")}
        </SettingRow>
        {editing && (
          <div className="space-y-3 border-t px-4 py-3 animate-in fade-in duration-200">
            <div role="note" className="rounded-lg border border-warn/30 bg-warn/8 px-3 py-2.5 text-[13px] leading-snug">
              <p className="flex items-center gap-2 font-semibold text-warn">
                <TriangleAlert className="size-4 shrink-0" aria-hidden />
                {t("pages.network.portsWarning")}
              </p>
              <ul className="mt-1.5 list-disc space-y-1 pl-5 text-muted-foreground">
                <li>{t("pages.network.portsStepAll")}</li>
                <li>{t("pages.network.portsStepRange")}</li>
                <li>{t("pages.network.portsStepRestart")}</li>
              </ul>
            </div>
            {!valid && (
              <p role="alert" className="text-sm font-semibold text-warn">
                {t("pages.network.portsInvalid")}
              </p>
            )}
            <div className="flex justify-end gap-2">
              <Button type="button" variant="ghost" className="h-8" onClick={cancel} disabled={pending}>
                {t("pages.network.portsCancel")}
              </Button>
              <Button type="submit" className="h-8" disabled={pending || !valid || !changed}>
                {t("pages.network.passwordSave")}
              </Button>
            </div>
          </div>
        )}
      </form>
    </Panel>
  );
}

/** Same password on every client: sessions are encrypted and only those clients connect. */
function PasswordForm({ saved, onSaved }: { saved: string; onSaved: SectionProps["onSettingsChange"] }) {
  const { t } = useTranslation();
  const [password, setPassword] = useState(saved);
  const [pending, setPending] = useState(false);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    setPending(true);
    backend
      .setNetworkPassword(password)
      .then((s) => {
        onSaved(s);
        toast.success(t("pages.network.passwordSaved"));
      }, (err) => toast.error(t("errors.backend", { message: String(err) })))
      .finally(() => setPending(false));
  };
  return (
    <Panel>
      <form onSubmit={submit}>
        <SettingRow
          htmlFor="network-password"
          label={t("pages.network.password")}
          hint={t(saved ? "pages.network.passwordOn" : "pages.network.passwordOff")}
        >
          <input
            id="network-password"
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="new-password"
            className={`${field} w-48`}
          />
          <Button type="submit" className="h-8" disabled={pending || password === saved}>
            {t("pages.network.passwordSave")}
          </Button>
        </SettingRow>
      </form>
    </Panel>
  );
}
