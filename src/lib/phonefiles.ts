// Files on a phone: a computer's save window there is Android's open window, which gives a content:// address no
// file can be written to by path (an export came out empty, #75), and its open window gives one no file can be read
// from. So a phone writes a file to the share folder first, then saves it where the user chooses (Downloads/QSOXchange
// without a Save as window) or hands it to the share sheet; and copies a file it's given into the cache before reading it.

import { api } from "$lib/api";

/** Write a file named `name` with `write` (given where), and save it where the user chooses in Android's Save as
 * window (asked, rather than put in Downloads without a word, #81): where it went, or null if they closed the window
 * without saving. A phone without that window saves into Downloads/QSOXchange. `mime` as Android takes it: one it knows
 * an extension for (text/plain's .txt) puts that on the end instead of the file's own, so an ADIF (.adi) or Cabrillo
 * (.log) file goes as application/octet-stream. */
export async function saveOnPhone(name: string, mime: string, write: (path: string) => Promise<unknown>): Promise<string | null> {
  const path = await api.sharePath(name);
  await write(path);
  try {
    return await api.saveAs(path, name, mime);
  } catch (e) {
    if (!String(e).includes("No Save as window")) throw e;
    return api.saveToDownloads(path, name, mime);
  }
}

/** Write a file named `name` with `write`, and hand it to the share sheet (email, Drive, Nearby Share). */
export async function shareFile(name: string, title: string, write: (path: string) => Promise<unknown>): Promise<void> {
  const path = await api.sharePath(name);
  await write(path);
  await api.shareFiles([path], title);
}

/** A file from the open window, as a path that can be read: a phone's copied in first. */
export const readable = (file: string) => api.copyIn(file);
