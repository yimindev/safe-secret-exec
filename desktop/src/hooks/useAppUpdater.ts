import { useCallback, useEffect, useRef, useState } from "react";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export type UpdateStatus =
  | "idle"
  | "checking"
  | "up-to-date"
  | "available"
  | "downloading"
  | "installing"
  | "error";

export interface AppUpdaterState {
  status: UpdateStatus;
  availableVersion: string | null;
  releaseNotes: string | null;
  progress: number | null;
  error: string | null;
  bannerDismissed: boolean;
  checkForUpdate: (options?: { silent?: boolean }) => Promise<void>;
  installUpdate: () => Promise<void>;
  dismissBanner: () => void;
}

export function useAppUpdater(): AppUpdaterState {
  const [status, setStatus] = useState<UpdateStatus>("idle");
  const [availableVersion, setAvailableVersion] = useState<string | null>(null);
  const [releaseNotes, setReleaseNotes] = useState<string | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [bannerDismissed, setBannerDismissed] = useState(false);

  const updateRef = useRef<Update | null>(null);
  const statusRef = useRef<UpdateStatus>(status);
  statusRef.current = status;
  const hasAutoCheckedRef = useRef(false);

  const replaceUpdateHandle = useCallback((next: Update | null) => {
    const prev = updateRef.current;
    if (prev && prev !== next) {
      void prev.close().catch(() => {});
    }
    updateRef.current = next;
  }, []);

  useEffect(() => {
    return () => {
      replaceUpdateHandle(null);
    };
  }, [replaceUpdateHandle]);

  const checkForUpdate = useCallback(
    async (options?: { silent?: boolean }) => {
      const silent = options?.silent ?? false;
      const curr = statusRef.current;
      if (curr === "checking" || curr === "downloading" || curr === "installing") {
        return;
      }

      if (!silent) {
        setStatus("checking");
        setError(null);
      }

      try {
        const update = await check();
        if (update) {
          replaceUpdateHandle(update);
          setAvailableVersion(update.version);
          setReleaseNotes(update.body ?? null);
          setProgress(null);
          setError(null);
          setBannerDismissed(false);
          setStatus("available");
        } else {
          replaceUpdateHandle(null);
          setAvailableVersion(null);
          setReleaseNotes(null);
          setProgress(null);
          setError(null);
          if (!silent) {
            setStatus("up-to-date");
          }
        }
      } catch (err) {
        if (!silent) {
          setError(err instanceof Error ? err.message : String(err));
          setStatus("error");
        }
      }
    },
    [replaceUpdateHandle],
  );

  const installUpdate = useCallback(async () => {
    const update = updateRef.current;
    if (!update) {
      return;
    }
    const curr = statusRef.current;
    if (curr === "downloading" || curr === "installing") {
      return;
    }

    setStatus("downloading");
    setError(null);
    setProgress(null);

    let totalBytes = 0;
    let downloadedBytes = 0;

    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          totalBytes = event.data.contentLength ?? 0;
          downloadedBytes = 0;
          setProgress(totalBytes > 0 ? 0 : null);
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
          if (totalBytes > 0) {
            setProgress(Math.min(100, Math.round((downloadedBytes / totalBytes) * 100)));
          }
        } else if (event.event === "Finished") {
          setProgress(100);
          setStatus("installing");
        }
      });

      setStatus("installing");
      await relaunch();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setStatus("error");
    }
  }, []);

  const dismissBanner = useCallback(() => {
    setBannerDismissed(true);
  }, []);

  useEffect(() => {
    if (hasAutoCheckedRef.current) {
      return;
    }
    hasAutoCheckedRef.current = true;
    const timer = window.setTimeout(() => {
      void checkForUpdate({ silent: true });
    }, 2500);
    return () => window.clearTimeout(timer);
  }, [checkForUpdate]);

  return {
    status,
    availableVersion,
    releaseNotes,
    progress,
    error,
    bannerDismissed,
    checkForUpdate,
    installUpdate,
    dismissBanner,
  };
}
