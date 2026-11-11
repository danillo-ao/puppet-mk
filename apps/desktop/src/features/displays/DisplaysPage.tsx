import { useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { RotateCw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import type { SectionProps } from "@/app/App";
import { EmptyState, Page, Panel } from "@/components/layout/PageHeader";
import { SettingRow, checkbox, field, select } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { Display, DisplaySettings, Settings } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { cn } from "@/lib/utils";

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
      <Panel
        title={t("displays.canvas")}
        hint={
          <>
            {t(master ? "displays.arrangeHintMaster" : "displays.arrangeHint")}
            {settings.active_profile && <> {t("displays.activeProfile", { name: settings.active_profile })}</>}
          </>
        }
        action={
          <div className="flex items-center gap-1.5">
            {/* Spec 8: toggle profiles right where the arrangement is. */}
            {master && settings.profiles.length > 0 && (
              <select
                aria-label={t("displays.profiles")}
                value={settings.active_profile ?? ""}
                disabled={pending}
                onChange={(e) => run(backend.activateProfile(e.target.value))}
                className={`${select} h-7 w-44 text-[13px]`}
              >
                {!settings.active_profile && (
                  <option value="" disabled>
                    {t("displays.noProfile")}
                  </option>
                )}
                {settings.profiles.map((p) => (
                  <option key={p.name} value={p.name}>
                    {p.name}
                  </option>
                ))}
              </select>
            )}
            <Button variant="ghost" size="sm" onClick={refresh} disabled={scanning}>
              <RotateCw className={cn(scanning && "motion-safe:animate-spin")} />
              {t("pages.network.refresh")}
            </Button>
          </div>
        }
      >
        {displays.length === 0 ? (
          <EmptyState>{scanning ? t("displays.reading") : t("pages.displays.empty")}</EmptyState>
        ) : (
          <div className="p-2">
            <Arrangement
              displays={displays}
              localClient={settings.client.id}
              owner={owner}
              disabled={pending}
              onMove={(id, x, y) => run(backend.moveDisplay(id, x, y))}
              onToggle={master ? (d) => run(backend.setDisplayEnabled(d.id, !d.enabled)) : undefined}
            />
          </div>
        )}
        {!scanning && displays.length > 0 && remote.length === 0 && (
          <p className="px-4 py-2.5 text-[13px] text-muted-foreground">{t("pages.displays.empty")}</p>
        )}
      </Panel>

      <fieldset disabled={pending} className="grid min-w-0 gap-6">
        <Panel title={t("displays.switching")}>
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
        </Panel>
      </fieldset>

      {master && <Profiles settings={settings} owner={owner} disabled={pending} run={run} />}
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
  onToggle,
}: {
  displays: Display[];
  localClient: string;
  owner: (d: Display) => string;
  disabled: boolean;
  onMove: (id: string, x: number, y: number) => Promise<unknown>;
  /** Master: turns a puppet's screen on/off from the screen itself. */
  onToggle?: (d: Display) => void;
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
      className="relative overflow-hidden rounded-lg bg-muted/40 bg-[radial-gradient(var(--border)_1px,transparent_1px)] bg-size-[14px_14px]"
      style={{ height: CANVAS_H }}
    >
      {width > 0 &&
        displays.map((d) => {
          const at = preview?.id === d.id ? preview : d.bounds;
          const local = d.client === localClient;
          const native = `${Math.round(d.bounds.w * d.scale)}×${Math.round(d.bounds.h * d.scale)}`;
          const dragging = preview?.id === d.id;
          return (
            <div
              key={d.id}
              className={cn(
                "absolute",
                // Snap back into place after a drop; follow the pointer 1:1 while dragging.
                dragging ? "z-10" : "transition-[left,top] duration-300 ease-(--ease-out)",
              )}
              style={{
                left: at.x * fit.k + fit.ox,
                top: at.y * fit.k + fit.oy,
                width: d.bounds.w * fit.k,
                height: d.bounds.h * fit.k,
              }}
            >
              <button
                type="button"
                disabled={disabled && !dragging}
                onPointerDown={(e) => down(e, d)}
                onPointerMove={move}
                onPointerUp={up}
                onPointerCancel={up}
                onKeyDown={(e) => key(e, d)}
                aria-label={t("displays.boxLabel", { name: d.name, owner: owner(d), size: native })}
                title={t("displays.info", { name: d.name, size: native, scale: Math.round(d.scale * 100), owner: owner(d) })}
                className={cn(
                  "absolute inset-0 flex cursor-grab touch-none flex-col items-start justify-end overflow-hidden rounded-md border-2 p-2 text-left shadow-[0_2px_8px_-2px_rgb(0_0_0/0.18)] outline-none select-none active:cursor-grabbing focus-visible:ring-3 focus-visible:ring-role/30",
                  dragging
                    ? "scale-[1.02] shadow-[0_12px_28px_-8px_rgb(0_0_0/0.35)]"
                    : "transition-[scale,box-shadow,opacity] duration-300 ease-(--ease-out) hover:shadow-[0_6px_16px_-6px_rgb(0_0_0/0.3)]",
                  local ? "border-role bg-[color-mix(in_srgb,var(--card),var(--role)_10%)]" : "border-input bg-card",
                  // Off: still on the canvas, hatched and faded, so it can be turned back on.
                  !d.enabled &&
                    "border-dashed bg-[repeating-linear-gradient(135deg,transparent_0_6px,color-mix(in_srgb,var(--border)_70%,transparent)_6px_7px)] text-muted-foreground opacity-60 shadow-none",
                )}
              >
                {/* Menu-bar strip: role colour on this machine's screens. */}
                <span aria-hidden className={cn("absolute inset-x-0 top-0 h-1.5", local ? "bg-role/70" : "bg-input/70")} />
                {!d.enabled && (
                  <span className="mb-auto rounded-full border bg-background px-1.5 font-mono text-[10px] tracking-[0.08em] uppercase">
                    {t("displays.ignoredTag")}
                  </span>
                )}
                <span className="w-full truncate text-xs font-semibold">{d.name}</span>
                <span className="w-full truncate text-[11px] text-muted-foreground">{owner(d)}</span>
                <span className="w-full truncate font-mono text-[11px] text-muted-foreground tabular-nums">{native}</span>
              </button>
              {onToggle && !local && !dragging && (
                <input
                  type="checkbox"
                  role="switch"
                  checked={d.enabled}
                  disabled={disabled}
                  onChange={() => onToggle(d)}
                  aria-label={t("displays.use", { name: d.name, owner: owner(d) })}
                  title={t(d.enabled ? "displays.useOn" : "displays.useOff")}
                  className={cn(checkbox, "absolute top-3 right-2 z-10 origin-top-right scale-[0.8]")}
                />
              )}
            </div>
          );
        })}
    </div>
  );
}

