// How big everything is on a phone or tablet: the phone's own font size (Settings › Display › Font size), or a size
// chosen here, for older eyes or a screen held at arm's length. The whole page is enlarged (text, buttons and boxes
// alike), so nothing's cut off. Kept on this device. A computer's windows keep their size.

import { api } from "$lib/api";
import { isMobile } from "$lib/platform";

const KEY = "qsoxchange.textsize";

/** "phone" follows the phone's font size; a number is a scale chosen here. */
export type TextSize = "phone" | number;

export const TEXT_SIZES: [TextSize, string][] = [
  ["phone", "As the phone"],
  [1, "Normal"],
  [1.15, "Large"],
  [1.3, "Larger"],
  [1.45, "Largest"],
];

function read(): TextSize {
  try {
    const v = localStorage.getItem(KEY);
    const n = v === null ? NaN : Number(v);
    return Number.isFinite(n) ? n : "phone";
  } catch {
    return "phone";
  }
}

export const textSize = $state<{ choice: TextSize; phone: number }>({ choice: read(), phone: 1 });

/** The scale in use: the phone's font size (within reason) or the one chosen. */
export const scale = () => (textSize.choice === "phone" ? Math.min(1.6, Math.max(1, textSize.phone)) : textSize.choice);

function apply() {
  if (!isMobile || typeof document === "undefined") return;
  document.documentElement.style.setProperty("zoom", String(scale()));
}

export function setTextSize(choice: TextSize) {
  textSize.choice = choice;
  try {
    if (choice === "phone") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, String(choice));
  } catch {
    // It still changes now.
  }
  apply();
}

// At start: the phone's font size, then whichever applies.
if (isMobile) {
  apply();
  api
    .fontScale()
    .then((s) => {
      textSize.phone = s;
      apply();
    })
    .catch(() => {});
}
