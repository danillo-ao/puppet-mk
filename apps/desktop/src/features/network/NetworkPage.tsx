import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { RotateCw } from "lucide-react";
import { toast } from "sonner";
import type { SectionProps } from "@/app/App";
import { Page } from "@/components/layout/PageHeader";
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
  if (interfaces && selected && !byName.has(selected)) {
    rows.push({ name: selected, label: selected, detail: t("pages.network.missing"), missing: true });
  }

  return (
    <Page title={t("pages.network.title")} lead={t("pages.network.lead")}>
      <div className="flex items-end justify-between gap-4 border-t pt-5 pb-3">
        <div>
          <p className="font-semibold">{t("pages.network.interface")}</p>
          <p className="mt-1 max-w-[60ch] text-sm text-muted-foreground">{t("pages.network.interfaceHint")}</p>
        </div>
        <Button variant="ghost" size="sm" onClick={refresh} disabled={!interfaces}>
          <RotateCw className={cn(!interfaces && "motion-safe:animate-spin")} />
          {t("pages.network.refresh")}
        </Button>
      </div>

      <fieldset disabled={!settings || pending} aria-busy={!interfaces} className="grid gap-2">
        <legend className="sr-only">{t("pages.network.interface")}</legend>
        {rows.map((r) => (
          <label
            key={r.name ?? ""}
            className={cn(
              "flex cursor-pointer items-center gap-3.5 rounded-lg border bg-card px-4 py-3 transition-[border-color] duration-150 hover:border-input has-checked:border-role has-focus-visible:ring-3 has-focus-visible:ring-ring/50 has-disabled:cursor-default has-disabled:opacity-60",
            )}
          >
            <input
              type="radio"
              name="network-interface"
              checked={selected === r.name}
              onChange={() => choose(r.name)}
              className="size-4 shrink-0 accent-(--role) outline-none"
            />
            <span className="min-w-0">
              <span className="block truncate font-semibold">{r.label}</span>
              <span
                className={cn(
                  "block truncate text-sm",
                  r.missing ? "font-semibold text-warn" : r.name ? "font-mono text-muted-foreground" : "text-muted-foreground",
                )}
              >
                {r.detail}
              </span>
            </span>
          </label>
        ))}
        {interfaces?.length === 0 && <p className="px-1 text-sm text-muted-foreground">{t("pages.network.none")}</p>}
      </fieldset>
      {settings && (
        <PasswordForm key={settings.network.password} saved={settings.network.password} onSaved={onSettingsChange} />
      )}
    </Page>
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
    <form onSubmit={submit} className="mt-8 border-t pt-5">
      <label htmlFor="network-password" className="font-semibold">
        {t("pages.network.password")}
      </label>
      <p className="mt-1 max-w-[60ch] text-sm text-muted-foreground">
        {t(saved ? "pages.network.passwordOn" : "pages.network.passwordOff")}
      </p>
      <div className="mt-3 flex gap-2">
        <input
          id="network-password"
          type="password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoComplete="new-password"
          className="h-8 w-64 rounded-md border bg-background px-2.5 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
        />
        <Button type="submit" size="sm" variant="outline" className="h-8" disabled={pending || password === saved}>
          {t("pages.network.passwordSave")}
        </Button>
      </div>
    </form>
  );
}
