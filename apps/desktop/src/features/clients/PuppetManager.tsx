import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Plus, RotateCw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { EmptyState, SectionLabel } from "@/components/layout/PageHeader";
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
    <div>
      <div className="flex items-end justify-between gap-4">
        <SectionLabel className="mt-0">{t("puppets.title")}</SectionLabel>
        <Button variant="ghost" size="sm" aria-expanded={adding} onClick={() => setAdding((a) => !a)}>
          <Plus />
          {t("puppets.add")}
        </Button>
      </div>

      {adding && (
        <div className="mt-2 mb-4 rounded-lg border bg-card p-4">
          <div className="flex items-center justify-between gap-4">
            <p className="font-semibold">{t("puppets.found")}</p>
            <Button variant="ghost" size="sm" onClick={scan} disabled={!seen}>
              <RotateCw className={cn(!seen && "motion-safe:animate-spin")} />
              {t("pages.network.refresh")}
            </Button>
          </div>
          <ul aria-busy={!seen} className="mt-2 grid gap-1">
            {!seen && <li className="text-sm text-muted-foreground">{t("puppets.scanning")}</li>}
            {seen && available.length === 0 && <li className="text-sm text-muted-foreground">{t("puppets.noneFound")}</li>}
            {available.map((p) => (
              <li key={p.client.id} className="flex items-center justify-between gap-4 py-1">
                <PeerLabel peer={p} />
                <Button
                  size="sm"
                  variant="outline"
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
        <ul className="grid gap-2">
          {settings.puppets.map((p) => {
            const id = p.client.id;
            const up = online.has(id);
            return (
              <li key={id} className="flex items-center gap-3.5 rounded-lg border bg-card px-4 py-3">
                <span
                  aria-hidden
                  className={cn("size-2.5 shrink-0 rounded-full", seen && up ? "bg-ok" : "bg-muted-foreground/40")}
                />
                <PeerLabel peer={p} className="min-w-0 flex-1" />
                <span className={cn("text-sm", up ? "text-ok" : "text-muted-foreground")}>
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
    </div>
  );
}

function PeerLabel({ peer, className }: { peer: Peer; className?: string }) {
  const { t } = useTranslation();
  return (
    <span className={cn("min-w-0", className)}>
      <span className="block truncate font-semibold">{peer.client.name}</span>
      <span className="block truncate font-mono text-sm text-muted-foreground">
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
      <label htmlFor="puppet-address" className="font-semibold">
        {t("puppets.manual")}
      </label>
      <p className="mt-1 text-sm text-muted-foreground">{t("puppets.manualHint")}</p>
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
          className="h-8 w-64 rounded-md border bg-background px-2.5 font-mono text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-warn"
        />
        <Button type="submit" size="sm" variant="outline" className="h-8" disabled={disabled || pending || !address.trim()}>
          {pending ? t("puppets.probing") : t("puppets.addThis")}
        </Button>
      </div>
      {notFound && (
        <p id="puppet-address-error" role="alert" className="mt-2 text-sm font-semibold text-warn">
          {t("puppets.notFound", { address: notFound })}
        </p>
      )}
    </form>
  );
}
