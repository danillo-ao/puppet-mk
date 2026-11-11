import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Plus, RotateCw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { EmptyState, Panel } from "@/components/layout/PageHeader";
import { field } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { Peer, Settings } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { cn } from "@/lib/utils";

/** Spec 3 §3: the master lists, adds (found on the LAN or by address), removes and restarts its puppets. */
export function PuppetManager({
  settings,
  onSettingsChange,
}: {
  settings: Settings;
  onSettingsChange: (s: Settings) => void;
}) {
  const { t } = useTranslation();
  const fail = useCallback((e: unknown) => toast.error(t("errors.backend", { message: String(e) })), [t]);
  // null while scanning. Also tells which managed puppets are online right now.
  const [seen, setSeen] = useState<Peer[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);

  const scan = useCallback(() => {
    setSeen(null);
    backend.discoverPeers().then(setSeen, (e) => {
      setSeen([]);
      fail(e);
    });
  }, [fail]);
  useEffect(scan, [scan]);

  const run = <T,>(key: string, p: Promise<T>, done: (v: T) => void) => {
    setBusy(key);
    p.then(done, fail).finally(() => setBusy(null));
  };

  const managed = new Set(settings.puppets.map((p) => p.client.id));
  const online = new Set(seen?.map((p) => p.client.id));
  const available = seen?.filter((p) => p.client.mode === "puppet" && !managed.has(p.client.id)) ?? [];

  return (
    <Panel
      title={t("puppets.title")}
      action={
        <Button variant="outline" size="sm" aria-expanded={adding} onClick={() => setAdding((a) => !a)}>
          <Plus className="transition-transform duration-300 ease-(--ease-out) group-aria-expanded/button:rotate-45" />
          {t("puppets.add")}
        </Button>
      }
    >
      {adding && (
        <div className="bg-muted/35 p-4 animate-in fade-in slide-in-from-top-1 duration-300 ease-(--ease-out)">
          <div className="flex items-center justify-between gap-4">
            <p className="text-sm font-semibold">{t("puppets.found")}</p>
            <Button variant="ghost" size="sm" onClick={scan} disabled={!seen}>
              <RotateCw className={cn(!seen && "motion-safe:animate-spin")} />
              {t("pages.network.refresh")}
            </Button>
          </div>
          <ul aria-busy={!seen} className="mt-2 grid gap-1.5">
            {!seen && (
              <li className="flex items-center gap-2 text-sm text-muted-foreground">
                <span aria-hidden className="size-1.5 rounded-full bg-role motion-safe:animate-pulse" />
                {t("puppets.scanning")}
              </li>
            )}
            {seen && available.length === 0 && <li className="text-sm text-muted-foreground">{t("puppets.noneFound")}</li>}
            {available.map((p) => (
              <li
                key={p.client.id}
                className="flex items-center justify-between gap-4 rounded-lg border bg-card px-3 py-2 animate-in fade-in slide-in-from-left-1 duration-300"
              >
                <PeerLabel peer={p} />
                <Button
                  size="sm"
                  disabled={busy !== null}
                  onClick={() => run(`add:${p.client.id}`, backend.addPuppet(p), onSettingsChange)}
                >
                  {t("puppets.addThis")}
                </Button>
              </li>
            ))}
          </ul>
          <ManualAdd disabled={busy !== null} onAdded={onSettingsChange} />
        </div>
      )}

      {settings.puppets.length === 0 ? (
        <EmptyState>{t("pages.clients.empty")}</EmptyState>
      ) : (
        <ul className="divide-y">
          {settings.puppets.map((p) => {
            const id = p.client.id;
            const up = online.has(id);
            return (
              <li
                key={id}
                className={cn(
                  "flex items-center gap-3 px-4 py-2.5 transition-[background-color,opacity] duration-200 hover:bg-muted/30",
                  seen && !up && "opacity-70",
                )}
              >
                <span
                  aria-hidden
                  className="grid size-9 shrink-0 place-items-center rounded-lg bg-(--puppet)/12 text-sm font-extrabold text-(--puppet) uppercase"
                >
                  {p.client.name.slice(0, 1)}
                </span>
                <PeerLabel peer={p} className="min-w-0 flex-1" />
                <span
                  className={cn(
                    "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs font-semibold",
                    seen && up ? "border-ok/30 bg-ok/10 text-ok" : "text-muted-foreground",
                  )}
                >
                  <span aria-hidden className="relative flex size-1.5">
                    {seen && up && <span className="absolute inset-0 rounded-full bg-ok motion-safe:animate-ping" />}
                    <span className={cn("relative size-1.5 rounded-full", seen && up ? "bg-ok" : "bg-muted-foreground/50")} />
                  </span>
                  {!seen ? t("puppets.checking") : up ? t("puppets.online") : t("puppets.offline")}
                </span>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy !== null}
                  onClick={() =>
                    run(`restart:${id}`, backend.restartPuppet(id), () =>
                      toast.success(t("puppets.restartSent", { name: p.client.name })),
                    )
                  }
                >
                  <RotateCw />
                  {t("puppets.restart")}
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  className="hover:bg-destructive/10 hover:text-destructive"
                  aria-label={t("puppets.remove", { name: p.client.name })}
                  title={t("puppets.remove", { name: p.client.name })}
                  disabled={busy !== null}
                  onClick={() => run(`remove:${id}`, backend.removePuppet(id), onSettingsChange)}
                >
                  <Trash2 />
                </Button>
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}

function PeerLabel({ peer, className }: { peer: Peer; className?: string }) {
  const { t } = useTranslation();
  return (
    <span className={cn("min-w-0", className)}>
      <span className="block truncate text-sm font-semibold">{peer.client.name}</span>
      <span className="block truncate font-mono text-xs text-muted-foreground">
        {t(`os.${peer.client.os}`)} · {peer.address}
      </span>
    </span>
  );
}

/** Fallback when discovery cannot see the puppet (other subnet, discovery off, firewall). */
function ManualAdd({ disabled, onAdded }: { disabled: boolean; onAdded: (s: Settings) => void }) {
  const { t } = useTranslation();
  const [address, setAddress] = useState("");
  const [pending, setPending] = useState(false);
  const [notFound, setNotFound] = useState<string | null>(null);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const target = address.trim();
    if (!target) return;
    setPending(true);
    setNotFound(null);
    backend
      .addPuppetByAddress(target)
      .then(
        (s) => {
          if (s) {
            onAdded(s);
            setAddress("");
          } else setNotFound(target);
        },
        (err) => toast.error(t("errors.backend", { message: String(err) })),
      )
      .finally(() => setPending(false));
  };

  return (
    <form onSubmit={submit} className="mt-4 border-t pt-4">
      <label htmlFor="puppet-address" className="text-sm font-semibold">
        {t("puppets.manual")}
      </label>
      <p className="mt-0.5 text-[13px] text-muted-foreground">{t("puppets.manualHint")}</p>
      <div className="mt-3 flex gap-2">
        <input
          id="puppet-address"
          value={address}
          onChange={(e) => setAddress(e.target.value)}
          placeholder="192.168.1.20"
          autoComplete="off"
          spellCheck={false}
          aria-invalid={notFound !== null}
          aria-describedby={notFound ? "puppet-address-error" : undefined}
          className={`${field} w-64 font-mono aria-invalid:border-warn`}
        />
        <Button type="submit" className="h-8" disabled={disabled || pending || !address.trim()}>
          {pending ? t("puppets.probing") : t("puppets.addThis")}
        </Button>
      </div>
      {notFound && (
        <p id="puppet-address-error" role="alert" className="mt-2 text-sm font-semibold text-warn animate-in fade-in slide-in-from-top-1">
          {t("puppets.notFound", { address: notFound })}
        </p>
      )}
    </form>
  );
}
