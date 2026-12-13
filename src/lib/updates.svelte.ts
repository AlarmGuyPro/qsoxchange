// New versions of QSOXchange: looked for at startup and every few hours (unless turned off in Settings),
// and from About. Update shows the new version's notes first; Update now downloads and installs it, then
// the app restarts into the new version.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { errorText } from "$lib/api";

/** The Microsoft Store's build (VITE_QSOX_STORE=1 when it's built): the Store updates it, so it never looks to GitHub
 * and never installs an update itself (it couldn't: the Store's install folder is read-only). */
export const STORE_BUILD = import.meta.env.VITE_QSOX_STORE === "1";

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
}>({ available: null, checking: false, installing: false, progress: null, message: "", error: false, reviewing: false });

/** Show the new version's release notes, with Update now and Not now. */
export function reviewUpdate() {
  if (!updates.available || updates.installing) return;
  // Starting afresh: an earlier check's or install's message isn't about this.
  updates.message = "";
  updates.error = false;
  updates.reviewing = true;
}

/** Look for a newer version. `quiet` (at startup) says nothing unless one is found. */
export async function checkForUpdate(quiet: boolean): Promise<Update | null> {
  if (STORE_BUILD) {
    if (!quiet) {
      updates.message = "This copy is from the Microsoft Store, which installs new versions by itself.";
      updates.error = false;
    }
    return null;
  }
  if (updates.checking || updates.installing) return updates.available;
  updates.checking = true;
  if (!quiet) updates.message = "";
  try {
    const found = await check();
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

/** Download and install the version found, then restart into it. */
export async function installUpdate(): Promise<void> {
  const update = updates.available;
  if (STORE_BUILD || !update || updates.installing) return;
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
    // Windows closes the app itself to run the installer; elsewhere, restart into the new version.
    await relaunch();
  } catch (e) {
    updates.message = `The update didn't install: ${errorText(e)}`;
    updates.error = true;
  } finally {
    updates.installing = false;
  }
}
