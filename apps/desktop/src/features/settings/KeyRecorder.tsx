import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { Os } from "@/domain/settings";
import { cn } from "@/lib/utils";

// Canonical order, mirrored by the domain's shortcut validation.
const MODS = [
  ["Ctrl", "ctrlKey"],
  ["Alt", "altKey"],
  ["Shift", "shiftKey"],
  ["Meta", "metaKey"],
] as const;
const MOD_CODES = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/;

const macSymbols: Record<string, string> = { Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Meta: "⌘" };
const arrows: Record<string, string> = { ArrowLeft: "←", ArrowRight: "→", ArrowUp: "↑", ArrowDown: "↓" };

/** "Ctrl+Alt+KeyN" → ["⌃", "⌥", "N"] on macOS, ["Ctrl", "Alt", "N"] elsewhere. */
export function keyParts(accel: string, os: Os): string[] {
  return accel.split("+").map((p) => {
    if (p === "Meta") return os === "macos" ? "⌘" : os === "windows" ? "Win" : "Super";
    if (os === "macos" && macSymbols[p]) return macSymbols[p];
    return arrows[p] ?? p.replace(/^(Key|Digit)/, "");
  });
}

/** An accelerator as key caps. */
export function Keys({ value, os }: { value: string; os: Os }) {
  return keyParts(value, os).map((p, i) => (
    <kbd
      key={i}
      className="min-w-5 rounded-md border border-b-2 bg-muted px-1.5 text-center font-mono text-[11px] leading-[18px] font-semibold animate-in fade-in zoom-in-90 duration-200"
    >
      {p}
    </kbd>
  ));
}

/**
 * Click, then press the keys. `withModifier` (shortcuts) waits until a modifier is held with
 * the key; without it (panic key) the first key wins, Escape included.
 */
export function KeyRecorder({
  id,
  value,
  os,
  withModifier,
  onChange,
  onClear,
}: {
  id: string;
  value: string | null;
  os: Os;
  withModifier: boolean;
  onChange: (accel: string) => void;
  /** Shown only when set: shortcuts can be turned off, the panic key cannot. */
  onClear?: () => void;
}) {
  const { t } = useTranslation();
  const [recording, setRecording] = useState(false);
  const [needsModifier, setNeedsModifier] = useState(false);
  const ref = useRef<HTMLButtonElement>(null);
  const latest = useRef(onChange);
  latest.current = onChange;

  const stop = () => {
    setRecording(false);
    setNeedsModifier(false);
  };
  // On the window, not the button: WebKit (macOS) does not focus a clicked button, so the
  // button's own keydown never fired and nothing was recorded.
  useEffect(() => {
    if (!recording) return;
    const key = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (MOD_CODES.test(e.code)) return;
      const mods = MODS.filter(([, flag]) => e[flag]).map(([name]) => name);
      if (withModifier && mods.length === 0) {
        if (e.code === "Escape") return stop();
        return setNeedsModifier(true);
      }
      latest.current(withModifier ? [...mods, e.code].join("+") : e.code);
      stop();
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [recording, withModifier]);

  return (
    <div className="flex items-center gap-1">
      <button
        ref={ref}
        id={id}
        type="button"
        aria-live="polite"
        onClick={() => {
          ref.current?.focus();
          setRecording(true);
        }}
        onBlur={stop}
        className={cn(
          "flex h-8 min-w-20 items-center justify-center gap-1 rounded-lg border bg-background px-2 text-sm outline-none transition-[border-color,box-shadow,color] duration-150 ease-(--ease-out) hover:border-muted-foreground/40 focus-visible:border-role focus-visible:ring-3 focus-visible:ring-role/20 disabled:opacity-50",
          recording && "border-role text-role ring-3 ring-role/20",
        )}
      >
        {recording ? (
          <>
            <span aria-hidden className="mr-1 size-1.5 rounded-full bg-role motion-safe:animate-pulse" />
            {needsModifier ? t("general.needsModifier") : t("general.pressKeys")}
          </>
        ) : value ? (
          <Keys value={value} os={os} />
        ) : (
          <span className="text-muted-foreground">{t("general.notSet")}</span>
        )}
      </button>
      {onClear && value && !recording && (
        <Button variant="ghost" size="icon-sm" aria-label={t("general.clear")} onClick={onClear}>
          <X />
        </Button>
      )}
    </div>
  );
}