/** A profile's arrangement in miniature: this machine's screens in the role colour. */
function Thumb({ displays, local }: { displays: Display[]; local: string }) {
  if (displays.length === 0) return <span aria-hidden className="h-9 w-14 shrink-0 rounded-md border border-dashed" />;
  const xs = displays.flatMap((d) => [d.bounds.x, d.bounds.x + d.bounds.w]);
  const ys = displays.flatMap((d) => [d.bounds.y, d.bounds.y + d.bounds.h]);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  const [w, h] = [Math.max(...xs) - x, Math.max(...ys) - y];
  // Adjacent screens share an edge; a small inset keeps them apart.
  const gap = Math.max(w, h) * 0.015;
  return (
    <svg aria-hidden viewBox={`${x} ${y} ${w} ${h}`} className="h-9 w-14 shrink-0 overflow-visible">
      {displays.map((d) => (
        <rect
          key={d.id}
          x={d.bounds.x + gap}
          y={d.bounds.y + gap}
          width={Math.max(d.bounds.w - gap * 2, 1)}
          height={Math.max(d.bounds.h - gap * 2, 1)}
          rx={gap * 2}
          vectorEffect="non-scaling-stroke"
          strokeWidth={1.25}
          strokeDasharray={d.enabled ? undefined : "2 2"}
          className={cn(
            d.client === local ? "fill-role/25 stroke-role" : "fill-card stroke-muted-foreground/70",
            !d.enabled && "opacity-50",
          )}
        />
      ))}
    </svg>
  );
}

function Profiles({
  settings,
  owner,
  disabled,
  run,
}: {
  settings: Settings;
  owner: (d: Display) => string;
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
    <Panel title={t("displays.profiles")} hint={t("displays.profilesHint")}>
      {settings.profiles.length > 0 && (
        <ul className="divide-y">
          {settings.profiles.map((p) => {
            const active = p.name === settings.active_profile;
            return (
              <li
                key={p.name}
                className={cn(
                  "relative flex items-center gap-3 px-4 py-2.5 transition-colors duration-200",
                  active ? "bg-role/6" : "hover:bg-muted/30",
                )}
              >
                {active && <span aria-hidden className="absolute top-2 bottom-2 left-0 w-[3px] rounded-r-full bg-role" />}
                <Thumb displays={p.layout.displays} local={settings.client.id} />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-sm font-semibold">{p.name}</span>
                  <span className="block truncate text-xs text-muted-foreground">
                    <span className="font-mono">{t("displays.profileCount", { count: p.layout.displays.length })}</span>
                    {" · "}
                    {[...new Set(p.layout.displays.map(owner))].join(", ")}
                  </span>
                </span>
                {active ? (
                  <span className="rounded-full bg-role/12 px-2 py-0.5 text-xs font-semibold text-role">{t("displays.active")}</span>
                ) : (
                  <Button size="sm" variant="outline" disabled={disabled} onClick={() => run(backend.activateProfile(p.name))}>
                    {t("displays.activate")}
                  </Button>
                )}
                <Button
                  size="icon-sm"
                  variant="ghost"
                  className="hover:bg-destructive/10 hover:text-destructive"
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
      <form onSubmit={save} className="flex gap-2 bg-muted/25 px-4 py-3">
        <label htmlFor="profile-name" className="sr-only">
          {t("displays.profileName")}
        </label>
        <input
          id="profile-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={t("displays.profileName")}
          autoComplete="off"
          className={`${field} min-w-0 flex-1`}
        />
        <Button type="submit" className="h-8" disabled={disabled || !name.trim()}>
          {exists ? t("displays.overwrite") : t("displays.saveProfile")}
        </Button>
      </form>
    </Panel>
  );
}
