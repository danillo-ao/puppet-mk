import { useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { RotateCw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import type { SectionProps } from "@/app/App";
import { EmptyState, Page, SectionLabel } from "@/components/layout/PageHeader";
import { SettingRow } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { Display, DisplaySettings, Settings } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { cn } from "@/lib/utils";

const checkbox = "size-4 shrink-0 accent-(--role) outline-none focus-visible:ring-3 focus-visible:ring-ring/50";
const options = ["wrap_around", "equalize"] as const;

/**
 * Spec 4: both modes arrange the shared layout and set the switching options; the master
 * also turns puppet displays on/off and keeps profiles of the arrangement.
 */
export function DisplaysPage({ settings, onSettingsChange }: SectionProps) {
  const { t } = useTranslation();
  const fail = useCallback((e: unknown) => toast.error(t("errors.backend", { message: String(e) })), [t]);
  const [scanning, setScanning] = useState(false);
  const [pending, setPending] = useState(false);

  const refresh = useCallback(() => {
    setScanning(true);
    backend.refreshDisplays().then(onSettingsChange, fail).finally(() => setScanning(false));
  }, [fail, onSettingsChange]);
  useEffect(refresh, [refresh]);

  const run = (p: Promise<Settings>) => {
    setPending(true);
    return p.then(onSettingsChange, fail).finally(() => setPending(false));
  };

  if (!settings) return <Page title={t("pages.displays.title")} lead={t("pages.displays.lead")} />;
  const master = settings.client.mode === "master";
  const displays = settings.layout.displays;
  const owner = (d: Display) =>
    d.client === settings.client.id
      ? settings.client.name
      : (settings.puppets.find((p) => p.client.id === d.client)?.client.name ?? t("role.master"));
  const remote = displays.filter((d) => d.client !== settings.client.id);
  const setOption = (patch: Partial<DisplaySettings>) =>
    run(backend.setDisplaySettings({ ...settings.display_settings, ...patch }));

  return (
    <Page title={t("pages.displays.title")} lead={t("pages.displays.lead")}>
      <div className="flex items-end justify-between gap-4 pb-3">
        <p className="max-w-[60ch] text-sm text-muted-foreground">
          {settings.active_profile
            ? t("displays.activeProfile", { name: settings.active_profile })
            : t("displays.arrangeHint")}
        </p>
        <Button variant="ghost" size="sm" onClick={refresh} disabled={scanning}>
          <RotateCw className={cn(scanning && "motion-safe:animate-spin")} />
          {t("pages.network.refresh")}
        </Button>
      </div>

      {displays.length === 0 ? (
        <EmptyState>{scanning ? t("displays.reading") : t("pages.displays.empty")}</EmptyState>
      ) : (
        <Arrangement
          displays={displays}
          localClient={settings.client.id}
          owner={owner}
          disabled={pending}
          onMove={(id, x, y) => run(backend.moveDisplay(id, x, y))}
        />
      )}
      {!scanning && displays.length > 0 && remote.length === 0 && (
        <p className="mt-3 text-sm text-muted-foreground">{t("pages.displays.empty")}</p>
      )}

      <fieldset disabled={pending}>
        {master && remote.length > 0 && (
          <>
            <SectionLabel>{t("displays.useTitle")}</SectionLabel>
            {remote.map((d) => (
              <SettingRow
                key={d.id}
                htmlFor={`use-${d.id}`}
                label={`${d.name} · ${owner(d)}`}
                hint={t(d.enabled ? "displays.useOn" : "displays.useOff")}
              >
                <input
                  id={`use-${d.id}`}
                  type="checkbox"
                  checked={d.enabled}
                  onChange={(e) => run(backend.setDisplayEnabled(d.id, e.target.checked))}
                  className={checkbox}
                />
              </SettingRow>
            ))}
          </>
        )}

        <SectionLabel>{t("displays.switching")}</SectionLabel>
        {options.map((key) => (
          <SettingRow key={key} htmlFor={`ds-${key}`} label={t(`displays.${key}`)} hint={t(`displays.${key}Hint`)}>
            <input
              id={`ds-${key}`}
              type="checkbox"
              checked={settings.display_settings[key]}
              onChange={(e) => setOption({ [key]: e.target.checked })}
              className={checkbox}
            />
          </SettingRow>
        ))}
      </fieldset>

      {master && <Profiles settings={settings} disabled={pending} run={run} />}
    </Page>
  );
}

/** Canvas fit: logical px → screen px, frozen while dragging so the view does not jump. */
type Fit = { k: number; ox: number; oy: number };
const CANVAS_H = 300;
const PAD = 24;

function fitFor(displays: Display[], width: number): Fit {
  const xs = displays.flatMap((d) => [d.bounds.x, d.bounds.x + d.bounds.w]);
  const ys = displays.flatMap((d) => [d.bounds.y, d.bounds.y + d.bounds.h]);
  const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const k = Math.min((width - PAD * 2) / (maxX - minX), (CANVAS_H - PAD * 2) / (maxY - minY));
  // Centre the arrangement.
  return { k, ox: (width - (maxX - minX) * k) / 2 - minX * k, oy: (CANVAS_H - (maxY - minY) * k) / 2 - minY * k };
}

function Arrangement({
  displays,
  localClient,
  owner,
  disabled,
  onMove,
}: {
  displays: Display[];
  localClient: string;
  owner: (d: Display) => string;
  disabled: boolean;
  onMove: (id: string, x: number, y: number) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Pointer drag: where it started, and the preview position in logical px.
  const drag = useRef<{ id: string; px: number; py: number; x: number; y: number; fit: Fit } | null>(null);
  const [preview, setPreview] = useState<{ id: string; x: number; y: number } | null>(null);
  const live = fitFor(displays, width || 1);
  const fit = drag.current?.fit ?? live;

  const commit = (id: string, x: number, y: number) => onMove(id, Math.round(x), Math.round(y)).finally(() => setPreview(null));

  const down = (e: PointerEvent, d: Display) => {
    if (disabled || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { id: d.id, px: e.clientX, py: e.clientY, x: d.bounds.x, y: d.bounds.y, fit: live };
  };
  const move = (e: PointerEvent) => {
    const g = drag.current;
    if (!g) return;
    setPreview({ id: g.id, x: g.x + (e.clientX - g.px) / g.fit.k, y: g.y + (e.clientY - g.py) / g.fit.k });
  };
  const up = () => {
    const g = drag.current;
    drag.current = null;
    if (!g) return;
    if (preview && preview.id === g.id && Math.hypot(preview.x - g.x, preview.y - g.y) * g.fit.k > 2) {
      commit(g.id, preview.x, preview.y);
    } else setPreview(null);
  };
  // Keyboard: arrows nudge 20 px (100 with Shift); the backend snaps, so a move into a
  // neighbour is refused by staying put.
  const key = (e: KeyboardEvent, d: Display) => {
    const step = e.shiftKey ? 100 : 20;
    const delta = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
    if (!delta || disabled) return;
    e.preventDefault();
    commit(d.id, d.bounds.x + delta[0], d.bounds.y + delta[1]);
  };

  return (
    <div
      ref={ref}
      role="group"
      aria-label={t("displays.canvas")}
      className="relative overflow-hidden rounded-lg border bg-sidebar"
      style={{ height: CANVAS_H }}
    >
      {width > 0 &&
        displays.map((d) => {
          const at = preview?.id === d.id ? preview : d.bounds;
          const local = d.client === localClient;
          const native = `${Math.round(d.bounds.w * d.scale)}×${Math.round(d.bounds.h * d.scale)}`;
          return (
            <button
              key={d.id}
              type="button"
              disabled={disabled && preview?.id !== d.id}
              onPointerDown={(e) => down(e, d)}
              onPointerMove={move}
              onPointerUp={up}
              onPointerCancel={up}
              onKeyDown={(e) => key(e, d)}
              aria-label={t("displays.boxLabel", { name: d.name, owner: owner(d), size: native })}
              title={t("displays.info", { name: d.name, size: native, scale: Math.round(d.scale * 100), owner: owner(d) })}
              className={cn(
                "absolute flex cursor-grab touch-none flex-col items-start justify-end overflow-hidden rounded-[3px] border-2 bg-card p-2 text-left outline-none select-none active:cursor-grabbing focus-visible:ring-3 focus-visible:ring-ring/50",
                local ? "border-role" : "border-input",
                !d.enabled && "border-dashed opacity-50",
                preview?.id === d.id && "z-10",
              )}
              style={{
                left: at.x * fit.k + fit.ox,
                top: at.y * fit.k + fit.oy,
                width: d.bounds.w * fit.k,
                height: d.bounds.h * fit.k,
              }}
            >
              <span className="w-full truncate text-xs font-semibold">{d.name}</span>
              <span className="w-full truncate text-[11px] text-muted-foreground">{owner(d)}</span>
              <span className="w-full truncate font-mono text-[11px] text-muted-foreground tabular-nums">{native}</span>
            </button>
          );
        })}
    </div>
  );
}

function Profiles({
  settings,
  disabled,
  run,
}: {
  settings: Settings;
  disabled: boolean;
  run: (p: Promise<Settings>) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [name, setName] = useState("");
  const save = (e: FormEvent) => {
    e.preventDefault();
    if (name.trim()) run(backend.saveProfile(name.trim())).then(() => setName(""));
  };
  const exists = settings.profiles.some((p) => p.name === name.trim());

  return (
    <>
      <SectionLabel>{t("displays.profiles")}</SectionLabel>
      <p className="mb-3 max-w-[68ch] text-sm text-muted-foreground">{t("displays.profilesHint")}</p>
      {settings.profiles.length > 0 && (
        <ul className="mb-4 grid gap-2">
          {settings.profiles.map((p) => {
            const active = p.name === settings.active_profile;
            return (
              <li
                key={p.name}
                className={cn("flex items-center gap-3.5 rounded-lg border bg-card px-4 py-2.5", active && "border-role")}
              >
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-semibold">{p.name}</span>
                  <span className="block text-sm text-muted-foreground">
                    {t("displays.profileCount", { count: p.layout.displays.length })}
                  </span>
                </span>
                {active ? (
                  <span className="text-sm font-semibold text-role">{t("displays.active")}</span>
                ) : (
                  <Button size="sm" variant="outline" disabled={disabled} onClick={() => run(backend.activateProfile(p.name))}>
                    {t("displays.activate")}
                  </Button>
                )}
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t("displays.deleteProfile", { name: p.name })}
                  title={t("displays.deleteProfile", { name: p.name })}
                  disabled={disabled}
                  onClick={() => run(backend.deleteProfile(p.name))}
                >
                  <Trash2 />
                </Button>
              </li>
            );
          })}
        </ul>
      )}
      <form onSubmit={save} className="flex gap-2">
        <label htmlFor="profile-name" className="sr-only">
          {t("displays.profileName")}
        </label>
        <input
          id="profile-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("displays.profileName")}
          autoComplete="off"
          className="h-8 w-64 rounded-md border bg-background px-2.5 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
        />
        <Button type="submit" size="sm" variant="outline" className="h-8" disabled={disabled || !name.trim()}>
          {exists ? t("displays.overwrite") : t("displays.saveProfile")}
        </Button>
      </form>
    </>
  );
}
