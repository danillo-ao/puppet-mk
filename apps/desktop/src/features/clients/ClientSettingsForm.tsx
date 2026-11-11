import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { SectionLabel } from "@/components/layout/PageHeader";
import { SettingRow } from "@/components/layout/SettingRow";
import {
  MAX_FILE_TRANSFER_MB,
  type ClientSettings,
  type MacosSettings,
  type Modifier,
  type Settings,
} from "@/domain/settings";
import { backend } from "@/infrastructure/backend";

const toggles = ["sync_caps_lock", "sync_clipboard", "file_transfer", "discoverable"] as const;
const modifiers: Modifier[] = ["command", "control", "option", "shift"];

const checkbox = "size-4 shrink-0 accent-(--role) outline-none focus-visible:ring-3 focus-visible:ring-ring/50";
const field =
  "h-8 rounded-md border bg-card px-2 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50";

/** Spec 3 §2: how this machine behaves when controlled. Shown to both modes; the master adds its puppet list. */
export function ClientSettingsForm({
  settings,
  onSettingsChange,
}: {
  settings: Settings;
  onSettingsChange: (s: Settings) => void;
}) {
  const { t } = useTranslation();
  const { behavior, macos } = settings;
  const [pending, setPending] = useState(false);
  const [limit, setLimit] = useState(String(behavior.file_transfer_limit_mb));
  useEffect(() => setLimit(String(behavior.file_transfer_limit_mb)), [behavior.file_transfer_limit_mb]);

  const save = (b: ClientSettings, m: MacosSettings) => {
    setPending(true);
    backend
      .setClientSettings(b, m)
      .then(onSettingsChange, (e) => toast.error(t("errors.backend", { message: String(e) })))
      .finally(() => setPending(false));
  };
  const setBehavior = (patch: Partial<ClientSettings>) => save({ ...behavior, ...patch }, macos);

  const commitLimit = () => {
    const mb = Math.min(MAX_FILE_TRANSFER_MB, Math.max(1, Math.round(Number(limit)) || 1));
    setLimit(String(mb));
    if (mb !== behavior.file_transfer_limit_mb) setBehavior({ file_transfer_limit_mb: mb });
  };

  return (
    <fieldset disabled={pending} className="grid">
      <legend className="sr-only">{t("clientSettings.title")}</legend>
      {toggles.map((key) => (
        <SettingRow
          key={key}
          htmlFor={`cs-${key}`}
          label={t(`clientSettings.${key}`)}
          hint={t(`clientSettings.${key}Hint`, { max: MAX_FILE_TRANSFER_MB })}
        >
          {key === "file_transfer" && (
            <>
              <input
                type="number"
                inputMode="numeric"
                min={1}
                max={MAX_FILE_TRANSFER_MB}
                aria-label={t("clientSettings.limit")}
                value={limit}
                disabled={!behavior.file_transfer}
                onChange={(e) => setLimit(e.target.value)}
                onBlur={commitLimit}
                onKeyDown={(e) => e.key === "Enter" && commitLimit()}
                className={`${field} w-20 text-right tabular-nums`}
              />
              <span className="mr-3 text-sm text-muted-foreground">MB</span>
            </>
          )}
          <input
            id={`cs-${key}`}
            type="checkbox"
            role="switch"
            checked={behavior[key]}
            onChange={(e) => setBehavior({ [key]: e.target.checked })}
            className={checkbox}
          />
        </SettingRow>
      ))}

      {settings.client.os === "macos" && (
        <>
          <SectionLabel>{t("clientSettings.macos")}</SectionLabel>
          <SettingRow htmlFor="cs-iohid" label={t("clientSettings.iohid")} hint={t("clientSettings.iohidHint")}>
            <input
              id="cs-iohid"
              type="checkbox"
              role="switch"
              checked={macos.iohid_simulation}
              onChange={(e) => save(behavior, { ...macos, iohid_simulation: e.target.checked })}
              className={checkbox}
            />
          </SettingRow>
          {modifiers.map((key) => (
            <SettingRow
              key={key}
              htmlFor={`cs-mod-${key}`}
              label={t(`clientSettings.modifier.${key}`)}
              hint={key === "command" ? t("clientSettings.modifierHint") : undefined}
            >
              <select
                id={`cs-mod-${key}`}
                value={macos.modifier_map[key]}
                onChange={(e) =>
                  save(behavior, { ...macos, modifier_map: { ...macos.modifier_map, [key]: e.target.value as Modifier } })
                }
                className={`${field} w-36`}
              >
                {modifiers.map((m) => (
                  <option key={m} value={m}>
                    {t(`clientSettings.actsAs.${m}`)}
                  </option>
                ))}
              </select>
            </SettingRow>
          ))}
        </>
      )}
    </fieldset>
  );
}
