import { useEffect, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import type { GeneralSettings } from "@/domain/settings";

/**
 * Spec 6: one update state for the whole window, so the startup check and the About page
 * show the same thing. The updater plugin verifies the release signature before installing.
 */
export type UpdateState =
  | { status: "idle" | "checking" | "latest" }
  | { status: "available"; version: string }
  | { status: "installing"; version: string; /** 0–1, null until the size is known */ progress: number | null }
  | { status: "error"; message: string };

let state: UpdateState = { status: "idle" };
let pending: Update | null = null;
const listeners = new Set<() => void>();
const set = (next: UpdateState) => {
  state = next;
  listeners.forEach((l) => l());
};

export const useUpdateState = () =>
  useSyncExternalStore(
    (l) => (listeners.add(l), () => listeners.delete(l)),
    () => state,
  );

/** Asks the release repository for a newer version. Resolves to it, or null. */
export async function checkForUpdate(): Promise<Update | null> {
  if (state.status === "checking" || state.status === "installing") return pending;
  set({ status: "checking" });
  try {
    pending = await check();
    set(pending ? { status: "available", version: pending.version } : { status: "latest" });
  } catch (e) {
    set({ status: "error", message: String(e) });
  }
  return pending;
}

/** Downloads, installs and restarts. On Windows the installer closes the app itself. */
export async function installUpdate() {
  if (!pending || state.status === "installing") return;
  const { version } = pending;
  let total = 0;
  let done = 0;
  set({ status: "installing", version, progress: null });
  try {
    await pending.downloadAndInstall((e) => {
      if (e.event === "Started") total = e.data.contentLength ?? 0;
      if (e.event === "Progress") {
        done += e.data.chunkLength;
        set({ status: "installing", version, progress: total ? done / total : null });
      }
    });
    await relaunch();
  } catch (e) {
    set({ status: "error", message: String(e) });
  }
}

// ShareMouse checks on a timer too (`NextUpdate`); the app stays open for days.
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

/** Background check at startup and every few hours, per the Updates settings (spec 5). */
export function useAutoUpdate(prefs: GeneralSettings["updates"] | undefined) {
  const { t } = useTranslation();
  const on = prefs?.check ?? false;
  const auto = on && (prefs?.auto_install ?? false);
  useEffect(() => {
    // `tauri dev` runs an unbundled binary: there is nothing to replace.
    if (!on || import.meta.env.DEV) return;
    // One toast id: a later check or the install replaces it instead of stacking another.
    const install = async (version: string) => {
      toast.loading(t("updates.toastInstalling", { version }), { id: "update" });
      await installUpdate();
      if (state.status === "error") toast.error(t("updates.status.error", { message: state.message }), { id: "update" });
    };
    const run = async () => {
      const update = await checkForUpdate();
      if (!update) return; // offline or up to date: the About page shows which, no toast
      const version = update.version;
      if (auto) install(version);
      else
        toast(t("updates.toastAvailable", { version }), {
          id: "update",
          duration: Infinity,
          action: { label: t("updates.install"), onClick: () => void install(version) },
        });
    };
    run();
    const id = setInterval(run, CHECK_EVERY_MS);
    return () => clearInterval(id);
  }, [on, auto, t]);
}
