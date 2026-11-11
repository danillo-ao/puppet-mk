import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Panel } from "@/components/layout/PageHeader";
import { SettingRow, checkbox, select } from "@/components/layout/SettingRow";
import {
  MAX_PANIC_COUNT,
  type GeneralSettings,
  type Modifier,
  type PreventSwitch,
  type Settings,
  type Shortcuts,
} from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { KeyRecorder, keyParts } from "./KeyRecorder";

const prevent = ["in_corners", "in_full_screen", "in_maximized", "while_mouse_pressed", "double_tap_override"] as const;
const shortcuts = ["next_display", "pause_sharing"] as const;
const holdModifiers: Modifier[] = ["control", "option", "shift", "command"];
const counts = Array.from({ length: MAX_PANIC_COUNT }, (_, i) => i + 1);

/** Spec 5: prevent switch, keyboard shortcuts, panic key, updates. */
export function GeneralSettingsForm({
  settings,
  onSettingsChange,
}: {
  settings: Settings;
  onSettingsChange: (s: Settings) => void;
}) {
  const { t } = useTranslation();
  const { general, client } = settings;
  const [pending, setPending] = useState(false);

  const save = (g: GeneralSettings) => {
    setPending(true);
    backend
      .setGeneralSettings(g)
      .then(onSettingsChange, (e) => toast.error(t("errors.backend", { message: String(e) })))
      .finally(() => setPending(false));
  };
  const setPrevent = (patch: Partial<PreventSwitch>) =>
    save({ ...general, prevent_switch: { ...general.prevent_switch, ...patch } });
  const setShortcut = (key: keyof Shortcuts, accel: string | null) => {
    const other = shortcuts.find((k) => k !== key && general.shortcuts[k] === accel);
    if (accel && other) {
      toast.error(t("general.shortcutTaken", { name: t(`general.shortcut.${other}`) }));
      return;
    }
    save({ ...general, shortcuts: { ...general.shortcuts, [key]: accel } });
  };
  // Labels for this machine's keyboard: on a PC, "command" is the Windows/Super key.
  const modLabel = (m: Modifier) => t(`general.modifier.${m}${client.os === "macos" ? "" : "Pc"}`);

  return (
    <fieldset disabled={pending} className="grid min-w-0 gap-6">
      <legend className="sr-only">{t("pages.settings.title")}</legend>

      <Panel title={t("general.preventSwitch")}>
      {prevent.map((key) => (
        <SettingRow key={key} htmlFor={`ps-${key}`} label={t(`general.prevent.${key}`)} hint={t(`general.prevent.${key}Hint`)}>
          <input
            id={`ps-${key}`}
            type="checkbox"
            role="switch"
            checked={general.prevent_switch[key]}
            onChange={(e) => setPrevent({ [key]: e.target.checked })}
            className={checkbox}
          />
        </SettingRow>
      ))}
      <SettingRow htmlFor="ps-hold" label={t("general.prevent.hold_modifier")} hint={t("general.prevent.hold_modifierHint")}>
        <select
          id="ps-hold"
          value={general.prevent_switch.hold_modifier ?? ""}
          onChange={(e) => setPrevent({ hold_modifier: (e.target.value || null) as Modifier | null })}
          className={`${select} w-40`}
        >
          <option value="">{t("general.prevent.always")}</option>
          {holdModifiers.map((m) => (
            <option key={m} value={m}>
              {modLabel(m)}
            </option>
          ))}
        </select>
      </SettingRow>

      </Panel>

      <Panel title={t("general.shortcuts")}>
      {shortcuts.map((key) => (
        <SettingRow key={key} htmlFor={`sc-${key}`} label={t(`general.shortcut.${key}`)} hint={t(`general.shortcut.${key}Hint`)}>
          <KeyRecorder
            id={`sc-${key}`}
            value={general.shortcuts[key]}
            os={client.os}
            withModifier
            onChange={(accel) => setShortcut(key, accel)}
            onClear={() => setShortcut(key, null)}
          />
        </SettingRow>
      ))}

      </Panel>

      <Panel title={t("general.panic")}>
      <SettingRow
        htmlFor="panic-key"
        label={t("general.panicKey")}
        hint={t("general.panicHint", { key: keyParts(general.panic.key, client.os).join(""), count: general.panic.count })}
      >
        <KeyRecorder
          id="panic-key"
          value={general.panic.key}
          os={client.os}
          withModifier={false}
          onChange={(key) => save({ ...general, panic: { ...general.panic, key } })}
        />
        <select
          aria-label={t("general.panicCount")}
          value={general.panic.count}
          onChange={(e) => save({ ...general, panic: { ...general.panic, count: Number(e.target.value) } })}
          className={`${select} w-28`}
        >
          {counts.map((n) => (
            <option key={n} value={n}>
              {t("general.times", { count: n })}
            </option>
          ))}
        </select>
      </SettingRow>

      </Panel>

      <Panel title={t("general.updates")}>
      <SettingRow htmlFor="up-check" label={t("general.checkUpdates")} hint={t("general.checkUpdatesHint")}>
        <input
          id="up-check"
          type="checkbox"
          role="switch"
          checked={general.updates.check}
          onChange={(e) => save({ ...general, updates: { ...general.updates, check: e.target.checked } })}
          className={checkbox}
        />
      </SettingRow>
      <SettingRow htmlFor="up-install" label={t("general.autoInstall")} hint={t("general.autoInstallHint")}>
        <input
          id="up-install"
          type="checkbox"
          role="switch"
          checked={general.updates.check && general.updates.auto_install}
          disabled={!general.updates.check}
          onChange={(e) => save({ ...general, updates: { ...general.updates, auto_install: e.target.checked } })}
          className={checkbox}
        />
      </SettingRow>
      </Panel>
    </fieldset>
  );
}
