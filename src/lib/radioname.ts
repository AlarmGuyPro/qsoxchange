import type { RigConfig } from "./api";

/** The radio in the settings, by the name you'd know it by: its model where it's known, else what it's reached through. */
export function radioName(r: RigConfig): string {
  switch (r.kind) {
    case "ic705":
      return r.ble_name || "IC-705";
    case "icom_usb":
      return r.icom_model || "Icom on USB";
    case "yaesu_usb":
      return r.yaesu_model || "Yaesu on USB";
    case "flex":
      return "FlexRadio";
    case "flrig":
      return "FLRig";
    case "tci":
      return "TCI";
    case "none":
      return "No radio";
    default:
      return "Radio";
  }
}
