import { useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent, type KeyboardEvent, type PointerEvent } from "react";
import { flushSync } from "react-dom";
import { useTranslation } from "react-i18next";
import { Check, Lock, LockOpen, PencilRuler, RotateCw, Trash2, TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import type { SectionProps } from "@/app/App";
import { EmptyState, Page, Panel } from "@/components/layout/PageHeader";
import { SettingRow, checkbox, field, select } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { Display, DisplaySettings, Rect, Settings, Zone, ZoneKind } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { cn } from "@/lib/utils";

const options = ["wrap_around", "equalize"] as const;

/**
 * Spec 4: the master arranges the shared layout, sets the switching options, turns puppet
 * displays on/off and keeps profiles of the arrangement. Spec 15: a puppet only mirrors it.
 */
export function DisplaysPage({ settings, onSettingsChange }: SectionProps) {
  const { t } = useTranslation();
  const fail = useCallback((e: unknown) => toast.error(t("errors.backend", { message: String(e) })), [t]);
  const [scanning, setScanning] = useState(false);
  const [pending, setPending] = useState(false);
  // Spec 13: the display whose zones are being drawn, and the one that morphs between the
  // arrangement and the editor (kept after closing so it can shrink back into place).
  const [editing, setEditing] = useState<string | null>(null);
  const [morph, setMorph] = useState<string | null>(null);
  const openZones = (id: string) => {
    flushSync(() => setMorph(id));
    viewTransition(() => setEditing(id));
  };
  const closeZones = () => viewTransition(() => setEditing(null));

  const refresh = useCallback(() => {
    setScanning(true);
    backend
      .refreshDisplays()
      .then(onSettingsChange, fail)
      .finally(() => setScanning(false));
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
  const setOption = (patch: Partial<DisplaySettings>) => run(backend.setDisplaySettings({ ...settings.display_settings, ...patch }));
  const edited = master ? displays.find((d) => d.id === editing) : undefined;
  // Spec 14: the active profile is locked, so nothing may change the arrangement.
  const locked = settings.profiles.some((p) => p.locked && p.name === settings.active_profile);

  return (
    <Page title={t("pages.displays.title")} lead={t("pages.displays.lead")}>
      <Panel
        title={edited ? t("displays.zoneCanvas", { name: edited.name }) : t("displays.canvas")}
        hint={
          locked ? (
            <span className="flex items-start gap-1.5">
              <Lock aria-hidden className="mt-0.5 size-3.5 shrink-0 text-role" />
              {t(master ? "displays.lockedHintMaster" : "displays.lockedHint", { name: settings.active_profile })}
            </span>
          ) : edited ? (
            t("displays.zonesHint")
          ) : (
            <>
              {t(master ? "displays.arrangeHintMaster" : "displays.arrangeHint")}
              {settings.active_profile && (
                <>
                  {" "}
                  {t("displays.activeProfile", {
                    name: settings.active_profile,
                  })}
                </>
              )}
            </>
          )
        }
        action={
          edited ? (
            <Button size="sm" onClick={closeZones}>
              <Check />
              {t("displays.done")}
            </Button>
          ) : (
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
          )
        }
      >
        {edited ? (
          <div className="p-2">
            <ZoneEditor
              key={edited.id}
              display={edited}
              owner={owner(edited)}
              local={edited.client === settings.client.id}
              disabled={pending || locked}
              onChange={(zones) => run(backend.setDisplayZones(edited.id, zones))}
              onClose={closeZones}
            />
          </div>
        ) : displays.length === 0 ? (
          <EmptyState>{scanning ? t("displays.reading") : t("pages.displays.empty")}</EmptyState>
        ) : (
          <div className="p-2">
            <Arrangement
              displays={displays}
              localClient={settings.client.id}
              owner={owner}
              disabled={pending}
              locked={locked}
              onMove={master ? (id, x, y, reach) => run(backend.moveDisplay(id, x, y, reach)) : undefined}
              onToggle={master ? (d) => run(backend.setDisplayEnabled(d.id, !d.enabled)) : undefined}
              onEditZones={master ? openZones : undefined}
              morph={morph}
            />
          </div>
        )}
        {!scanning && displays.length > 0 && remote.length === 0 && (
          <p className="px-4 py-2.5 text-[13px] text-muted-foreground">{t("pages.displays.empty")}</p>
        )}
      </Panel>

      <fieldset disabled={pending || !master} className="grid min-w-0 gap-6">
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

/** Animate a state change with the View Transitions API where the webview has it (and the
 * user allows motion); otherwise just apply it. */
function viewTransition(update: () => void) {
  const doc = document as Document & {
    startViewTransition?: (cb: () => void) => unknown;
  };
  if (!doc.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return update();
  doc.startViewTransition(() => flushSync(update));
}

/** Canvas fit: logical px → screen px, frozen while dragging so the view does not jump. */
type Fit = { k: number; ox: number; oy: number };
const CANVAS_H = 300;
const PAD = 24;
/** Screen px within which a dragged display snaps to its neighbours (spec 13). */
const SNAP_PX = 12;

function fitFor(displays: Display[], width: number): Fit {
  const xs = displays.flatMap((d) => [d.bounds.x, d.bounds.x + d.bounds.w]);
  const ys = displays.flatMap((d) => [d.bounds.y, d.bounds.y + d.bounds.h]);
  const [minX, maxX, minY, maxY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const k = Math.min((width - PAD * 2) / (maxX - minX), (CANVAS_H - PAD * 2) / (maxY - minY));
  // Centre the arrangement.
  return {
    k,
    ox: (width - (maxX - minX) * k) / 2 - minX * k,
    oy: (CANVAS_H - (maxY - minY) * k) / 2 - minY * k,
  };
}

function Arrangement({
  displays,
  localClient,
  owner,
  disabled: busy,
  locked,
  onMove,
  onToggle,
  onEditZones,
  morph,
}: {
  displays: Display[];
  localClient: string;
  owner: (d: Display) => string;
  disabled: boolean;
  /** Spec 14: the controls stay visible but do nothing. */
  locked: boolean;
  /** Master only: a puppet's canvas just mirrors the master's arrangement (spec 15). */
  onMove?: (id: string, x: number, y: number, reach: number) => Promise<unknown>;
  /** Master: turns a puppet's screen on/off from the screen itself. */
  onToggle?: (d: Display) => void;
  /** Master: opens the zone editor of a screen (spec 13). */
  onEditZones?: (id: string) => void;
  /** The screen that morphs into / out of the zone editor. */
  morph: string | null;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  const disabled = busy || locked || !onMove;
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    // Measured now, not on the observer's first callback: the zone editor's morph back needs
    // the screens in the very first frame.
    setWidth(el.getBoundingClientRect().width);
    const ro = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Pointer drag: where it started, where the pointer has it (`raw`) and the next position
  // to ask the backend to snap. The preview shows the snapped place, so the magnet is felt
  // while dragging and pulling further breaks free.
  type Drag = {
    id: string;
    px: number;
    py: number;
    x: number;
    y: number;
    fit: Fit;
    raw?: Point;
    ask?: Point;
    busy?: boolean;
  };
  const drag = useRef<Drag | null>(null);
  const [preview, setPreview] = useState<{
    id: string;
    x: number;
    y: number;
  } | null>(null);
  const live = fitFor(displays, width || 1);
  const fit = drag.current?.fit ?? live;

  const commit = (id: string, x: number, y: number, reach: number) =>
    onMove?.(id, Math.round(x), Math.round(y), reach).finally(() => setPreview(null));

  // One snap request in flight; the latest position waits for it.
  const snap = (g: Drag) => {
    const want = g.ask;
    if (g.busy || !want) return;
    g.ask = undefined;
    g.busy = true;
    backend
      .snapDisplay(g.id, want.x, want.y, SNAP_PX / g.fit.k)
      .then(
        (r) => drag.current === g && setPreview({ id: g.id, x: r.x, y: r.y }),
        () => drag.current === g && setPreview({ id: g.id, ...want }),
      )
      .finally(() => {
        g.busy = false;
        snap(g);
      });
  };
  const down = (e: PointerEvent, d: Display) => {
    if (disabled || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = {
      id: d.id,
      px: e.clientX,
      py: e.clientY,
      x: d.bounds.x,
      y: d.bounds.y,
      fit: live,
    };
  };
  const move = (e: PointerEvent) => {
    const g = drag.current;
    if (!g) return;
    g.raw = g.ask = {
      x: g.x + (e.clientX - g.px) / g.fit.k,
      y: g.y + (e.clientY - g.py) / g.fit.k,
    };
    // Follow the pointer until the first snap answer is back.
    setPreview((p) => (p?.id === g.id ? p : { id: g.id, ...g.raw! }));
    snap(g);
  };
  const up = () => {
    const g = drag.current;
    drag.current = null;
    if (!g) return;
    if (g.raw && Math.hypot(g.raw.x - g.x, g.raw.y - g.y) * g.fit.k > 2) {
      commit(g.id, g.raw.x, g.raw.y, SNAP_PX / g.fit.k);
    } else setPreview(null);
  };
  // Keyboard: arrows nudge 20 px (100 with Shift), free of the magnet; a move into a
  // neighbour is pushed back flush against it.
  const key = (e: KeyboardEvent, d: Display) => {
    const step = e.shiftKey ? 100 : 20;
    const delta = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, -step],
      ArrowDown: [0, step],
    }[e.key];
    if (!delta || disabled) return;
    e.preventDefault();
    commit(d.id, d.bounds.x + delta[0], d.bounds.y + delta[1], 0);
  };

  return (
    <div
      ref={ref}
      role="group"
      aria-label={t("displays.canvas")}
      className={cn(
        "relative overflow-hidden rounded-lg bg-muted/40 bg-[radial-gradient(var(--border)_1px,transparent_1px)] bg-size-[14px_14px]",
        locked && "ring-1 ring-role/25 ring-inset",
      )}
      style={{ height: CANVAS_H }}
    >
      {locked && (
        <span className="absolute top-2 left-2 z-20 flex items-center gap-1 rounded-full border border-role/30 bg-background/90 px-2 py-0.5 font-mono text-[10px] tracking-[0.08em] text-role uppercase shadow-sm">
          <Lock aria-hidden className="size-3" />
          {t("displays.lockedTag")}
        </span>
      )}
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
                "group absolute",
                // Snap back into place after a drop; follow the pointer 1:1 while dragging.
                dragging ? "z-10" : "transition-[left,top] duration-300 ease-(--ease-out)",
              )}
              style={{
                left: at.x * fit.k + fit.ox,
                top: at.y * fit.k + fit.oy,
                width: d.bounds.w * fit.k,
                height: d.bounds.h * fit.k,
                viewTransitionName: morph === d.id ? "zone-display" : undefined,
              }}
            >
              <button
                type="button"
                disabled={busy && !dragging}
                aria-disabled={locked || !onMove || undefined}
                onPointerDown={(e) => down(e, d)}
                onPointerMove={move}
                onPointerUp={up}
                onPointerCancel={up}
                onKeyDown={(e) => key(e, d)}
                aria-label={t("displays.boxLabel", {
                  name: d.name,
                  owner: owner(d),
                  size: native,
                })}
                title={t("displays.info", {
                  name: d.name,
                  size: native,
                  scale: Math.round(d.scale * 100),
                  owner: owner(d),
                })}
                className={cn(
                  "absolute inset-0 flex touch-none flex-col items-start justify-end overflow-hidden rounded-md border-2 p-2 text-left shadow-[0_2px_8px_-2px_rgb(0_0_0/0.18)] outline-none select-none focus-visible:ring-3 focus-visible:ring-role/30",
                  dragging
                    ? "scale-[1.02] shadow-[0_12px_28px_-8px_rgb(0_0_0/0.35)]"
                    : "transition-[scale,box-shadow,opacity] duration-300 ease-(--ease-out) hover:shadow-[0_6px_16px_-6px_rgb(0_0_0/0.3)]",
                  locked ? "cursor-not-allowed" : onMove ? "cursor-grab active:cursor-grabbing" : "cursor-default",
                  local ? "border-role bg-[color-mix(in_srgb,var(--card),var(--role)_10%)]" : "border-input bg-card",
                  // Off: still on the canvas, hatched and faded, so it can be turned back on.
                  !d.enabled &&
                    "border-dashed bg-[repeating-linear-gradient(135deg,transparent_0_6px,color-mix(in_srgb,var(--border)_70%,transparent)_6px_7px)] text-muted-foreground opacity-60 shadow-none",
                  d.missing && "border-dashed border-warn bg-warn/8 text-muted-foreground shadow-none",
                )}
              >
                <ZoneMarks zones={d.zones} />
                {/* Menu-bar strip: role colour on this machine's screens. */}
                <span aria-hidden className={cn("absolute inset-x-0 top-0 h-1.5", local ? "bg-role/70" : "bg-input/70")} />
                {d.missing ? (
                  <span
                    title={t("displays.missingHint")}
                    className="mb-auto flex items-center gap-1 rounded-full border border-warn/40 bg-background px-1.5 font-mono text-[10px] tracking-[0.08em] text-warn uppercase"
                  >
                    <TriangleAlert aria-hidden className="size-3" />
                    {t("displays.missingTag")}
                  </span>
                ) : (
                  !d.enabled && (
                    <span className="mb-auto rounded-full border bg-background px-1.5 font-mono text-[10px] tracking-[0.08em] uppercase">
                      {t("displays.ignoredTag")}
                    </span>
                  )
                )}
                <span className="w-full truncate text-xs font-semibold">{d.name}</span>
                <span className="w-full truncate text-[11px] text-muted-foreground">{owner(d)}</span>
                <span className="w-full truncate font-mono text-[11px] text-muted-foreground tabular-nums">{native}</span>
              </button>
              {!dragging && !d.missing && (onEditZones || (onToggle && !local)) && (
                <div className="absolute top-2.5 right-2 z-10 flex items-center gap-1">
                  {onEditZones && (
                    <button
                      type="button"
                      disabled={disabled}
                      onClick={() => onEditZones(d.id)}
                      aria-label={t("displays.editZones", { name: d.name })}
                      title={locked ? t("displays.lockedTag") : t("displays.editZones", { name: d.name })}
                      className="grid size-6 place-items-center rounded-md text-muted-foreground opacity-70 transition-[opacity,background-color,color] duration-150 ease-(--ease-out) outline-none group-hover:opacity-100 hover:bg-foreground/8 hover:text-foreground focus-visible:opacity-100 focus-visible:ring-3 focus-visible:ring-role/30 active:scale-95 [&_svg]:size-3.5"
                    >
                      <PencilRuler />
                    </button>
                  )}
                  {onToggle && !local && (
                    <input
                      type="checkbox"
                      role="switch"
                      checked={d.enabled}
                      disabled={disabled}
                      onChange={() => onToggle(d)}
                      aria-label={t("displays.use", {
                        name: d.name,
                        owner: owner(d),
                      })}
                      title={t(locked ? "displays.lockedTag" : d.enabled ? "displays.useOn" : "displays.useOff")}
                      className={cn(checkbox, "origin-right scale-[0.8]")}
                    />
                  )}
                </div>
              )}
            </div>
          );
        })}
    </div>
  );
}

type Point = { x: number; y: number };
const kinds: ZoneKind[] = ["dead", "block-in", "block-out"];
const kindStyle: Record<ZoneKind, string> = {
  // Pattern as well as colour: hatched wall, dashed way in, dotted way out.
  dead: "border-destructive bg-destructive/20 bg-[repeating-linear-gradient(135deg,transparent_0_5px,color-mix(in_srgb,var(--destructive)_40%,transparent)_5px_7px)]",
  "block-in": "border-dashed border-warn bg-warn/20",
  "block-out": "border-dotted border-puppet bg-puppet/20",
};
const pct = (v: number) => `${v * 100}%`;
const place = (r: Rect) => ({
  left: pct(r.x),
  top: pct(r.y),
  width: pct(r.w),
  height: pct(r.h),
});

/** A display's zones, drawn inside its box on the arrangement. */
function ZoneMarks({ zones }: { zones: Zone[] }) {
  return zones.map((z, i) => (
    <span key={i} aria-hidden className={cn("pointer-events-none absolute border", kindStyle[z.kind])} style={place(z.rect)} />
  ));
}

/** Fractions of the display: a side closer than this to a border sticks to it, so a zone
 * meant for an edge really reaches it. */
const STICK = 0.03;
/** Smallest zone side, as a fraction. */
const MIN_SIDE = 0.02;
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const stick = (v: number) => (v < STICK ? 0 : v > 1 - STICK ? 1 : v);
const r4 = (v: number) => Math.round(v * 1e4) / 1e4;
const overlaps = (a: Rect, b: Rect) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** Height of the drawing surface: the arrangement canvas minus the toolbar. */
const SURFACE_H = CANVAS_H - 76;

/** Spec 13, master only: draw a screen's zones. Fills the arrangement canvas while open. */
function ZoneEditor({
  display,
  owner,
  local,
  disabled,
  onChange,
  onClose,
}: {
  display: Display;
  owner: string;
  local: boolean;
  disabled: boolean;
  onChange: (zones: Zone[]) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const ref = useRef<HTMLDivElement>(null);
  const [zones, setZones] = useState(display.zones);
  const [selected, setSelected] = useState<number | null>(null);
  const [kind, setKind] = useState<ZoneKind>("dead");
  // `anchor` set: drawing or resizing from that fixed corner; else moving from `from`.
  const op = useRef<{
    i: number;
    isNew: boolean;
    anchor?: Point;
    from?: Point;
    start?: Rect;
    moved?: boolean;
  } | null>(null);
  useEffect(() => {
    if (!op.current) setZones(display.zones);
  }, [display.zones]);

  const save = (next: Zone[]) => {
    setZones(next);
    onChange(next).catch(() => setZones(display.zones));
  };
  const remove = (i: number) => {
    setSelected(null);
    save(zones.filter((_, j) => j !== i));
  };
  const pick = (k: ZoneKind) => {
    setKind(k);
    if (selected !== null && zones[selected] && zones[selected].kind !== k) {
      save(zones.map((z, j) => (j === selected ? { ...z, kind: k } : z)));
    }
  };

  const at = (e: PointerEvent): Point => {
    const r = ref.current!.getBoundingClientRect();
    return {
      x: clamp((e.clientX - r.left) / r.width, 0, 1),
      y: clamp((e.clientY - r.top) / r.height, 0, 1),
    };
  };
  const begin = (e: PointerEvent, i: number, anchor?: Point) => {
    if (disabled || e.button !== 0) return;
    e.stopPropagation();
    ref.current!.setPointerCapture(e.pointerId);
    const isNew = i === zones.length;
    op.current = isNew ? { i, isNew, anchor: at(e) } : { i, isNew, anchor, from: at(e), start: zones[i].rect };
    setSelected(isNew ? null : i);
  };
  const move = (e: PointerEvent) => {
    const o = op.current;
    if (!o) return;
    const p = at(e);
    let rect: Rect;
    if (o.anchor) {
      const q = { x: stick(p.x), y: stick(p.y) };
      rect = {
        x: Math.min(o.anchor.x, q.x),
        y: Math.min(o.anchor.y, q.y),
        w: Math.abs(q.x - o.anchor.x),
        h: Math.abs(q.y - o.anchor.y),
      };
    } else {
      const s = o.start!;
      const x = clamp(s.x + p.x - o.from!.x, 0, 1 - s.w);
      const y = clamp(s.y + p.y - o.from!.y, 0, 1 - s.h);
      rect = {
        ...s,
        x: x < STICK ? 0 : x + s.w > 1 - STICK ? 1 - s.w : x,
        y: y < STICK ? 0 : y + s.h > 1 - STICK ? 1 - s.h : y,
      };
    }
    rect = { x: r4(rect.x), y: r4(rect.y), w: r4(rect.w), h: r4(rect.h) };
    // Never onto another zone, and an existing one never shrinks to nothing.
    if (zones.some((z, j) => j !== o.i && overlaps(z.rect, rect))) return;
    if (!o.isNew && (rect.w < MIN_SIDE || rect.h < MIN_SIDE)) return;
    o.moved = true;
    const next = [...zones];
    next[o.i] = { kind: zones[o.i]?.kind ?? kind, rect };
    setZones(next);
  };
  const end = () => {
    const o = op.current;
    op.current = null;
    if (!o?.moved) return;
    const z = zones[o.i];
    if (o.isNew && (!z || z.rect.w < MIN_SIDE || z.rect.h < MIN_SIDE)) {
      setZones(zones.slice(0, o.i));
      return;
    }
    setSelected(o.i);
    save(zones);
  };

  const { w, h } = display.bounds;
  return (
    <div
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        if (selected !== null) setSelected(null);
        else onClose();
      }}
      className="flex flex-col overflow-hidden rounded-lg bg-muted/40 bg-[radial-gradient(var(--border)_1px,transparent_1px)] bg-size-[14px_14px]"
      style={{ height: CANVAS_H }}
    >
      <div className="flex min-h-11 flex-wrap items-center gap-2 px-2.5 pt-2.5" style={{ viewTransitionName: "zone-toolbar" }}>
        <div role="radiogroup" aria-label={t("displays.zoneKind")} className="flex rounded-lg border bg-muted/40 p-0.5">
          {kinds.map((k) => (
            <button
              key={k}
              type="button"
              role="radio"
              aria-checked={kind === k}
              disabled={disabled}
              onClick={() => pick(k)}
              className={cn(
                "flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[13px] transition-colors duration-150 outline-none focus-visible:ring-3 focus-visible:ring-role/30",
                kind === k ? "bg-background font-semibold shadow-sm" : "text-muted-foreground hover:text-foreground",
              )}
            >
              <span aria-hidden className={cn("size-2.5 rounded-sm border", kindStyle[k])} />
              {t(`displays.zoneKinds.${k}`)}
            </button>
          ))}
        </div>
        <span className="min-w-0 flex-1 text-xs text-muted-foreground">{t(`displays.zoneKinds.${kind}Hint`)}</span>
        {selected !== null && zones[selected] && (
          <Button
            size="sm"
            variant="ghost"
            className="hover:bg-destructive/10 hover:text-destructive"
            disabled={disabled}
            onClick={() => remove(selected)}
          >
            <Trash2 />
            {t("displays.deleteZone")}
          </Button>
        )}
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center p-4">
        <div
          ref={ref}
          role="group"
          aria-label={t("displays.zoneCanvas", { name: display.name })}
          onPointerDown={(e) => begin(e, zones.length)}
          onPointerMove={move}
          onPointerUp={end}
          onPointerCancel={end}
          className={cn(
            "relative max-h-full max-w-full cursor-crosshair touch-none overflow-hidden rounded-md border-2 shadow-[0_12px_28px_-10px_rgb(0_0_0/0.35)] select-none",
            local ? "border-role bg-[color-mix(in_srgb,var(--card),var(--role)_10%)]" : "border-input bg-card",
          )}
          style={{
            aspectRatio: `${w} / ${h}`,
            width: `min(100%, ${(SURFACE_H * w) / h}px)`,
            viewTransitionName: "zone-display",
          }}
        >
          {/* Same face as on the arrangement, so the morph reads as one screen growing. */}
          <span aria-hidden className={cn("absolute inset-x-0 top-0 h-1.5", local ? "bg-role/70" : "bg-input/70")} />
          <span aria-hidden className="pointer-events-none absolute bottom-2 left-2.5 text-xs text-muted-foreground/70">
            <span className="font-semibold">{display.name}</span> · {owner}
          </span>
          {zones.map((z, i) => (
            <button
              key={i}
              type="button"
              aria-pressed={selected === i}
              aria-label={t("displays.zoneLabel", {
                kind: t(`displays.zoneKinds.${z.kind}`),
                n: i + 1,
              })}
              onPointerDown={(e) => begin(e, i)}
              onFocus={() => setSelected(i)}
              onKeyDown={(e) => {
                if (e.key === "Delete" || e.key === "Backspace") {
                  e.preventDefault();
                  remove(i);
                }
              }}
              className={cn(
                "absolute cursor-move border-2 outline-none focus-visible:ring-3 focus-visible:ring-role/30",
                kindStyle[z.kind],
                selected === i && "z-10 ring-2 ring-role/50",
              )}
              style={place(z.rect)}
            >
              {selected === i &&
                [0, 1].flatMap((cx) =>
                  [0, 1].map((cy) => (
                    <span
                      key={`${cx}${cy}`}
                      aria-hidden
                      // The opposite corner stays put while this one is dragged.
                      onPointerDown={(e) =>
                        begin(e, i, {
                          x: cx ? z.rect.x : z.rect.x + z.rect.w,
                          y: cy ? z.rect.y : z.rect.y + z.rect.h,
                        })
                      }
                      className={cn(
                        "absolute size-3 -translate-1/2 rounded-full border-2 border-role bg-background",
                        cx === cy ? "cursor-nwse-resize" : "cursor-nesw-resize",
                      )}
                      style={{ left: pct(cx), top: pct(cy) }}
                    />
                  )),
                )}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

/** A profile's arrangement in miniature: this machine's screens in the role colour. */
function Thumb({ displays, local }: { displays: Display[]; local: string }) {
  if (displays.length === 0) return <span aria-hidden className="h-14 w-24 rounded-md border border-dashed" />;
  const xs = displays.flatMap((d) => [d.bounds.x, d.bounds.x + d.bounds.w]);
  const ys = displays.flatMap((d) => [d.bounds.y, d.bounds.y + d.bounds.h]);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  const [w, h] = [Math.max(...xs) - x, Math.max(...ys) - y];
  // Adjacent screens share an edge; a small inset keeps them apart.
  const gap = Math.max(w, h) * 0.015;
  return (
    <svg aria-hidden viewBox={`${x} ${y} ${w} ${h}`} className="h-14 w-full max-w-40 overflow-visible">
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
          strokeDasharray={d.enabled && !d.missing ? undefined : "2 2"}
          className={cn(
            d.missing ? "fill-warn/10 stroke-warn" : d.client === local ? "fill-role/25 stroke-role" : "fill-card stroke-muted-foreground/70",
            !d.enabled && !d.missing && "opacity-50",
          )}
        />
      ))}
    </svg>
  );
}

/** Spec 4 + 14: saved arrangements as cards; each can be used, locked or deleted. */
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
  const target = settings.profiles.find((p) => p.name === name.trim());

  return (
    <Panel title={t("displays.profiles")} hint={t("displays.profilesHint")}>
      {settings.profiles.length === 0 ? (
        <EmptyState>{t("displays.noProfiles")}</EmptyState>
      ) : (
        <ul className="grid gap-3 p-3 sm:grid-cols-2">
          {settings.profiles.map((p) => {
            const active = p.name === settings.active_profile;
            const missing = p.layout.displays.filter((d) => d.missing).length;
            return (
              <li
                key={p.name}
                className={cn(
                  "flex min-w-0 flex-col overflow-hidden rounded-lg border bg-card transition-[border-color,box-shadow] duration-200 ease-(--ease-out)",
                  active ? "border-role/60 shadow-[0_0_0_3px_color-mix(in_srgb,var(--role)_14%,transparent)]" : "hover:border-input",
                )}
              >
                <div className="relative grid h-24 place-items-center bg-muted/40 bg-[radial-gradient(var(--border)_1px,transparent_1px)] bg-size-[12px_12px] px-6 pt-6">
                  <Thumb displays={p.layout.displays} local={settings.client.id} />
                  <div className="absolute top-2 left-2 flex gap-1">
                    {active && (
                      <span className="rounded-full bg-role px-2 py-0.5 font-mono text-[10px] font-semibold tracking-[0.08em] text-role-foreground uppercase">
                        {t("displays.active")}
                      </span>
                    )}
                    {p.locked && (
                      <span className="flex items-center gap-1 rounded-full border border-role/30 bg-background/90 px-2 py-0.5 font-mono text-[10px] tracking-[0.08em] text-role uppercase">
                        <Lock aria-hidden className="size-3" />
                        {t("displays.lockedTag")}
                      </span>
                    )}
                  </div>
                </div>
                <div className="flex items-center gap-2 border-t px-3 py-2.5">
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-semibold">{p.name}</span>
                    <span className="block truncate text-xs text-muted-foreground">
                      <span className="font-mono">{t("displays.profileCount", { count: p.layout.displays.length })}</span>
                      {" · "}
                      {[...new Set(p.layout.displays.map(owner))].join(", ")}
                    </span>
                    {missing > 0 && (
                      <span className="mt-0.5 flex items-center gap-1 text-xs text-warn">
                        <TriangleAlert aria-hidden className="size-3" />
                        {t("displays.missingCount", { count: missing })}
                      </span>
                    )}
                  </span>
                  {!active && (
                    <Button size="sm" variant="outline" disabled={disabled} onClick={() => run(backend.activateProfile(p.name))}>
                      {t("displays.activate")}
                    </Button>
                  )}
                  <Button
                    size="icon-sm"
                    variant="ghost"
                    aria-pressed={p.locked}
                    aria-label={t(p.locked ? "displays.unlockProfile" : "displays.lockProfile", { name: p.name })}
                    title={t(p.locked ? "displays.unlockProfile" : "displays.lockProfile", { name: p.name })}
                    disabled={disabled}
                    onClick={() => run(backend.setProfileLocked(p.name, !p.locked))}
                    className={cn(p.locked && "bg-role/10 text-role hover:bg-role/15 hover:text-role")}
                  >
                    {p.locked ? <Lock /> : <LockOpen />}
                  </Button>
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
                </div>
              </li>
            );
          })}
        </ul>
      )}
      <form onSubmit={save} className="grid gap-1.5 bg-muted/25 px-4 py-3">
        <div className="flex gap-2">
          <label htmlFor="profile-name" className="sr-only">
            {t("displays.profileName")}
          </label>
          <input
            id="profile-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={t("displays.profileName")}
            autoComplete="off"
            aria-describedby={target?.locked ? "profile-name-locked" : undefined}
            className={`${field} min-w-0 flex-1`}
          />
          <Button type="submit" className="h-8" disabled={disabled || !name.trim() || target?.locked}>
            {target ? t("displays.overwrite") : t("displays.saveProfile")}
          </Button>
        </div>
        {target?.locked && (
          <p id="profile-name-locked" className="flex items-center gap-1 text-xs text-muted-foreground">
            <Lock aria-hidden className="size-3" />
            {t("displays.overwriteLocked", { name: target.name })}
          </p>
        )}
      </form>
    </Panel>
  );
}
