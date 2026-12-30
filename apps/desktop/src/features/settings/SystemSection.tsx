import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Panel } from "@/components/layout/PageHeader";
import { SettingRow, checkbox } from "@/components/layout/SettingRow";
import { Button } from "@/components/ui/button";
import type { Settings, SystemStatus } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";
import { cn } from "@/lib/utils";

/**
 * Spec 5: start with the OS, keep working on the lock screen, (Windows) run elevated so
 * administrator windows keep working (spec 11), and (macOS) the privacy permissions. All read from the OS, so it re-reads when the window regains focus: the user
 * flips permissions in System Settings and comes back.
 */
export function SystemSection({
  settings,
  onSettingsChange,
}: {
  settings: Settings;
  onSettingsChange: (s: Settings) => void;
}) {
  const { t } = useTranslation();
  const [status, setStatus] = useState<SystemStatus | null>(null);
  const [pending, setPending] = useState(false);
  const fail = useCallback((e: unknown) => toast.error(t("errors.backend", { message: String(e) })), [t]);

  const read = useCallback(() => backend.getSystemStatus().then(setStatus, fail), [fail]);
  useEffect(() => {
    read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [read]);

  const save = <T,>(p: Promise<T>, apply: (result: T) => void) => {
    setPending(true);
    p.then(apply, fail).finally(() => setPending(false));
  };
  const run = (p: Promise<SystemStatus>) => save(p, setStatus);

  const lock = status?.lock_screen;
  return (
    <>
      <fieldset disabled={!status || pending} className="min-w-0">
        <Panel title={t("general.startup")}>
        <SettingRow htmlFor="sys-login" label={t("general.launchAtLogin")} hint={t("general.launchAtLoginHint")}>
          <input
            id="sys-login"
            type="checkbox"
            role="switch"
            checked={status?.launch_at_login ?? false}
            onChange={(e) => run(backend.setLaunchAtLogin(e.target.checked))}
            className={checkbox}
          />
        </SettingRow>
        <SettingRow htmlFor="sys-minimized" label={t("general.startMinimized")} hint={t("general.startMinimizedHint")}>
          <input
            id="sys-minimized"
            type="checkbox"
            role="switch"
            checked={settings.start_minimized}
            onChange={(e) => save(backend.setStartMinimized(e.target.checked), onSettingsChange)}
            className={checkbox}
          />
        </SettingRow>
        <SettingRow
          htmlFor="sys-lock"
          label={t("general.lockScreen")}
          hint={t(`general.lockScreenHint.${lock ?? "off"}`)}
        >
          {(lock === "on" || lock === "off") && (
            <input
              id="sys-lock"
              type="checkbox"
              role="switch"
              checked={lock === "on"}
              onChange={(e) => run(backend.setRunOnLockScreen(e.target.checked))}
              className={checkbox}
            />
          )}
        </SettingRow>
        {status?.elevated != null && (
          <SettingRow
            htmlFor="sys-elevated"
            label={t("general.elevated")}
            hint={t(status.elevated ? "general.elevatedHint.on" : "general.elevatedHint.off")}
          >
            <input
              id="sys-elevated"
              type="checkbox"
              role="switch"
              checked={status.elevated}
              onChange={(e) => run(backend.setElevated(e.target.checked))}
              className={checkbox}
            />
          </SettingRow>
        )}
        </Panel>
      </fieldset>

      {settings.client.os === "macos" && status && status.permissions.length > 0 && (
        <Panel title={t("general.permissions")}>
          {status.permissions.map(({ kind, granted }) => (
            <SettingRow key={kind} label={t(`general.permission.${kind}`)} hint={t(`general.permission.${kind}Hint`)}>
              <span
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs font-semibold",
                  granted ? "border-ok/30 bg-ok/10 text-ok" : "border-warn/30 bg-warn/10 text-warn",
                )}
              >
                <span aria-hidden className={cn("size-1.5 rounded-full", granted ? "bg-ok" : "bg-warn motion-safe:animate-pulse")} />
                {t(granted ? "general.granted" : "general.notGranted")}
              </span>
              {!granted && (
                <Button size="sm" disabled={pending} onClick={() => run(backend.requestPermission(kind))}>
                  {t("general.grant")}
                </Button>
              )}
            </SettingRow>
          ))}
        </Panel>
      )}
    </>
  );
}
