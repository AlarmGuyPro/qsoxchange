# QSOXchange

A contest and DX logger for amateur radio, for Windows, macOS and Linux.

## Supporting QSOXchange

QSOXchange is free, and will stay free. **Making it does cost money**, though, every month and every year, and I'm
asking for a little help with three things:

- **Signing the macOS app** (yearly). An Apple Developer membership lets the Mac app be signed and notarised, so macOS
  opens it without warning that it's from an unidentified developer.
- **Signing the Windows installer** (monthly or yearly). A code-signing certificate from Microsoft, so Windows
  SmartScreen stops warning about "an unrecognised app" when you install or update.
- **The AI tools used to develop it** (monthly). Much of QSOXchange's new work, its fixes and its testing are done
  with AI coding assistants, which are paid by subscription.

If QSOXchange is useful to you, the price of a takeaway dinner on **[Ko-fi](https://ko-fi.com/ezypezy)** makes a
real difference. Every tip goes to these costs.

### 🎯 Goals

What your support is working towards, one at a time:

| Goal | Progress |
| --- | --- |
| **Signing the Mac app:** no more "unidentified developer" warning | `█░░░░░░░░░` 13% |
| **Signing the Windows installer:** no more SmartScreen warning | `░░░░░░░░░░` waiting its turn |
| **Keeping the development tools running:** every month | `░░░░░░░░░░` waiting its turn |

Each goal reached is announced in the release notes, with thanks to everyone who got it there.

### 📻 Supporters

Every supporter is on the air here, at their power level:

| Level | Who |
| --- | --- |
| 🔴 **DXpedition**: a monthly Ko-fi membership, kept up for a year | *the first DXpedition is still to sail* |
| 🟠 **Kilowatt**: a monthly Ko-fi membership | *be the first on the band* |
| 🟡 **100 Watts**: more than one tip | *be the first on the band* |
| 🟢 **QRP**: a tip | **VK3IK** Chris |

**To appear here, put your callsign in your Ko-fi message.** Leave it out to stay anonymous: every tip counts just the
same. Support is thanks, never a key: every feature of QSOXchange is for everyone.

Not able to tip? Reporting bugs, suggesting features and telling other hams about QSOXchange help just as much.

## About

QSOXchange is a fork of [OpenVKCL](https://github.com/zl2brg/openvkcl) by Simon
Eatough, ZL2BRG, itself in the spirit of VKCL by Mike VK3AVV (SK). It keeps
OpenVKCL's contests and adds to them on its own release schedule. It's built with
[Tauri 2](https://tauri.app) (a Rust backend) and Svelte.

- **Download:** the [Releases page](https://github.com/ezypezy22/qsoxchange/releases)
  (Windows installer, a universal macOS `.dmg`, and Linux `.deb`, `.rpm` and AppImage).
  Installed copies update themselves.
- **How to use it:** the [user guide on the wiki](https://github.com/ezypezy22/qsoxchange/wiki).
- **What changed:** the [CHANGELOG](CHANGELOG.md).
- **Problems and ideas:** [Issues](https://github.com/ezypezy22/qsoxchange/issues). **About › Copy
  diagnostics report** gathers what's needed, with passwords and keys left out.

## What it does

### Logging
- **One database for all your logs:** a `.qsodb` file (SQLite) with everyday logging and each
  contest as a log of its own. Every contact is on disk as soon as it's logged, and deleted
  contacts and logs stay in the file, hidden, so a mistaken delete can be undone. The database
  is backed up when it's opened, hourly while it changes, and on closing.
- **General logging and DX:** every ADIF mode and band. As you type a call, it shows the station's
  country, zones and whether it's new for you (overall, on the band or on the mode), with the
  name and QTH from QRZ.com and your other logs. The log counts countries worked and
  confirmed, and has a year in review.
- **Awards:** DXCC, CQ WAZ, WAC, CQ WPX, WAS, IOTA, DX Marathon, VUCC, POTA and WWFF parks
  hunted, and the WIA awards (WIA DXCC, Oceania, VK call areas, Grid Square, Islands of
  Australia and more): how far along you are, and what to claim.
- **Park activations:** POTA and WWFF / VKFF logs that work offline in the field, with park
  details and maps kept on the computer, two-fers, progress toward each activation, Spot me,
  park spots, and the upload files pota.app and the WWFF log manager take.
- **Summit activations:** SOTA logs that work offline, with your summit's reference
  (W4C/CM-001: association, region and summit number) checked and tidied as you type, progress
  toward the four stations that activate a summit, summit-to-summit contacts, and the ADIF the
  SOTA database takes.
- **Online logbooks:** QRZ.com lookups and the QRZ Logbook, Club Log, LoTW (through TQSL) and
  eQSL: uploads as you log or in a batch, and confirmations fetched back.
- **Field computers:** log on a laptop away from home, then send the log to the computer that
  keeps your log, over the network (paired once, with a code on both screens) or as a file.
  Each contact comes over once, and the main logger does the uploads.
  [How to set it up](docs/field-computers.md).
- **Import and export:** ADIF (any log; extra fields are kept), N1MM+, Cabrillo 3.0 and score
  sheets.

### Contests
- Live dupe checking with each contest's rules, points, multipliers and running score, Super
  Check Partial (MASTER.SCP, your log and N+1), rate graph and QTCs (WAE).
- **Worldwide:** CQ WW DX (CW, SSB), CQ WPX (CW, SSB), CQ 160 (CW, SSB), WW Digi DX (CQ WW
  DIGI), IARU HF World Championship, CWops CWT.
- **Australia and Oceania:** WIA Remembrance Day, John Moyle Memorial Field Day, Trans-Tasman
  Low-Band, Harry Angel Memorial 80m Sprint, VHF-UHF Field Day, VK Shires; Oceania DX (CW,
  SSB); NZART Jock White Memorial Field Day, Memorial Contest, Sangster Shield, VHF DX Weekend,
  VHF Field Day, VHF Low Band and Microwave.
- **North America:** ARRL DX (CW, SSB), Sweepstakes (CW, Phone), 10 Meter and Field Day.
- **Asia:** All Asian DX (CW, Phone), JIDX (CW, SSB). **Europe:** WAE DX (CW, SSB), RSGB IOTA,
  YUDX.
- A **generic contest** for events that aren't listed, and your own contest definitions (below).
- **Shared logging:** several computers on one log, for a multi-operator station.

### Station
- **Radio control:** any radio Hamlib supports (QSOXchange runs `rigctld` for you), FLRig, TCI
  (cudaSDR, ExpertSDR, Thetis) and FlexRadio over the network, with the radio shared with
  WSJT-X or JTDX.
- **Keyer** on F1–F12, as in N1MM+: recorded voice messages, and CW sent by the radio or a
  K1EL WinKeyer, with CQ repeat.
- **Rotator** (Hamlib, rotctld or PstRotator) and **antenna** controllers (UltraBeam and SteppIR).
- **WSJT-X and JTDX:** their contacts are logged here as they're made.

### On screen
- **DX cluster** with filters, the Reverse Beacon Network and PSK Reporter, an alert when you're
  spotted, and a DXpedition ticker.
- **Band spectrum** with a waterfall, a **world map** (spots, contacts, greyline, aurora, who
  hears you), conditions, and **Mission control**, a full-screen dashboard for a second screen.
- **Chat** between QSOXchange users: rooms, your own rooms (open or locked), private messages,
  and who's online.
- Minimal, Standard and Advanced views, panels you can move, hide or pop out into their own
  windows, dark and light themes, and touch-screen sizing.

## Moving from OpenVKCL

- **Logs:** each operator has one database (by default
  `Documents/QSOXchange/QSOXchange.qsodb`) that holds all their logs. To keep using a log from
  OpenVKCL (`.ovkcl`) or from QSOXchange before databases (`.qsox`), use **Import log file…** in
  the log chooser (or double-click the file): it's added to your database as a new log, and the
  file is left as it was.
- **Settings:** the first time QSOXchange runs, it copies OpenVKCL's settings, country file,
  MASTER.SCP, voice keyer recordings and custom contests into its own settings folder.
  OpenVKCL's folder is left as it was, so both can be used.

## Contest definitions

Contest rules live in TOML files in [`src-tauri/contests`](src-tauri/contests) and are built
into the app. To change a rule without rebuilding, or to add a contest, put a `.toml` file in
the app's `contests` folder; a file with the same `id` as a built-in contest replaces it:

| Platform | Folder |
| --- | --- |
| Windows | `%APPDATA%\com.qsoxchange.app\contests\` |
| macOS | `~/Library/Application Support/com.qsoxchange.app/contests/` |
| Linux | `~/.config/com.qsoxchange.app/contests/` |

What the files can say is in [Custom contests](https://github.com/ezypezy22/qsoxchange/wiki/Custom-Contests)
on the wiki, and how distance-scored contests turn a pair of locators into points is in
[Radial distance scoring](docs/radial-distance-scoring.md). **Check the current rules before
each contest:** they change from year to year.

## Development

Prerequisites: Rust (stable), Node.js 20 or later, and on Linux the WebKitGTK 4.1 development
packages (see the [Tauri prerequisites](https://tauri.app/start/prerequisites/)).

```sh
npm install
npm run tauri dev                    # run the app with hot reload
npm test                             # the frontend's tests
npx svelte-check --threshold error   # type-check the frontend
cd src-tauri && cargo test           # the backend's tests
npm run tauri build                  # build an installer for this platform
```

Windows builds bundle Hamlib from `src-tauri/hamlib/`: copy `rigctld.exe`, `rotctld.exe`, the
`.dll` files and the licence files from the
[Hamlib Windows release](https://github.com/Hamlib/Hamlib/releases) there first (the release
workflow does this itself).

The chat server is in [`chat-server`](chat-server), with its own
[README](chat-server/README.md) for running it (Docker or Rust) behind HTTPS.

### Releases

Pushing a `v*` tag builds the Windows and Linux installers
([`release.yml`](.github/workflows/release.yml)) and attaches them to a draft release.
`gh workflow run release.yml --ref <tag> -f platforms=macos` adds the universal macOS build.

The release also carries the update files and `latest.json`, which installed copies read from
the latest published release to update themselves. They're signed with the updater key: its
public half is in `tauri.conf.json`, and the private half goes in the repository secret
`TAURI_SIGNING_PRIVATE_KEY` (without it, the release build fails). Publish a release under its
`v*` tag, marked as the latest, or installed copies won't find it.

macOS builds are signed ad hoc, not notarised, so macOS warns the first time one is opened.

### Platform notes

- **macOS:** Big Sur (11.0) or later. The frontend is built for ES2020 (and Safari 14 for CSS),
  so Big Sur's WebKit can run it.
- **Linux:** the same ES2020 frontend, on WebKitGTK 4.1. The packaged app appears under the
  **Hamradio** menu where there is one (KDE with `extra-xdg-menus`), otherwise under Internet.
- **Windows:** WebView2, Chrome 105 or later.

## Licence

© 2026 VK2YI and contributors. Based on [OpenVKCL](https://github.com/zl2brg/openvkcl),
by Simon Eatough (ZL2BRG).

QSOXchange is free software: you can redistribute it and/or modify it under the terms of the
GNU General Public License as published by the Free Software Foundation, either version 3 of
the License, or (at your option) any later version. It is distributed in the hope that it will
be useful, but WITHOUT ANY WARRANTY; see [LICENSE](LICENSE) for details.

The Windows installer includes Hamlib's `rigctld` and `rotctld`, which are licensed under the
GNU LGPL and GPL; their licence files are installed alongside them.
