import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

export const RELEASES_LATEST_URL =
  "https://github.com/Dionyz0z/TagAll/releases/latest";

const GITHUB_RELEASE_BY_TAG_API =
  "https://api.github.com/repos/Dionyz0z/TagAll/releases/tags";

export interface PendingUpdateInfo {
  version: string;
  currentVersion: string;
  date?: string;
  body?: string;
  rawUpdate: Update;
}

/**
 * Fetches live release notes directly from the published GitHub Release so any notes
 * written or edited on the Draft release before/after publishing override the static
 * CI-time `notes` string inside `latest.json`.
 */
async function fetchLiveGitHubReleaseBody(
  version: string
): Promise<string | null> {
  const cleanVer = version.replace(/^v/i, "").trim();
  if (!cleanVer) return null;

  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), 4500);
  try {
    const resp = await fetch(`${GITHUB_RELEASE_BY_TAG_API}/v${cleanVer}`, {
      headers: { Accept: "application/vnd.github+json" },
      signal: controller.signal,
    });
    if (!resp.ok) return null;
    const data = (await resp.json()) as { body?: unknown };
    if (typeof data.body === "string" && data.body.trim().length > 0) {
      return data.body.trim();
    }
    return null;
  } catch {
    return null;
  } finally {
    window.clearTimeout(timer);
  }
}

export async function checkForAppUpdate(): Promise<PendingUpdateInfo | null> {
  try {
    const update = await check({ timeout: 12000 });
    if (!update) return null;

    const cleanVersion = update.version.replace(/^v/i, "").trim() || update.version;
    const cleanCurrent =
      update.currentVersion.replace(/^v/i, "").trim() || update.currentVersion;
    const liveBody = await fetchLiveGitHubReleaseBody(cleanVersion);

    return {
      version: cleanVersion,
      currentVersion: cleanCurrent,
      date: update.date,
      body: liveBody ?? update.body,
      rawUpdate: update,
    };
  } catch (err) {
    const msg = String(err);
    // Only treat genuine HTTP 404 (no published release / latest.json yet) as up-to-date;
    // propagate HTTP 403/5xx/network errors so manual update checks don't falsely claim up-to-date.
    if (/\b404\b/.test(msg)) {
      return null;
    }
    throw err;
  }
}

export async function downloadAndInstallAppUpdate(
  pending: PendingUpdateInfo,
  onProgress: (percent: number | null) => void
): Promise<void> {
  let totalBytes = 0;
  let downloadedBytes = 0;

  await pending.rawUpdate.downloadAndInstall(
    (ev) => {
      if (ev.event === "Started") {
        totalBytes = ev.data.contentLength ?? 0;
        downloadedBytes = 0;
        onProgress(0);
      } else if (ev.event === "Progress") {
        downloadedBytes += ev.data.chunkLength;
        if (totalBytes > 0) {
          const pct = Math.min(
            100,
            Math.round((downloadedBytes / totalBytes) * 100)
          );
          onProgress(pct);
        } else {
          onProgress(null);
        }
      } else if (ev.event === "Finished") {
        onProgress(100);
      }
    },
    { restartAfterInstall: true }
  );

  // On Windows, downloadAndInstall exits & launches NSIS automatically; fallback relaunch for other OSes
  try {
    await relaunch();
  } catch {
    // ignore if process is already exiting
  }
}
