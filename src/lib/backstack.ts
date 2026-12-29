// Android's Back on a phone: what's open closes, the latest first (a dialog, a sheet, the menu, a tab other than the
// log), instead of the app going away. Each thing that opens adds a step to the page's history; Back (Tauri's
// back-button event, listened for here) goes back a step, which closes it. With nothing open, Back puts QSOXchange
// behind, as Home does, rather than closing it mid-activation.

import { pushState } from "$app/navigation";
import { onBackButtonPress } from "@tauri-apps/api/app";
import { api } from "$lib/api";
import { isMobile } from "$lib/platform";

type Entry = { close: () => void; done: boolean };
const stack: Entry[] = [];
/** History steps being taken back by the app itself (something closed by its own button): not Back presses. */
let ours = 0;

if (isMobile && typeof window !== "undefined") {
  window.addEventListener("popstate", () => {
    if (ours > 0) {
      ours--;
      return;
    }
    const top = stack.pop();
    if (!top) return;
    top.done = true;
    top.close();
  });
  onBackButtonPress(() => {
    if (stack.length) history.back();
    else void api.appToBack().catch(() => {});
  }).catch(() => {});
}

/** Something has opened that Back should close, with `close`. Call what's returned when it closes another way (its own
 * button, a tap outside, a choice made), to take its step back off. On a computer it does nothing. */
export function onBack(close: () => void): () => void {
  if (!isMobile) return () => {};
  const entry: Entry = { close, done: false };
  stack.push(entry);
  void pushState("", { back: stack.length });
  return () => {
    if (entry.done) return;
    entry.done = true;
    const i = stack.indexOf(entry);
    if (i >= 0) stack.splice(i, 1);
    ours++;
    history.back();
  };
}
