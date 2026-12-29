// New versions of QSOXchange: looked for at startup and every few hours (unless turned off in Settings),
// and from About. A new one shows its notes, with Install, Not now and Skip this version. Install downloads and
// installs it; then Restart now starts the new version (or it starts the next time QSOXchange opens). On Windows the
// installer closes QSOXchange and opens it again itself.
import { isMobile } from "$lib/platform";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { getVersion } from "@tauri-apps/api/app";
import { api, errorText } from "$lib/api";
import { isNewer, offered, skippedVersion, skipVersion, stillShown } from "$lib/updateskip";

/** The Microsoft Store's build (VITE_QSOX_STORE=1 when it's built): the Store updates it, so it never looks to GitHub
 * and never installs an update itself (it couldn't: the Store's install folder is read-only). */
export const STORE_BUILD = import.meta.env.VITE_QSOX_STORE === "1";

/** Windows: its installer closes QSOXchange to install, and opens it again, so there's no restart to press. */
export const ON_WINDOWS = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);

export const updates = $state<{
  /** A newer version, once found. */
  available: Update | null;
  checking: boolean;
  /** Downloading and installing: how far, 0 to 1, when the size is known. */
  installing: boolean;
  progress: number | null;
  /** What the last check or install said, for the About window. */
  message: string;
  error: boolean;
  /** The new version's notes are showing, before it's installed. */
  reviewing: boolean;
  /** Installed, waiting for a restart to start it (not on Windows, which restarts by itself). */
  installed: boolean;
  /** On a phone (no updater): a newer version found, and its APK to download. */
  phone: { version: string; apk: string } | null;
}>({
  available: null,
  checking: false,
  installing: false,
  progress: null,
  message: "",
  error: false,
  reviewing: false,
  installed: false,
  phone: null,
});

/** The releases on GitHub, where a phone's new APK is. */
export const RELEASES = "https://github.com/ezypezy22/qsoxchange/releases";

/** On a phone, which has no updater: look for a newer version (the newest release's, as the desktop's updater reads
 * it), and keep its APK to download. `quiet` (at startup) says nothing unless one is found, and passes over a version
 * that was skipped. The version found, or null. */
export async function checkPhoneUpdate(quiet: boolean): Promise<string | null> {
  if (updates.checking) return updates.phone?.version ?? null;
  updates.checking = true;
  if (!quiet) updates.message = "";
  try {
    const [latest, mine] = await Promise.all([api.latestVersion(), getVersion()]);
    const newer = isNewer(latest, mine) && (!quiet || offered(latest, skippedVersion()));
    updates.phone = newer ? { version: latest, apk: `${RELEASES}/download/v${latest}/QSOXchange_${latest}_android-arm64.apk` } : null;
    if (!quiet) {
      updates.message = newer ? `QSOXchange ${latest} is out: Download the APK, then open it to install it over this one (your logs stay).` : "This is the latest version.";
      updates.error = false;
    }
    return newer ? latest : null;
  } catch (e) {
    if (!quiet) {
      updates.message = `Couldn't look for updates: ${errorText(e)}`;
      updates.error = true;
    }
    return null;
  } finally {
    updates.checking = false;
  }
}

/** Show the new version's release notes, with Update now and Not now. */
export function reviewUpdate() {
  if (!updates.available || updates.installing) return;
  // Starting afresh: an earlier check's or install's message isn't about this.
  updates.message = "";
  updates.error = false;
  updates.reviewing = true;
}

/** Don't offer this version again (the quiet checks won't; a check from About still shows it). */
export function skipUpdate() {
  if (!updates.available || updates.installing || updates.installed) return;
  skipVersion(updates.available.version);
  updates.available = null;
  updates.reviewing = false;
}

/** Start the version just installed. */
export async function restartNow(): Promise<void> {
  try {
    await relaunch();
  } catch (e) {
    updates.message = `Couldn't restart QSOXchange: ${errorText(e)}. Close it and open it again to start the new version.`;
    updates.error = true;
  }
}

/** Look for a newer version. `quiet` (at startup) says nothing unless one is found, and passes over a version
 * that was skipped. */
export async function checkForUpdate(quiet: boolean): Promise<Update | null> {
  // No updater on Android (it's the desktop's plugin): a new version there is a new APK, from About.
  if (isMobile) return null;
  if (STORE_BUILD) {
    if (!quiet) {
      updates.message = "This copy is from the Microsoft Store, which installs new versions by itself.";
      updates.error = false;
    }
    return null;
  }
  if (updates.checking || updates.installing || updates.installed) return updates.available;
  updates.checking = true;
  if (!quiet) updates.message = "";
  try {
    const checked = await check();
    // A skipped version is passed over by the quiet checks; asked from About, it's shown.
    const skipped = skippedVersion();
    const found = checked && (!quiet || offered(checked.version, skipped)) ? checked : null;
    // A skipped version About has just shown stays shown: the quiet check passing over it doesn't take it away.
    if (checked && stillShown(quiet, checked.version, skipped, updates.available?.version)) return updates.available;
    updates.available = found;
    if (!quiet) {
      updates.message = found ? `QSOXchange ${found.version} is available.` : "This is the latest version.";
      updates.error = false;
    }
    return found;
  } catch (e) {
    if (!quiet) {
      const why = errorText(e);
      // The newest release has no update for this kind of computer yet (a Mac, when only its DMG was put up).
      if (/platforms/i.test(why) && /were found|not found/i.test(why)) {
        updates.message = "There's no automatic update for this computer yet: the releases page on GitHub has the newest version to download.";
        updates.error = false;
      } else {
        updates.message = `Couldn't look for updates: ${why}`;
        updates.error = true;
      }
    }
    return null;
  } finally {
    updates.checking = false;
  }
}

/** Download and install the version found; Restart now (or the next start) then runs it. */
export async function installUpdate(): Promise<void> {
  const update = updates.available;
  if (STORE_BUILD || !update || updates.installing || updates.installed) return;
  updates.installing = true;
  updates.progress = null;
  updates.message = `Downloading QSOXchange ${update.version}…`;
  updates.error = false;
  let total = 0;
  let got = 0;
  try {
    await update.downloadAndInstall((event) => {
      if (event.event === "Started") total = event.data.contentLength ?? 0;
      else if (event.event === "Progress") {
        got += event.data.chunkLength;
        updates.progress = total ? Math.min(1, got / total) : null;
      } else if (event.event === "Finished") updates.message = "Installing…";
    });
    // Windows closes the app itself to run the installer, and opens it again. Elsewhere the new version is in place:
    // it starts when QSOXchange restarts, now or later, as the person chooses.
    updates.installed = true;
    updates.progress = null;
    updates.message = `QSOXchange ${update.version} is installed. Restart QSOXchange to start it.`;
  } catch (e) {
    updates.message = `The update didn't install: ${errorText(e)}`;
    updates.error = true;
  } finally {
    updates.installing = false;
  }
}
