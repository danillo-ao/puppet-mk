import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import type { Client } from "@/domain/settings";
import { backend } from "@/infrastructure/backend";

/** The other client already acting as master on this LAN, if any (single-master rule). */
export function useLanMaster() {
  const { t } = useTranslation();
  const [scanning, setScanning] = useState(true);
  const [master, setMaster] = useState<Client | null>(null);

  const rescan = useCallback(() => {
    setScanning(true);
    backend
      .discoverPeers()
      .then(
        (peers) => setMaster(peers.find((p) => p.client.mode === "master")?.client ?? null),
        (e) => toast.error(t("errors.backend", { message: String(e) })),
      )
      .finally(() => setScanning(false));
  }, [t]);

  useEffect(rescan, [rescan]);
  return { scanning, master, rescan };
}
