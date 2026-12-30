# Changelog

All notable changes to QSOXchange are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

QSOXchange is a fork of [OpenVKCL](https://github.com/zl2brg/openvkcl) by Simon
Eatough, ZL2BRG. Entries up to and including 0.6.0, and the unreleased work
merged into OpenVKCL before the fork, are OpenVKCL's.

## [Unreleased]

### Added

- **Chat on a phone:** a Chat tab beside Spots and Map, with the same rooms, private messages and callsign key as
  on a computer. It stays connected on the other tabs: a count of new messages shows on the tab, and a notification
  comes with QSOXchange in the background (when notifications are allowed). Chat is turned on in Settings › Chat.
- **Chat as the same station on a phone and a computer:** the chat server gives each callsign one key, kept on the
  device that registered it, so a phone chatting as the main logger's callsign was turned away as "registered to
  another computer". A paired field logger (Settings › Other devices) now gets the main logger's chat keys when they
  sync at home: when it's paired, when QSOXchange starts, and after a hand-off. A key the field logger registered
  first goes to the main logger the same way. They travel only over the pairing's encrypted connection.
- **Summit spots:** ParksnPeaks' spots of SOTA summits (VK2/CW-001) are listed with the parks' spots, as SOTA; they
  used to be left out. SOTA's own spots (SOTAwatch) wait, as its summit list does, for SOTA's approval.
- **Protect the station when a storm comes** (on a computer: Settings › Weather alerts › Protect the station).
  - **The antennas:** a 4O3A Antenna Genius (the 8x2) switches radio A, B or both to no antenna, or to a spare port
    with nothing on it. It's never done while a radio is transmitting: QSOXchange waits up to 20 seconds for it to
    stop. Each radio is taken off following the band (and off a FlexRadio, if it's on one), so a band change can't
    put an antenna back. Reconnect puts each radio back as it was, even after QSOXchange has been closed. If the
    Antenna Genius won't use the spare port (it has no bands set), it disconnects to no antenna and says so.
  - **Or an UltimaRF antenna selector:** it can't leave all four ports disconnected, so in a storm it switches
    to the storm port you choose (a dummy load, or an empty port you don't transmit into). Never while
    transmitting or faulted. A switch is only reported done once the controller shows it finished; one that isn't
    seen to finish is reported as unconfirmed. Reconnect puts back the port it was on, and automatic selection if
    it had it. Read status shows its port, band, SWR and any fault.
  - **Antenna switches and power switches are lists:** add as many as the station has (Antenna Genius and
    UltimaRF, each with its own name and address; Tapo plugs, a row each, on the one Tapo account). In a storm
    each is done in turn, and the warning says what became of each.
  - **The power:** TP-Link Tapo plugs (the P100 and its kin) are switched off, signing in with your Tapo account.
  - **When:** for each, Don't, Ask me (buttons on the storm warning: Disconnect antennas, Power off, or both), or
    Do it by itself, when a thunderstorm is due within the minutes set (30 unless changed; or lightning is seen,
    once that's switched on). Until then the warning says when it will be done, and it's done at that moment,
    not at the storm watch's next look.
    The antennas go first and the power second; switching back on goes the other way round.
  - **Cancel** on the storm warning closes it, doesn't warn about that storm again, and does nothing by itself
    for it. Doing nothing by itself also holds after you put things back by hand while the storm is close, until
    it has cleared. The buttons have an antenna and a power sign.
  - **Putting things back** is always done by hand, on the warning or in Settings; nothing switches back on by
    itself. Settings also has Read antennas, Test, and buttons to do each one now.

### Changed

- **An activation's spots:** a park or summit log's Spots tab (on a phone) shows the activation spots, starting with
  its own program (POTA, or SOTA), and an everyday log's the DX cluster. It's chosen again for each log: an
  activation started from an everyday log used to stay on the DX cluster. On a computer, the park spots panel starts
  with the log's program too.
- **The chat server's address is now `wss://chat.vk2yi.com/ws`,** on the usual HTTPS port, which hotel and field
  networks let through. Settings on the old one (`:23755`, which still answers) move across by themselves, with the
  key the server gave your callsign.

### Fixed

- **A call that isn't one is asked about on a computer too** (VK5IRJIBBERISH): it says so and is logged as it is
  only when Enter is pressed again, as on a phone. With the keyer, the TU isn't sent for it before it's asked about.
- **On a phone, a command that fails** (a band or frequency typed in the call box) says why and stays in the box to
  correct: it went without a word.
- **On a phone, several calls logged at once** (VK2ABC VK3DEF): if one fails part way, Undo is offered for those
  logged and only the rest are left in the box, so trying again doesn't log the first ones twice.
- **Cabrillo from an everyday or park log:** its modes were written as logged (SSB, FT8, RTTY), which log checkers
  turn down. They're written as Cabrillo has them now: PH, DG, RY and CW. A contest log's were already.
- **ADIF from loggers that count characters:** a field's length is counted in bytes by QSOXchange and most loggers,
  but in characters by some, so a name or QTH with a letter past ASCII (Zoë, Orléans) came in cut short, with a
  stray letter. Where the bytes don't end at a field's end and the characters do, the characters are taken.
- **Saving a summit log's files to Downloads on Android 8 and 9:** a name with a summit's slash in it (VK2/HU-001)
  was taken as a folder. It's saved under the name with the slash made a _ (as Android 10 on does by itself).
- **Grid from where you are, on Windows:** a new park or summit log, Locate and the parks near you ask Windows' own
  location service, as a Mac's asks Location Services. The web view didn't pass the request on, so a PC with no GPS
  plugged in kept the home grid and listed no parks. With location turned off, the note says where to turn it on.

## [26.12.48] - 2026-12-30

### Added

- **Spot yourself as you start.** Starting a park log now checks whether POTA can be reached (or ParksnPeaks, for
  a WWFF reference or a silo once its API key is in Settings, or WWBOTA, for a bunker), and if so asks "Do you want
  to spot yourself?", with the radio's frequency (in MHz, like 14.220) and mode filled in and kept up with. Type
  another and Spot tunes the radio there too. Nothing is posted until you press Spot, and Not now leaves it for
  **Spot me** under Park activation, which does the same. If POTA can't be reached, a line says so instead, and
  logging never waits for the check.
- **An opening screen on a phone with no log open yet:** start an activation, everyday log, open a log, or pair with
  your main logger. It used to go straight to Start an activation. With a log, QSOXchange still opens on the last one.
- **The radio on that screen:** connected, with its frequency and mode, or why not, with Connect to try again. With no
  radio set up, Connect a radio… goes to Settings › Radio.
- **Field loggers find the main logger by name (mDNS),** the way printers are found, as well as by broadcast: on any
  port, and on phones and tablets (which now let the app hear the answer while it's in front). If the main logger's
  address changes (a new one from the router), a field logger finds it again by its name and ID the next time it
  sends, and keeps the new address; the main logger's key still has to match.
- **A map of the parks near you in New log** (on a computer): under **Parks near you**, a small map with where you
  are and each nearby park as a pin. Click one to use it; the parks in the park box are ringed. It's wider than a
  park's map (about 50 km across) so the nearby parks fit, and its tiles are kept once fetched, as the park maps are.
- **Space after a call goes on to the reports** on a phone, as Tab does with a keyboard. Display › Enter goes on to the
  reports makes the keyboard's Enter do it too, with Enter in the last box logging the contact.
- **A storm watch** (Settings › Weather alerts), on a computer and a phone: every 15 minutes while QSOXchange is open,
  the forecast for your position (the station's grid square, or the phone's location or park) in 15-minute steps, and a
  notification and a banner before a thunderstorm (hail said so) or a gust over your limit (60 km/h) arrives, up to 2
  hours ahead. Each warning comes once, and again half an hour before. A forecast from Open-Meteo, not lightning seen.
- **Lightning detected near you** in the storm watch, from Blitzortung.org's volunteer network, through QSOXchange's
  own relay: built, and waiting on Blitzortung's agreement to use its data. Until then nothing is asked of it, and the
  storm watch warns from the forecast.

### Changed

- The reports a blank Sent or Rcvd box logs (59, or 599) are shown as plainly on a phone as ones typed.
- On a phone the other operator's name comes first on the line above the entry, and the entry is a little shorter.
- **The Name box on a phone fills itself** (#93) with the name QRZ.com (or an earlier contact) knows for the call, and
  the 📝 button shows it. A name typed isn't replaced; one filled in is cleared when the call changes.

### Fixed

- **The phone's Start an activation screen says what's missing.** Start did nothing, without a word, until a park was
  chosen, and a missing call or grid was said further down the page than it might show. Now it's said beside Start,
  with the box brought into view, and so is a log that couldn't be made.
- **Settings from the phone's Start an activation screen** (⚙), so a new phone can be paired with the main logger
  before its first log.
- **Text far too big on a phone with a bigger font size**: Android enlarged the text, and QSOXchange enlarged
  everything by the same again, so at 130% the text came out at 169%, cut off in its boxes. It's enlarged once now.
- Their park has a line of its own on a phone held upright: beside the call, neither had room to be read.

## [26.12.47] - 2026-12-30

### Added

- **Two field loggers on one activation** (#47): Log › **Share with another field logger…** sends this log's contacts
  to the other (the share sheet on a phone: Nearby Share, Bluetooth; a file on a computer), and **Take another field
  logger's contacts…** takes them into the log for the same park or summit and UTC day. They count there for the
  activation and the dupe checks, show dimmed with the other device's name, and are changed only on the device that
  logged them. Each field logger sends only its own contacts home, so the main logger gets each once. The two learn
  each other when they sync with the main logger at home.
- **A Yaesu on USB on a phone**: Settings › Radio › Yaesu on USB, for the FTX-1, FTDX10, FTDX101, FT-710, FT-991A and
  FT-891. QSOXchange follows the radio's frequency, mode and transmitting, tunes it and keys it, through its CAT. CW
  from QSOXchange's keyer isn't sent through a Yaesu's CAT (it plays only the radio's keyer memories).
- **Backups outside the app on a phone**: each backup is copied into Downloads/QSOXchange/Backups too (the newest 10),
  where clearing or reinstalling the app doesn't reach, and **Send a backup…** (Settings › Backups, and the field
  view's When you're done) hands the newest to Drive or email.

### Changed

- **A contest log: the log on the left, the DX cluster and panels on the right.** Under the entry line, the log
  takes the left (42% at first; drag the edge between them), and on the right the DX cluster fills the top with Pace,
  Missing mults, the gauges and the rest in a row beneath. Where the window is wide enough (1100 px left of the side
  panel); narrower, the panels stay under the log. View › Log beside the panels switches between the two.
- **The number row on a phone** is under the call box, between it and the keyboard.
- **A tablet held upright** shows the log and a pane side by side (from 760 dp wide), and alerts sit over the log.
- **Park maps for the field**: a park log's map is kept as soon as the log opens with internet, not only once the
  Map tab has shown it.

## [26.12.46] - 2026-12-29

### Added

- **What if?** in Missing mults: what working one more multiplier now would add to the score, beside an ordinary
  contact ("One more ≈ +4,230 points, as much as 9 ordinary contacts"), as VK Contest Analyzer has it.
- **Multipliers, contact by contact** (Log menu, contest logs): each contact with what it gave towards each multiplier,
  NEW or which contact had it first, and why a dupe or an invalid contact counts for none. Filters for new mults,
  contacts that gave none and the ones not counted, and a search by call or multiplier.
- **Save as a web page** in the contest report: the report, charts and all, as one .html file that opens in any
  browser, to keep, attach or put on a club's site.
- **Mini HUD** (Log menu, contest logs, on a computer): a small window kept on top of every other with the score, QSOs,
  mults, the rate and the minutes since the last contact.
- **Operator HUD** for a multi-operator station: each operator's contacts, last hour, rate, time on the air and share of
  it, and who's on now, in a small window kept on top.
- **QRZ.com lookups on a phone**: the field view looks a call up as it's typed, as the desktop does (QRZ.com or
  HamQTH, when set up), and shows the name, city and state and grid under it. Left blank, the name goes in the contact.
- **A number row on a phone**: 1 to 0 and /, just above the entry line while a call or park is typed, one tap each with
  any keyboard. Gboard shows no digits in a text box unless its own, taller number row is on. The tab bar steps aside
  while typing, so the keyboard leaves more of the log in sight. Display › Number row above the keyboard turns it off.
- **Updates on a phone**: QSOXchange looks for a new version when it starts (as Look for a new version, now in a
  phone's About too, says) and says when one's out. About has **Check for updates**, and **Download (APK)** for a newer
  one, which installs over this one and keeps your logs.

### Changed

- **The activation summary's Save picture…** on a phone (it was Save to Downloads): it opens the Save as window.
- **A call that doesn't look like one** (VK5IRJIBBERISH) isn't logged straight away on a phone: it says so, and a
  second press logs it as it is, for a special one.
- **On a phone, NEEDED and spotted alerts show under the header**, not over the call box, and stay under an open
  window.

### Fixed

- **Back on a phone no longer closes QSOXchange**: it closes what's open, the latest first (a dialog, a sheet, the
  menu), and from the Map, Spots or Info tab it comes back to the log. With nothing open, QSOXchange goes behind as
  Home does, rather than closing mid-activation.

## [26.12.45] - 2026-12-29

### Added

- **Report a problem or suggest an idea, from inside QSOXchange** (About, on the desktop and on a phone): write what
  happened, what you expected and the steps (or your idea) in QSOXchange, and Open on GitHub opens the new issue in your
  browser with all of it filled in, along with the version, the system, your radio and the open log. The diagnostics
  report is copied, to paste in where the issue says. Nothing is sent until you submit it on GitHub.

### Changed

- **New issues on GitHub have forms**, one for a problem and one for an idea, asking for the version, the platform and the
  diagnostics report, and each new issue is sorted (labelled by kind, platform and part of QSOXchange) as it comes in.

### Fixed

- **Saving a file on a phone asks where** (#81): Export ADIF, the Cabrillo log, the score sheet and the activation
  summary's picture open Android's Save as window, to choose the folder (or Drive) and the name, and QSOXchange says
  where it went. They went into Downloads without a word, which looked like nothing had happened. Closing the window
  saves nothing, and the export window stays open.

## [26.12.44] - 2026-12-29

### Added

- **ZLOTA (ZL On The Air).** New Zealand's parks, islands, huts, lighthouses, volcanoes and lakes as references
  (ZLP/WC-0145, ZLH/BP-029, ZLL/0228…). Their list of about 7,800 places downloads with the park lists, so Parks near you,
  the park card and the map have them offline. An activation counts as ontheair.nz's rules do, by the kind of place: a hut
  or an island 1 contact, a lake 2, a park, lighthouse or volcano 4. ZLOTA's spots are in Park spots and Who's heard you.
- **WWBOTA (World Wide Bunkers On The Air).** Bunkers (B/G-2055) as references: their live spots in Park spots, and a
  bunker hunted logged as WWBOTA. Where there's a national scheme, an activation counts 25 on HF (or 5 all on VHF), and
  Spot me posts it to WWBOTA.
- **Spot me on the DX cluster too**, when chosen in Settings › DX cluster: one spot with the park first ("POTA AU-1961").
  Off unless chosen (many cluster operators frown on spotting yourself), and never from a contest log.

### Changed

- **"Field computer" is now "field logger"**, beside the main logger: a laptop, phone or tablet you log on away from home.
  On a phone, Settings › Other devices shows only that side, as "This phone is a field logger".
- **The Android app has QSOXchange's own icon**, as the desktop does.
- **Your logs on a phone** (#70): each log is a card with its whole name, and Delete's second tap says which log goes.

### Fixed

- **A phone reaches the main logger at home** (Android 17): it asks for Nearby devices (the local network permission) the
  first time it's needed. Without it, Android stopped every connection to the home network: Find my main logger found
  none, and the connection check said "no answer at all". The same goes for a radio on the network (TCI, FLRig, rigctld,
  a FlexRadio). Find my main logger also looks harder: the network's own broadcast, then each address on it.
- **Exports on a phone** (#75): Export ADIF, the Cabrillo log, the score sheet and the activation summary's picture are
  saved into Downloads/QSOXchange (no storage permission needed), rather than an empty file; the summary has Share… too,
  and Park upload files goes to the share sheet. Import ADIF works on a phone too.
- **The files way on a phone**: the pairing file and each hand-off file go by the share sheet (email, Drive, Nearby
  Share).
- **The main window opens on the screen it was last on** (#74), on Windows: from 26.12.42 it opened on the main screen
  every time, as Windows' invisible window border made a window in plain sight look off every screen.
- **Upload files** for a ZLOTA place or a bunker are named without the reference's slash, which a file name can't have.

## [26.12.43] - 2026-12-28

### Added

- **An Icom on the phone's USB port** (Android): Settings › Radio › **Icom on USB (IC-7100, IC-7300, IC-9700…)**. Plug
  the radio in with a USB cable or an OTG adapter, choose its model (which gives its CI-V address: the IC-7100's is
  88h), and **Find my radio**: choosing it connects, and Android asks the first time. It follows and tunes the radio,
  keys it and sends CW, as the IC-705 does over Bluetooth. On the radio, set CI-V USB Baud Rate to match (19200, or
  Auto) and CI-V Transceive ON.
- **HamQTH lookups**, free with an account at hamqth.com: Settings › Integrations › QRZ.com · HamQTH. On their own, or
  after QRZ.com's to fill in what it didn't find, such as the grid and address a QRZ.com account without the XML
  subscription doesn't give.
- **Notes about a station.** "Note about VK3ABC" in any of its contacts' edit window: shown on the entry line whenever
  its call is typed (VK3ABC/P too), on a computer and a phone, and kept with every log in the database.
- **Common radios** in Settings › Radio › Hamlib: the IC-7300, IC-7100, IC-705, IC-9700, IC-7610, FTDX-10, FTX-1,
  FT-991A, FT-710 and FTDX-101D, a tap each, with what to set on the radio. A Yaesu's CAT goes on its USB's
  **Enhanced** port, chosen where the ports say which; a Hamlib too old to know a radio (the FTX-1 needs 4.7) says so.
- **Park and summit logs on a computer**, as on a phone: the countdown to a valid activation at the top of the
  activation tile, **Who's heard you** (who spotted you, and how many RBN skimmers heard you), **Directions in Google
  Maps** on the Park tile, and **Power** on the entry line, kept with each contact (TX_PWR).
- **The DX cluster's spots on a phone or tablet**: an everyday log's Spots tab shows the DX cluster (with Parks a tap
  away), with what each spot is worth; tapping one puts it on the entry and tunes the radio.
- **About and the diagnostics report on a phone**, from the ☰ menu: **Share diagnostics report** sends it by email,
  Drive or to a GitHub issue (Report a problem).
- **Keyer: a Message level slider** (Settings › Keyer › Voice, -12 to +12 dB), for how loud the messages go out.

### Changed

- **Voice messages are recorded at full level**: each is brought up as it's saved, so a quiet microphone no longer
  makes them low on the air. Record an old one again to bring it up.
- **Notifications on a phone** are asked for when you choose (Settings › DX cluster › Allow notifications), not by an
  alert in the middle of an activation.
- **Switching to TCI, FLRig or rigctld after FlexRadio** puts the host at 127.0.0.1 (the program on this computer), not
  the radio's own address, and the TCI choice names AetherSDR.

### Fixed

- **A refused radio connection says what to check**: nothing listening there, the SDR program's TCI server and port,
  and that the host is the computer it runs on, not the radio.
- **The IC-705 over Bluetooth**: an earlier connect's timeout no longer ends a later one (choosing the radio again
  soon after), and a write Android turns down is tried again rather than lost.
- **The phone's commands list** (the ⏱ button) can be closed again: it had grown past the screen, its Close with it.
- **QRZ.com lookups on a phone**, which couldn't connect.
- **Who's heard you** asks every two minutes, not after every contact, and as soon as QSOXchange is back in sight.
- **Settings › Radio and Keyer**: Save keeps what's on the tab now (a field put back is put back).
- **A computer's narrow window** keeps its dialogs as windows, to be moved, rather than a phone's full-screen ones.
- **A skipped update** About has shown stays shown, rather than going at the next check.
- **The DX cluster** has room for a VHF spot's frequency (144174.0).
- **On a phone**, other apps are given only the files shared with them; QSOXchange no longer offers to open .qsox and
  .qsodb files it can't, nor looks for updates where there's no updater.

## [26.12.42] - 2026-12-27

### Added

- **QSOXchange on Android phones and tablets.** The release has an APK (`QSOXchange_26.12.42_android-arm64.apk`,
  Android 8 or later). It opens on a **field view** made for activating with one thumb: the entry docked at the foot
  of the screen, above the keyboard, with the contacts above it, newest at the bottom; the activation, the park spots
  and a map a tab away (beside the log on a tablet); and the screen kept on while QSOXchange is in front. The header
  counts down to a valid activation (10 for POTA and VKFF, 44 for the rest of WWFF, 4 for SOTA). The same logging, checks and log files
  as the desktop's.
- **Start an activation in a few taps.** The quick start finds you and lists the parks near you (POTA, WWFF, AUSParks
  and SiOTA silos), with each one's map and **Directions in Google Maps**; choose one or several, and the grid comes
  from the park. Summits are typed by their reference: SOTA's summit list isn't used until SOTA has approved
  QSOXchange.
- **Commands in the call box**, instead of reaching for buttons: a band (20m, 1.2G), a mode (CW, FT8), a frequency
  (14.074, or .247 for only the kHz), the next contact's time (1432Z, -5m, NOW), the power (5W, kept with each
  contact as TX_PWR), another operator (OP/VK2ABC), **SPOT** yourself (and QRT, QRV, QSY, QRX 10), **NOTE** on the
  last contact, **TODO** reminders for the activation, **WEATHER** (now, and rain or thunderstorms in the next six
  hours), **UNDO**, **SHARE**, LIGHT and DARK, BIGGER and SMALLER. Several in one line (14.074 FT8), and several calls
  at once with commas (VK3ABC,ZL1XYZ). Type **?** for the list.
- **Who's heard you.** Your activation's spots on POTA and ParksnPeaks, every two minutes: the people who spotted you,
  and how many RBN skimmers heard you in the last half hour, and the strongest. The log says when someone spotted
  you in the last half hour.
- **Hold a contact down** for Edit or Delete (Delete asks for a second tap). A tap still opens it.
- **Icom IC-705 over Bluetooth.** Find it, choose it, and QSOXchange connects: the first time, put the radio in
  Pairing Reception and accept QSOXchange on it. The entry follows the radio's band, frequency and mode; the band and
  mode buttons and the kHz box tune it; and the keyer sends CW through it. **Forget this IC-705** drops it to choose
  afresh, and the radio still knows the phone. The CI-V traffic is shown for when something won't work.
- **Send the log's files from the phone:** **Share log files** in the Activation tab (or SHARE) hands the park's upload files and the ADIF to
  email, Drive or a browser.
- **A light theme for bright sun, accent colours, and five text sizes**, bigger for older eyes.
- **Edit QSO: the contact's country** (#54). A country logged or imported wrong (HRD Logbook gave A35TV Australia)
  is put right from the Country list, or worked out again from the call's prefix. The imported continent and zones
  go with it; the right country's come from the country file, in the log, the awards and an ADIF export.

### Changed

- **Updates: Install, Skip this version, and Restart.** When a new version is found, its notes open with **Install**,
  **Not now** and **Skip this version** (in a contest log, only the **Update to …** button and a note, so a contest
  isn't interrupted). A skipped version isn't offered again, the next one is, and **About › Check for updates** still
  shows it. Install downloads and installs it, and **Restart now** starts it (or **Later**: it starts the next time
  QSOXchange opens); the title bar's button says **Restart to update** meanwhile. On Windows the installer closes
  QSOXchange and opens it again itself, as before.

- **Park spots: countries by name.** POTA's references now start with the country's code (AU-1961, JP-0123), so
  Japan, China and Thailand were listed as JP, CN and TH, and Australia twice (POTA's AU and WWFF's VK). Each country
  is now listed once, by name.

### Fixed

- **Settings › Keyer no longer shows "500 Internal Error"** when two of the computer's or phone's audio devices have
  the same name: each name is listed once.
- **The main window opens where you can see it:** left on a screen that's no longer there (a second screen or a
  Sidecar iPad, since unplugged), it opened out of sight. It's put back on the main screen at start.
- **Show main window, in a window popped out** (the chat, a panel): it brings the main window back in front, out of
  the Dock and onto a screen, for when it's gone out of sight on a Mac.
- **On a Mac, clicking QSOXchange in the Dock brings the main window back**, as it does for other apps: out of the
  Dock if it was minimised, shown, onto a screen, and in front. It did nothing before, so a main window gone out of
  sight, with the chat popped out still up, had no way back.

## [26.12.41] - 2026-12-26

### Added

- **Record IDs.** Every contact now has its own ID, the same in every copy of it: the database's random ID and a number, as in `3f9c2a71b0d4-42`. Each log gets a random ID too. A database gets them the first time this version opens it, and contacts an older QSOXchange adds later get theirs the next time. Edits keep a contact's ID, and ADIF export and import carry it in `APP_QSOX_RECORD_ID`; an imported contact whose ID is already in the database is a copy and gets a new one. This is the groundwork for logging on a second device and handing the contacts to the desktop (#14).
- **Field computers.** Log on a laptop in the field and send the log home to the main logger over the network, or
  with a file when there's no network (#14). Settings › Other devices sets a computer up as the main logger (it
  listens on one port, 7374 by default, which can be changed) or as a field computer, which finds the main logger on
  the network and pairs with it: both show the same 6-digit code, and both people accept. After that, **Log › Send to
  main logger** sends the log over an encrypted connection, signed by each end's key, and only the contacts the main
  logger doesn't have are added; sending again says it's already there. The main logger uploads the new contacts to
  QRZ, LoTW, eQSL and Club Log, for each service set to take contacts as they're logged. **Check the connection**
  goes through it step by step and says what to fix, with firewall help for Windows, Mac, Linux and routers. A
  hand-off history on both computers lists each send and file with its time, log, counts and any problem (the last
  1,000 are kept), and the diagnostics report has a section for it, with the keys left out. A field computer takes
  its own DX cluster name when it pairs (KQ4WLR-1), so it and the main logger don't knock each other off the
  cluster. The whole guide is in `docs/field-computers.md`.
- **POTA, VKFF and AUSParks park lists in Settings › Code and park lists:** how many parks are kept on this computer
  and when they were downloaded, with **Download now**, so a computer going to the field can have them before it
  leaves. AUSParks' list now downloads with the others, from ausparks.com, as well as loading from a file. Once
  downloaded, they're kept up to date weekly when QSOXchange starts with a connection, with or without a park log.
- **Lists kept up to date on field computers.** A field computer and its main logger share their POTA, VKFF and
  AUSParks park lists, country file and MASTER.SCP whenever they talk (pairing, after a send, and when the field
  computer starts up on the same network): the newer copy of each goes to the other, keeping when it was downloaded,
  so a laptop switched on at home before a trip has them all for the field. The main logger takes a list only once
  the field computer has shown, with its own key, that it's the one paired, and a list dated in the future is dated
  today.
- **Hunting: a spotted call brings its park.** Typing a call that POTA or ParksnPeaks has spotted at a park, on the entry line's band, fills in the park beside the call, marked "(from spots)", and it's logged with the contact for the hunter awards. A station spotted at two parks on that band (a two-fer) gets both. A spot on another band is offered beside the call to click instead, as the activator may have moved on. The ✕ takes it off. It runs in a summit log, or in an everyday log while the Park spots tile is showing; it needs the internet, and the spots are fetched at most once a minute.
- **Contests panel filters:** show only the contests with a mode (CW, Phone, RTTY or Digital), and only those from a
  part of the world (Australia & Oceania, Asia, Europe, North America), with the worldwide contests open to it, or
  the worldwide ones alone. Kept on this computer.
- **Spot an activator from any log.** **Spot a station** has a **POTA/SOTA activation** box: tick it and type the
  park or summit (US-0034, VKFF-0195, AUS-0133, W4C/CM-001), and the cluster spot starts with it ("POTA US-0034 …"),
  as hunters filter for. A POTA park is spotted on pota.app too, and a VKFF park on ParksnPeaks (with your user ID
  and API key), as you. A summit or AUSParks park goes to the cluster only, as SOTAwatch and AUSParks take spots
  only signed in to their websites. The box starts ticked when the park is known: a park spot clicked, a park found
  in the spots, or a hunter's or chaser's contact spotted from the log.
- **A call clicked in WSJT-X or JTDX goes in the Call box** (#35), with its grid if it sent one, so its heading, the
  rotator's **Turn** and its details show at once. A different call you've typed is left alone.

### Changed

- **Diagnostics report: less about you.** Your name, street address, city, postcode and email are left out
  now, as well as passwords, keys and tokens, and your user name in folder paths shows as `~`. A key or password is
  also hidden wherever else it turns up, such as in a service's error quoting what it was sent. Your callsign, grid
  square, state and country are still in it, as they help with sorting out problems.
- **A field computer doesn't upload as you log** (#14): once it's paired with a main logger, its contacts aren't sent
  to QRZ, Club Log, eQSL or LoTW as they're logged, in any log, as in a park or summit activation. The main logger
  uploads them when they arrive, so each goes up once, from one place. **Upload new contacts** still works there.

### Fixed

- **Edit QSO:** three boxes in a row (RST, Park and Locator, say) fit the window instead of running off its right edge.
- **DX cluster, one callsign in two places:** when another program (another copy of QSOXchange on a field computer,
  say) logs in to the cluster with the same callsign, QSOXchange no longer logs in again every 5 minutes, knocking the
  other off each time. It stops, says so, and offers **Log in as KQ4WLR-1 here** (the next free number on your call),
  which keeps that name for next time. Where you're heard (the Reverse Beacon Network and PSK Reporter) still
  listens for your callsign, without the -1.
- **Rotator with PstRotator:** the compass follows the antenna as it turns (#35). An answer PstRotator sent late was
  read as the answer to the next question, so each was further behind and the compass caught up only once the turn
  stopped.

## [26.12.40] - 2026-12-21

### Added

- **Contests on now and coming up:** a Contests panel, in any log, lists the contests on now, with the time left and
  the exchange to listen for (RST + CQ zone, say), and those starting in the next 7 days, in your time. **Start a log**
  opens New log on it, from its start; **Rules** opens its rules. New log's Contest list has them at the top too, and
  choosing a contest starts the log when it does. It works offline, from when each of QSOXchange's contests runs (now
  in each contest's file); the WA7BNM and ARRL contest calendars are linked for the rest. Hidden in the Minimal and
  POTA views.
- **Contest report:** how the contest went, in one window (Log › Contest report…, or **Report** in Contest info):
  the score, QSOs, points, mults, dupes and invalid; time on and off and every break; the rate over time on the air,
  and the best 60 and 10 minutes; hour by hour, by band, with the hours you were on the air but well under your own
  rate shaded; each band's QSOs, points, new mults and dupes; continents and the most-worked countries; each
  operator's contacts and time on; the dupes and why contacts didn't count; and the year before, from your earlier
  log of the contest. **Copy as text** for a soapbox, a reflector or a club newsletter. As in VK Contest Analyzer's
  breakdowns.
- **Score replay:** play the contest back, or go to any minute of it (Log › Score replay…, or **Replay** in Contest
  info): the score, QSOs, mults and the last hour's rate then, against the year before at the same point; the score
  over the contest, to click or drag along; each band's contacts; and the latest contacts, new mults marked. Play at
  10 minutes, an hour or 4 hours a second. As in VK Contest Analyzer.
- **Fatigue, while you operate:** Contest info shows how long you've been on the air since your last break, and after
  four hours suggests a short one. When you've been on the air most of the last hour but worked well under your usual
  rate (under 60% of it, over your time on the air before), it says so: tired, a band closing, or a run gone quiet.
  Score replay shows the same at each minute of a past contest. As in VK Contest Analyzer's fatigue tracking.
- **The operator in the log, for multi-operator entries:** the Op column, right of Status, shows who made each
  contact in a log whose category is multi-operator, or once any contact says who made it (from a shared log, or
  imported), as well as in a shared log. A contact that doesn't say shows the station's own callsign. With operators
  in the log setup, an **Op** picker at the end of the entry line's band row says who's at the radio: each contact
  is logged with them (WSJT-X's too), and the pick is kept for each log.
- **QSOs by band, under the log:** the By band panel is now the bar chart that was in Contest info, each band
  against the busiest; Contest info no longer has it.
- **On and off time, under the log:** a panel of its own, under QSOs by band, with breaks, the single-operator limit
  and fatigue; Contest info keeps the score, rate, gray line and spots. It can go back to the side panels with ⇥.
- **QSO value, in contest logs:** what the next contact adds to the score: a plain one, a new multiplier and (where
  a contact can be both a new zone and a new country) two, worked from your score now and your latest contacts'
  points on the band you're on; and so how many plain contacts a new multiplier is worth, which grows through the
  contest: the time to go hunting multipliers. Under the log, under On and off time, in contests scored as points
  times multipliers. As in VK Contest Analyzer.
- **Multipliers in QSOs by band:** beside each band's contacts, the multipliers first worked on it.
- **Pace targets:** set a score or a number of QSOs to aim for in Pace (or **Beat 2025**, 5% over last year's
  finish), kept for each contest. Pace shows where the target expects you by now, along last year's run where there
  is one (contests go faster some hours than others), otherwise evenly, and how far ahead or behind you are; more
  than 10% behind for half an hour, and it says so.
- **The 10-minute rule, multi-operator single transmitter:** in a MULTI-OP entry with one transmitter, the entry line
  shows how long the station must stay on its band (10 minutes from its first contact there), and turns red when
  the entry line is on another band too soon.
- **Periods and blocks:** in contests run in operating periods or time blocks (the NZART and WIA field days,
  Trans-Tasman, the Memorial and Sangster), Contest time shows the period or block you're in and the time left, or
  the break and when the next period starts, and when each station can be worked again.
- **When bands were open, in the contest report:** a grid of each band hour by hour, the brighter the more contacts,
  to everywhere or one continent.
- **Gray line, for DX:** a panel in everyday logs with the countries you need (never worked, or not confirmed) in
  the gray line with you now, and at your next sunset and sunrise: the times for a long-path or low-band contact.
- **What you need:** from the DXCC countries panel, every country still missing a band (in a mode, or any), new ones
  first, then those nearest done, with when each band has been busiest to its continent in your log: when to look.
- **QSL follow-up, in Show missing:** each station worked in a country not yet confirmed opens its QRZ.com page (QSL
  route, manager, OQRS), and ✉ marks its card as asked for, kept as ADIF's QSL_RCVD R.
- **9A DX Contest** (Croatian DX Contest, the third full weekend of December): CW and SSB on 160 to 10 m, each
  station once per band and mode. Everyone outside Croatia sends their ITU zone; 9A stations send their county, as
  its number-plate letters (ZG for Zagreb), checked against the 34 in the rules. Points by band and by who's in 9A,
  as the rules have them, with 2 more for each contact from 2300 to 0459 UTC. Multipliers on each band and mode: the
  counties, the ITU zones (a 9A station's from the country file) and the DXCC and WAE countries. Cabrillo as 9A-DX.

- **Ten more contests:**
  - **Weekly CW:** the **K1USN SST** (Mondays and Fridays, name and state or DX), the **ICWC MST** (three a week,
    name and serial; callsigns as multipliers) and the **NCCC Sprint** (Fridays, 30 minutes, NAQP-style).
  - **Europe:** **HA DX** (January), the **EU DX Contest** (February; EU stations send their region, everyone else
    their ITU zone), the **REF Contest** CW (January) and SSB (February), **Holyland** (April) and **LZ DX**
    (November, the weekend before CQ WW CW).
  - **WAE RTTY** (November): everyone works everyone, call areas as multipliers, QTCs either way.

  Each is written from its sponsor's current rules and has a test of its scoring. The REF's rules don't say how
  French stations score among themselves: check that if you are in France.
### Fixed

- **Oceania DX** is scored as its rules have it: points by band (20 on 160 m, 10 on 80 m, 5 on 40 m, 1 on 20 m, 2 on
  15 m, 3 on 10 m) and WPX prefixes on each band as multipliers, from 0600 UTC. A real log now scores exactly as
  N1MM+ scored it.
- **Importing N1MM+ databases:** its everyday DX logs come in as general logs; ARRL 10 Meter, VK Shires, the
  Trans-Tasman (VKTTRTTY) and Remembrance Day (VK_RD_RTTY) logs are recognised; a VK shire or years licensed comes in
  with each contact; and an IARU HF log keeps the zone it sent.

## [26.12.39] - 2026-12-20

### Added

- **Park spots by country:** a country filter in the Park spots tile, listing the countries with spots now, busiest first
  (POTA's and WWFF's references for the same country together). The choice is kept.
- **Chase from a spot:** right-click a spot in the DX cluster or on the band spectrum for **Chase** the call or its country,
  on any band; the Chase panel can narrow the bands.
- **Show missing** on the DXCC countries tile: the countries worked but not confirmed, with the stations worked in each
  (call, band and mode). The DXCC award has it too, as **Worked, not confirmed** ([#29](https://github.com/ezypezy22/qsoxchange/issues/29)).
- **Report a problem or suggest an idea** in About opens a new GitHub issue in your browser ([#29](https://github.com/ezypezy22/qsoxchange/issues/29)).
- **The DX cluster in the middle:** ⇤ in its heading moves it beside the log, sharing the middle with it equally, and
  ⇥ moves it back to the side panels. Its grip moves it up or down like the log's, and drag its edge next to the log
  to make it taller or shorter (double-click the edge to share equally again). Where it is, and its height, are kept.
- **Pace, in contest logs:** how you're going against the same contest in another year, from your earlier logs of it
  in the database: QSOs, multipliers and score ahead or behind at this point in the contest, this hour against that
  hour, both years on a chart, and where this pace would finish. As in VK Contest Analyzer.
- **Missing mults, in contest logs:** the multipliers not worked yet (zones, countries, states, sections, shires and
  the like), on your band where they count per band, with the ones spotted in the last half hour at the top to click
  and work. As in VK Contest Analyzer.
- **Gauges, in contest logs:** dials for total and valid QSOs, the score, the multipliers, the countries, CQ zones and
  band countries worked (in any contest), and each kind of multiplier against all there are (zones, countries,
  states…) with its percentage. As in VK Contest Analyzer.
- **Panels under the log, in contest logs:** Pace, Missing mults, By band, the gauges and the DX cluster sit under
  the log, in columns: Pace above By band, then Missing mults, the gauges and the DX cluster. Drag a panel by its grip
  above or below another to stack them, or between columns for a column of its own. Drag a panel's bottom edge to make
  it taller or shorter, a column's right edge to make it wider or narrower, and the row's edge next to the log to make
  it taller or shorter (double-click an edge to undo), though never so short that a panel's gauges, chart or count
  are cut off, nor taller than all it shows. ⇥ on each sends it to the side panels, and ⇤ there brings it back.
  Reset panel layout puts them back as they started.
- **AUSParks** (from 1 January 2027): AUS-0133 references in park logs, beside POTA and WWFF, for two-fers and
  three-fers. AUSParks' 9,237 parks are built in, named and placed offline, among the parks near you and as the same
  park in another program; a newer list can be loaded in Settings › Code and park lists. Its ten contacts count over
  every visit to the park, across your logs. Park-to-park contacts and an AUSParks parks hunted award. Its upload
  file and spots are to come: AUSParks hasn't published either for apps yet.

## [26.12.38] - 2026-12-18

### Added

- **Conditions: choose the bands shown.** Bands, in the Conditions tile, picks them from 160m to 6m: 60m takes the
  80m–40m forecast, and 160m and 6m, which HamQSL doesn't forecast, are there to click to. The choice is kept.
- **Snow on the waterfall** for the festive season, 1 December to 6 January: ❄ beside Waterfall turns it off and on.
  Not shown when the computer is set to reduce motion.
- **`{SEASON}` in CW messages:** MERRY XMAS up to Boxing Day, then HNY to 6 January, and nothing the rest of the
  year, so `TU {SEASON}` can stay on F3.
- **Santa on the world map on Christmas Eve,** following midnight westward round the world from 1200Z on the 24th,
  with the time he has left.
- **New Year:** a countdown to 0000Z beside the clock on 31 December, and fireworks on the waterfall for a minute
  after 0000Z and after midnight where you are. Each year's first contact has 🎆 beside the call in the log.
- **Fairy lights along the top of the band spectrum** in the festive season, with the snow: ❄ turns them all off.
- **The year in review's holidays card:** your first contact of the year, and how many contacts and countries on
  Christmas Day and New Year's Day.
- **Backups in the cloud: Microsoft OneDrive.** Settings › Backups › Connect Microsoft OneDrive signs in once in the
  browser; after that each backup is uploaded to QSOXchange's own folder in your OneDrive (under Apps), with the same
  number kept there as here. QSOXchange can see only that folder. Optionally, only the newest backup is kept on this
  computer. Google Drive is to follow.
- **Backups in the cloud: Dropbox,** as with OneDrive: Connect Dropbox signs in once, and each backup goes to
  QSOXchange's folder under Apps in your Dropbox.
- **The cloud backup buttons have the Microsoft OneDrive and Dropbox logos.**
- **Your settings in one file.** Settings › Backups › Save settings to a file keeps all of QSOXchange's settings, your
  own contests, voice recordings and the window's layout and preferences in one .zip; Restore settings puts them
  back, on this computer or another, and restarts. Logs aren't in it: they're in the database and its backups.

### Changed

- **Less network work:** contacts sent to the QRZ Logbook as they're logged, and park spots, share one connection
  instead of opening a new one each time, and park spots aren't fetched while QSOXchange is minimised or hidden.

## [26.12.37] - 2026-12-18

### Added

- **The band spectrum shows what each spot is worth**, as the DX cluster does: a chase-list station in the app's
  colour, a new country in orange, a country new on the band or mode in yellow, each label tagged CHASE, ATNO, the band
  or the mode. A station worth a look but not new (an award's new unit, a confirmation still to get) has a dashed
  label. Point at a spot for every reason and the beam heading.
- **Next needed station**: Ctrl+↑ and Ctrl+↓ (⌘ on a Mac), or **◀ Needed** and **Needed ▶** under the band spectrum,
  go to the next needed station up or down the band, tune there and fill its call in. Zoomed in, the spectrum moves
  to show it.
- **The band spectrum in a contest log** works as N1MM+'s band map does, by the contest's own rules: a dupe is greyed
  and struck through, a new multiplier glows orange and is tagged MULT, and the rest are contacts that count. **◀ Next**
  and **Next ▶** (Ctrl+↑/↓) skip the dupes. Point at a spot for its multiplier and points.
- **Who's on the air now, on the band spectrum**: with the Reverse Beacon Network on, a CW or RTTY spot's label shows
  how many skimmers have heard the station in the last 10 minutes, in green with a green ring on its dot when one is on
  your continent. One no skimmer has heard fades: it has probably gone. Point at it for the best signal and its speed.

### Changed

- **Summit logs don't fetch confirmations by themselves**, as park logs already don't: on a summit there's usually
  no internet. Fetch confirmations (LoTW, Club Log, QRZ and eQSL) still works when you ask for it.
- **No NEEDED popups in park and summit logs**: while activating, a needed country (or band, mode or award) spotted
  or decoded doesn't pop up. Stations on your chase list still do.

## [26.12.36] - 2026-12-18

26.12.35 wasn't released on its own: its changes come out in this version.

### Added

- **New log starts with the type of log** (thanks Morgan, KQ4WLR): at a park (activating), on a summit
  (activating), General Logging (DX), or Contest, in a dropdown. The first three pick their log type; Contest shows
  the list of contests, without the general log types.
- **Activating, at a glance.** A park or summit log has a strip over the logging screen: **Activating** your park or
  summit, with today's count toward it (10 for POTA, 4 for SOTA). A **Role** column tags each contact: Activation,
  P2P or S2S, or Dupe, or Check for a park or summit that isn't one (hover for why). An everyday log has the column
  once it has a hunted park (Hunt) or chased summit (Chase).
- **Grid locator from where you are** (thanks Morgan). A new park or summit log fills in your grid by itself, and
  **Locate** beside it finds it again in any log. It tries, in turn: the computer's location service, a GPS plugged in
  by USB or paired by Bluetooth (one sending NMEA; only ports that say they're a GPS are opened, never a radio's),
  your last known position from the past three hours, and in a park log, your park's listed position (marked to
  check, as a park can cover several squares). It says where the grid came from, and a grid you type is left alone.
  Everyday and contest logs keep the home grid from Settings.
- **Parks near you, in a new park log**: offered from the park lists on the computer (the nearest, within 10 km, goes
  in the box to check). A typed park is named, or flagged when it isn't in the list or is more than 50 km from you.
  The park's details and map show beside the form. Activation logs left unnamed are named after the park or summit
  and the date.
- **ADIF backups as you log**, under Settings › Backups: each log is kept as an `.adi` file in as many folders as you
  like (second drive, USB stick, network share, synced folder), rewritten within a few seconds of a change. A folder
  that can't be written is said so and tried again, without holding up logging or the other folders.
- **Needed-station alerts**, from the DX cluster and from WSJT-X's decodes: a new country, or (ticked under
  Settings › DX cluster) a country new on its band or mode, or still unconfirmed. None in a non-assisted contest entry.
- **Worked before**, beside the band strip in a general log: a table of every band by phone, CW and data for the call
  you type (bold) and its country (faint), worked or confirmed, across every log in your database.
- **Chase list**, a side panel in general logs: stations and countries you're after, on any band or only some. What's
  spotted goes to the top (click to go there), then those on a DXpedition now or soon; you're alerted when one is
  spotted or decoded in WSJT-X, and each is ticked off once worked. It suggests DXpeditions to countries you haven't
  worked, and is kept in your database.
- **A chirp for new spots** (#15): the bell in the DX cluster tile turns it on and off. It sounds for each new spot
  the list shows with its filter (New, Band, DXped or All), at most every couple of seconds, and a brighter two-note
  chirp for a needed or chased station's alert.
- **A grid-square layer on the world map** (Grids): the Maidenhead fields, the squares and their names as you zoom in,
  and each square worked or confirmed (LoTW or card) filled in, with a count. Pick a band to see one band. In a general
  log it counts every log in your database; in a contest log, that log.
- **What each spot is worth, in one place.** Every spot is judged for every reason to work it: on your chase list, a
  new country, new on its band, new on its mode, not yet confirmed on that band, confirmed by card but not LoTW, and
  a new unit for an award (a CQ zone, WPX prefix, continent, DX Marathon country or zone, WIA award). The DX cluster
  tags each spot with its best reason and lists them all, with the beam heading and distance, when pointed at. The
  NEEDED alert says why and has a **Turn** button for the rotator; Settings › DX cluster adds LoTW and award alerts.
- **Alerts wait while you're busy**: while you're transmitting (so no chirp goes out on the air), and while a call is
  on the entry line unless it's a new country or chased station; the one kept back shows when you're done, if it's
  still fresh. In a contest log only new countries alert.
- **Who's hearing a spot, from the Reverse Beacon Network.** With RBN turned on (Settings › DX cluster), the skimmers'
  spots of every station are kept for a quarter of an hour, not just yours. Each DX cluster spot shows how many
  skimmers heard it on its band in the last 10 minutes (in green when one is on your continent), and its tooltip says
  which was strongest and where: "heard by 6 skimmers, best 24 dB by JA1XYZ (AS), 2 on your continent". A CW or RTTY
  spot no skimmer has heard says so.
- **Summit activations: SOTA.** A new log type, **Summit activation (SOTA)**: a general log with your summit's reference in the log setup (`W4C/CM-001`) shown on the entry line as **My summit**, and a **Their summit** box for the other station's on a summit-to-summit contact. A reference is the association, region and summit number (`W4C/CM-001`: the Carolinas, Central Mountains, summit 001), and the setup's help explains it. References are tidied as they're logged (`w4c/cm001` becomes `W4C/CM-001`), and one that isn't a summit is flagged. Each station counts once per band and mode (CW, phone or data) on each UTC day. A **Summit activation** panel shows each summit's different stations on the UTC day against the four that activate it, when it was activated, the summit-to-summit contacts and when the UTC day turns over, all offline. The log has a **Their summit** column. As in a park log, contacts aren't sent to the online logs as they're logged. Exported ADIF carries the summits in MY_SOTA_REF and SOTA_REF, as the SOTA database takes them, and importing reads them back (SOTA_REF, or SIG SOTA with SIG_INFO). **Chasing summits:** in any other log, a contact's edit window has a **Summit** box for the summit the station was on, kept in SOTA_REF so it goes out in exports. Summit lookups and spots wait for SOTA's approval to use its API.

### Changed

- **The entry line's NEW COUNTRY, NEW BAND and NEW MODE, and the marks under the bands**, count every log in your
  database.
- **What's needed is judged across every log in your database**, not only the open one: in the DX cluster, band
  spectrum, DXpedition list and ticker.
- **Park spots are hidden in an everyday log** (the Minimal, Standard and Advanced views), and still shown in a park
  activation. **＋ Park spots** at the foot of the side panels brings them back, and they stay.

### Fixed

- **Park logs: a dupe shows as one when it's logged.** A contact with a station already worked on the band and mode that UTC day was counted toward the park's ten until the log was opened again; it's now marked a dupe, and not counted, straight away. Summit logs too, with their summit warnings.
- **Windows installer: an upgrade installs over the old version**, keeping the saved panel layout.

## [26.12.34] - 2026-12-15

### Added
- Releases are submitted to winget (VK2YI.QSOXchange) when they're published, and the Microsoft Store package to
  the Store when a version is tagged.

## [26.12.33] - 2026-12-13

### Added

- **A reminder in a non-assisted contest entry**: where the log setup says NON-ASSISTED, the DX cluster panel and the band spectrum say that using spots makes it an assisted entry.
- **Contest info shows time on the air against the single-operator limit** where the rules have one (NAQP 10 of 12 hours, ARRL 10 Meter 36 of 48, Sweepstakes, RTTY Roundup, ARRL Digital and the FT Challenge 24 of 30, CQ WPX RTTY 30 of 48 with hour-long breaks, Stew Perry 14 of 24): amber near it, red past it. Custom contests: `max_on_minutes` and `min_off_minutes`.
- **About has a Ko-fi link**, for anyone who'd like to help with what QSOXchange costs to make.
- **= sends the last message again**, as in N1MM+ (in a contest, from the entry line).
- **Pin logs to the top of the list** with 📌, in the list when a database opens and under Log ▾. Pins are kept in the database, so they go with it; an older QSOXchange opens it as before.
- **An antenna's range** under Settings › Antenna (**Only from … to … MHz**): following the radio stays inside it, and Tune refuses outside it. A SteppIR doesn't say what it covers, so a 20 to 6 m yagi is no longer sent 3.5 MHz.
- **QSOXchange knows when the radio is transmitting**, whatever keys it (the keyer, the microphone, WSJT-X): asked of Hamlib and FLRig radios with each reading, and followed from TCI and FlexRadio. The title bar shows **TX** beside the frequency, and an UltraBeam or SteppIR following the radio waits until it's back on receive. A radio that can't say is treated as before.
- **ALARA Contest**, the Australian Ladies Amateur Radio Association's, from its rules: phone and CW on 80 to 10 m, the exchange your name and ALARA, YL or OM (`JENNY YL`); 5 points for an ALARA member, 4 for another YL and, for a YL, 3 for an OM (OMs work YLs only), CW double; no multipliers; a station again on the same band and mode after more than an hour.
- **North American QSO Party (NAQP)**, CW, SSB and RTTY, from the 2026 rules: 12 hours, the exchange your name and (in North America) state, province or prefix, typed as `TREY CA`; 1 point a contact; the states (Alaska and Hawaii too), DC, the Canadian provinces and territories and the other North American countries as multipliers on each band. Stations outside North America send their name only and work North America only.
- **Custom contests:** `number_rules = "naqp"`, `one_station_on_also` (countries counted as on that continent too), and `only_cont` for country multipliers.
- **Scandinavian Activity Contest (SAC)**, CW and SSB, from its 2026 rules: Scandinavian stations score 2 for Europe and 3 beyond it, with DXCC countries on each band as multipliers; everyone else scores for Scandinavian stations, 1, or 3 on 80 and 40 m from outside Europe, with each Scandinavian country's call areas on each band (SM3, SK3 and 7S3 are one; a call with no digit is area 0).
- **Custom contests:** `[home]` can name countries without a code of their own (its `name` says what their stations are called), points `kind = "sac"`, and `first_digit_area` for call-area multipliers.
- **International FT Challenge**, the December FT4 and FT8 contest that took the FT Roundup's place in 2024: 80 to 10 m, a grid square exchange, 1 point plus 1 for each 3000 km, and grid fields on each band as multipliers.

### Fixed

- **The Esri maps no longer stall the app**: the map is loaded after start-up and reshaped a strip at a time, so the band spectrum keeps moving, and a replay redraws a picture map's background every ten replayed minutes rather than every minute.
- **The DX cluster's headings line up with its columns**: the widths followed each row's text size, and the heading row's is smaller. The last column is headed Band.
- **The DX cluster's columns line up, with headings.** In a wide tile each row's mode, time and spotter sat where its tag at the end left room, so they wandered from row to row; now every column but the country has a fixed width, and a heading row names them. Wide enough, the spot's comment has a column too.
- **The DX cluster pops out wide enough for all of it** (860 pixels), and widens itself to that if it was left narrower.

### Changed

- **Contest logs have the DXpeditions panel too**, as they have the DX cluster.
- **Chat lists who's offline**: below the stations online, those seen in the chat in the last 30 days and not online now, shaded, with ✕ (hover for when they were last seen). Remembered on this computer for each chat server.
- **Chat: someone away shows shaded and in italics** in the list of who's online, beside the amber dot.
- **The log setup fits without scrolling**: contest and exchange, categories, and station details side by side (fewer columns in a narrow window), the station details two to a row.

## [26.12.32] - 2026-12-13

### Added

- **The DX cluster shows who spotted each station, the mode and the time** (issue #11). In a wide tile (popped out, or the side column dragged wider) they're columns of their own; in the side column, **Details** adds a small second line under each spot with them and the comment. The mode is QSOXchange's best guess: one the comment names, FT8 or FT4 on their frequencies, else the band plan.

### Fixed

- **Keyer changes are saved by the Settings window's Save.** Since 26.12.30 the Keyer tab had a Save keyer button of its own, below F12, and the window's Save didn't keep the keyer, so changes saved that way were lost (issue #12). Now Save keeps them with the rest, and Cancel drops them.

## [26.12.31] - 2026-12-12

### Added

- **ESM, Enter sends messages, as in N1MM+.** Ctrl+M (or ESM on the keyer bar) turns it on, in CW and phone apart. In Run, Enter sends CQ with no call, then his call and the exchange (F5 + F2), AGN? (F8) while what came back is missing, and TU (F3) and logs; in S&P, your call (F4) until the exchange is in, then the exchange (F2) and logs. The key Enter sends next is lit blue, and the Log button when it logs. A call corrected after the exchange went is sent with the TU.
- **Insert (or ;) sends his call and the exchange, ' sends TU and logs**, and Alt+Enter logs without sending (with ESM) or sends TU and logs (without), as in N1MM+.

### Changed

- **About is a button of its own again**, after View. More ▾ only shows in a window too narrow for every button.
- **Esc leaves the call where it is.** It stops sending and CQ repeat; Alt+W or Ctrl+W (or Wipe) clears the entry line, as in N1MM+.

### Fixed

- **Back-to-back CW messages have a space between them.** F5 then F2 sent VK1ABC5NN; now it's VK1ABC 5NN, a word space apart, as if typed as one.

## [26.12.30] - 2026-12-12

### Added

- **Cut numbers in CW, as in N1MM.** The Keyer tab chooses how a serial number's leading zeros are sent (T, O, 0 or left out: TT9, OO9, 009, 9; T to start with) and which of its other digits are cut (none; 0 and 9 as T and N; or all, 1 A, 5 E, 7 G, 8 D, 9 N, 0 T). They apply to `#` and to the serial in `{EXCH}`; 599 is still 5NN.
- **Windows can be moved.** Drag Settings, or any other window, by its title; double-click the title to centre it again.

### Changed

- **The keyer is a tab of Settings**, after Antenna, with its own Save. Right-clicking an F-key opens it.
- **The title bar is Log, Settings, Awards, Mission control, then View.** About is in More ▾, which is always there.
- **Space in a contest goes from the call straight to what's received**, past the reports that already hold 59 or 599, as in N1MM. Tab still stops at every field.
- **The contest time shows the end's date** when the contest ends on another day (00:00 – 2026-12-14 00:00), rather than 00:00 – 0000.

### Fixed

- **CW messages queue, as in N1MM+.** F5 then F2 sends all of F5, then F2. Before, the second cut the first short, muddling both. Esc stops the one going out and drops the rest. Another F-key ends CQ repeat.
- **The exchange box shows six characters**: ARRL 10 Meter's "state" and longer codes were cut off.
- **Contest logs have the DX cluster, and the band spectrum with its spots** (in the Advanced view): they were only in general logs. Park spots are only in general and park logs now, not contests.
- **Closing QSOXchange closes every window at once.** A popped-out chat or panel stayed up while the last backup ran.
- **Antenna: Retract stays retracted.** With "follow the radio" on, an UltraBeam went straight back out after retracting; now it stays in until you tune it, turn it or calibrate.
- **Antenna: no automatic move while the keyer is sending** a CW or voice message: it waits until the message ends.
- **Antenna: an UltraBeam move is never taken for a repeat.** Each connection starts its command numbers somewhere new, so the first move after connecting isn't skipped.
- **Antenna: a tune the controller doesn't take is tried again**, up to three times, rather than left until the radio moves.

## [26.12.29] - 2026-12-12

### Fixed

- **ARRL 10 Meter: DX stations can work each other.** A contact between two stations outside W/VE/XE was marked invalid; the rules let any station work any other, so it now scores its points and its DXCC multiplier.

## [26.12.28] - 2026-12-12

### Added

- **More contests.** CQ WW RTTY, CQ WPX RTTY, ARRL RTTY Roundup, ARRL International Digital, ARRL 160-Meter, Russian DX Contest, Stew Perry Topband Distance Challenge, RSGB Commonwealth (BERU), Asia-Pacific Sprint, WIA Ross Hull Memorial, WAG, SP DX, UBA DX (CW and SSB), PACC and King of Spain (CW and SSB), and WW Digi DX (CQ WW DIGI), each from its sponsor's current rules. Where a rule needs the other station's log (Stew Perry's low-power bonus, UBA's Belgian bonus) or a figure set each year (Commonwealth's latitude factor), the contest file says so.
- **Custom contests can say more:** a home area whose stations send a state, section, oblast, DOK or province while others send a serial or nothing; distance points in steps; the best N days; call-area bonuses; that one station in each contact must be in a region; points by home, away or a group of countries; and country multipliers limited to a list or counted by call area.
- **Chat tabs close.** × closes a private conversation (it comes back when the station writes again), deletes your own room, leaves a locked room or hides an open one.
- **Chat says when its server is older** than private messages, rooms and statuses need.

### Fixed

- **Awards count DXKeeper's verified confirmations.** A QSL card or LoTW confirmation marked V (verified) counts as confirmed, in a log imported before as well. One log went from 262 confirmed countries to 306.
- **A contact written twice in an imported file keeps its confirmation**, whichever copy has it. Use **Import confirmations** with the same file to recover these in a log already imported.
- **The WIA awards count eQSLs from Authenticity Guaranteed stations**, as the WIA's rules accept.

## [26.12.27] - 2026-12-12

### Added

- **WIA awards.** Awards has a **WIA awards** heading, from the WIA's DX Awards rules: WIA DXCC (Open, Phone, CW and Data), WIA Oceania, Worked All VK Call Areas (HF and VHF), Worked All States (VHF), Islands of Australia (the 56 IOTA groups), WIA Grid Square (HF together, then each band), VHF Century Club, Fifty on 50 and the WIA Antarctic award. They count contacts confirmed by LoTW and QSL card. Where an award asks for several contacts in a place, or on several bands, it shows how far along you are (such as 7/10).
- **Who's on the chat.** A column beside the chat lists the stations online, each with a dot for online, away or busy. Set your own status; you're shown as away by yourself after ten minutes without touching QSOXchange.
- **Private messages.** Click a station in the list to talk to them alone, in a tab of its own. Private messages aren't kept on the server.
- **Your own chat rooms.** **+ Room** makes a room, open to everyone or locked: a locked room, and what's said in it, is seen only by you and the stations you invite. Its owner can lock or unlock it, invite or remove stations, and delete it.
- **Esri maps.** The world map has two more backgrounds, Esri imagery (satellite) and Esri streets.

### Changed

- **Radio, Rotator and Antenna are tabs of Settings**, each with its own **Connect**, instead of windows of their own. **Settings…** in the title bar is now a button that opens Settings, with no menu.
- **Faster start.** Windows used now and then (Awards, the keyer, About and others) load the first time they're opened, which halves what's loaded at start-up; the chat window opens a moment after the main one, without taking the keyboard from the log; and the window starts dark instead of white. The diagnostics report says how long start-up took.
- **The world map's Night is now Greyline.**

### Fixed

- **The title bar can be grabbed anywhere** that isn't a button, box, the clock or the colour slider, to move the window (and double-clicked there to maximise); some parts of it couldn't be.
- **Closing QSOXchange on a Mac** could crash it as it quit (inside the system's WebKit), and the Mac then showed it starting again, or as running in the background. It now quits with its windows still in place.
- **The Update button keeps its colour** when the mouse is over it, instead of going dark.

## [26.12.26] - 2026-12-12

### Added

- **Park activations: POTA, and WWFF / VKFF.** A new log type, **Park activation (POTA, WWFF / VKFF)**: a general log (name and QTH lookups, DXCC, awards and the online logbooks work as usual) with your park's references in the log setup (a POTA park such as `AU-1961`, several for an n-fer, and a WWFF reference such as `VKFF-0195`, one at a time), and a **Park** box on the entry line for the other station's on a park-to-park contact. References are tidied as they're logged (`au1961` becomes `AU-1961`), and one that isn't a park is flagged. Each station counts once per band and mode (CW, phone or data) on each UTC day. A **Park activation** panel shows each POTA park's contacts on the UTC day against the ten an activation needs (sessions on the same day add up), each WWFF reference's in the whole log against its total (10 for VKFF, 44 for WWFF elsewhere, built up over activations), the contacts in the last hour and the park-to-park ones. **Log › Park upload files…** writes the files the programs take, without dupes: for pota.app, one for each POTA park and UTC day (`CALL@PARK-YYYYMMDD.adi`, the park in MY_SIG_INFO); for the WWFF (VKFF) log manager, one for each reference (`CALL@REF YYYYMMDD.adi`, MY_SIG WWFF). Exported ADIF carries the references (POTA in MY_SIG and SIG, WWFF in MY_WWFF_REF and WWFF_REF), and importing reads the other station's. A park log opens in its own **POTA** view (under View) with only what an activation needs: the entry line, the activation's progress, Worked before and the log; opening another log goes back to the view you had.

- **Park details, offline.** A **Park** tile in a park log shows each reference's name, type, state, grid square and position, with a map of the park (from OpenStreetMap), and the other station's park is named on the entry line for a park-to-park contact. They're looked up online when the log is set up or opened with a connection (POTA's from pota.app, WWFF's from GMA) and kept on this computer, map tiles included, so they're all there in the field without the internet; **Refresh details** looks them up again. With a park log, POTA's whole list of parks (about 10 MB) is downloaded and refreshed weekly like the country file, so any POTA park typed is named offline.
- **More for the activator.** The **Park activation** panel now has:
  - **Spot me**: post a spot of yourself, a POTA park to POTA and a WWFF (VKFF) reference to ParksnPeaks (your ParksnPeaks user ID and API key go in Settings › Integrations › ParksnPeaks), with the radio's frequency filled in; after ten quiet minutes it turns into **Re-spot?**. It needs the internet, such as a phone's hotspot.
  - **Now at**: move to another park (or parks) from the panel, and the next contacts are from there.
  - **New UTC day in …**: when POTA's count starts again, in amber for the last two hours.
  - When each POTA park reached ten, a bar graph of the last hour's pace, the time on air, the contacts by band and mode, and the park-to-park ones.
  - Sunrise and sunset at the park, worked out offline from its position (or the log's grid square).
- **All spots in the DX cluster.** **All spots** in the cluster panel's list shows every spot, not just the needed ones, with new countries, new bands and DXpeditions still marked.
- **Park spots.** A **Park spots** panel lists the activators on the air now, from POTA and ParksnPeaks (VKFF), newest first, refreshed each minute, with "my band only" and POTA/WWFF filters. Click one to tune to it and fill in its call, and its park: in a park log's Park box, or, in any other log, a park chip that's logged with the contact. A park you haven't worked is marked NEW. It's in the POTA view, and can be shown in any other.
- **Hunting parks.** A contact's **Park** (POTA, WWFF or both) can be set in its edit window, and is kept in its ADIF fields (POTA_REF, WWFF_REF, SIG and SIG_INFO), so it goes out in exports and to the online logs. Awards has **POTA parks hunted** and **WWFF references hunted**, counting the parks worked (and park-to-park contacts in park logs).
- **Two-fers.** Type a POTA park and QSOXchange offers the same park's VKFF reference (or the other way round), matched by name or position from the park lists, offline: in the log setup, Now at, and the Park box. VKFF's list (from ParksnPeaks) is downloaded weekly beside POTA's, so VKFF parks are named offline too.
- **Pile-ups.** In a park log the call is bigger, and the activation panel shows the last five contacts, to check a call that comes back.
- **Activation summary.** **Summary** in the activation panel draws the activation as a picture, the park's map beside your call, the park, the day and the numbers, to save and share.
- **Before you go.** **Plan** in the activation panel checks what's ready for the field (the parks' details and map kept, the park lists recent, your call and park set), with **Get ready** to fetch what's missing, and writes an alert to copy and paste into POTA's or ParksnPeaks' page.
- **Touch screens.** On a tablet or a touch-screen laptop, buttons, boxes and menus are bigger, for a finger.
- **The keyer knows your park.** `{PARK}` in a CW message is your park (AU-1961 goes out as AU 1961), and **POTA messages** in the keyer's settings fills Run with a park activation's set: CQ POTA, the report, TU, park-to-park and more.
- **Names offline.** The entry line fills in a station's name from any of your logs, not just the open one, so the regulars are named in the field where QRZ.com can't be reached.
- **A park log stays off the internet.** Opening one doesn't fetch confirmations by itself, and contacts aren't sent to QRZ, Club Log, LoTW or eQSL as they're logged: back home, Upload new contacts sends them. Fetch confirmations still works when asked.

### Changed

- **Awards is quicker on a big log.** The window sorts the log's contacts once, not again for each award: on a log of 50,000 contacts, each click (an award, a mode, a year or a continent) takes about a fifth of the time it did (about 40 ms instead of 215).
- **Updating shows how it's going.** After **Update now**, the release notes window stays open with the download's progress, and says why if it fails, with **Try again**.

### Fixed

- **PstRotator that turns but doesn't say where it points.** QSOXchange now reads PstRotator's answer in either of the forms it sends it, and when none comes back, the Rotator tile shows the heading last sent (marked *sent*) rather than nothing, and says which UDP port on this computer PstRotator answers to, to allow in the firewall.
- **"No update for this computer" said plainly.** On a Mac, when the newest release had only a download and no automatic update, About showed the updater's error about "fallback platforms"; it now says to get the new version from the releases page.
- **Reconnecting the antenna controller** no longer fails for a few seconds with the port busy: the new connection waits for the old one to let go of it.
- **The logs window is wider**, so long log names fit and the rename and delete buttons on the right are in view.
- **A park log shows DUPE on the entry line**, with when the station can be worked again (00:00 UTC), and a park reference that isn't one.
- **The spot right-click menu stays in the window** near its bottom edge, now that it can have four items.

## [26.12.25] - 2026-12-11

### Fixed

- **The UltraBeam controller's firmware shows as it should.** An RCU-06 on firmware 4.42 showed as 4.66 in Antenna….

### Added

- **See what's new before updating.** **Update to …** in the title bar (and in About) now shows the new version's release notes first, with **Update now** and **Not now**; nothing is downloaded until you choose to.
- **Updates found while QSOXchange is running.** It looks for a new version every six hours as well as at start-up (unless that's turned off in Settings), and says when it finds one, beside the Update button.
- **SteppIR antennas.** **Antenna…** (under Settings) now also connects to a SteppIR SDA 100 controller on its Data Out port (a three-wire null-modem lead) or an SDA 2000 on its USB port, at the controller's baud rate. As for an UltraBeam, it shows where the antenna is tuned and whether its elements are moving, switches it between **Normal**, **180°** and **Both ways** (and **¾ wave** for a SteppIR vertical), tunes it to the radio, follows the radio, and retracts the elements; **Calibrate** puts the controller back in step with them. After a retract the controller takes no frequency changes until it's next tuned, and the window says so.
- **Emoji in the chat.** A 🙂 button beside Send opens a picker of emoji to put in a message, and typed emoticons such as `:)`, `:D`, `;)`, `:(` and `<3` show as emoji, in messages, pop-ups and notifications.
- **Post a spot in the chat.** Right-click a spot in the DX cluster or on the band spectrum and choose **Post … in chat**: it goes to the chat's DX room as "VK9XX 14025.0 Norfolk Island · CW up 2 (VK2YI 07:12Z)", and the chat opens that room. Shown when the chat is on; from a popped-out DX cluster or chat window too.
- **The chat opens in its own window** when QSOXchange starts, at a comfortable 440 × 620; turn it off under Settings › Chat. A chat window left stretched taller than most of the screen opens at that size again.

### Changed

- **A tidier title bar.** Sharing a log and joining a shared one are now at the bottom of the **Log ▾** menu, and the Log button says when the log is shared ("Log · sharing (2)"). **Settings** is now a menu: **Settings…**, then **Radio…**, **Rotator…** and **Antenna…**.

## [26.12.24] - 2026-12-11

### Added

- **Awards by year and by continent.** Two new choices beside the Awards filters: **All years** or one year, and **All continents** or one (North America, Europe, Oceania and so on). The counts, the bars down the left, the grid and the claim list then count only the contacts made in that year, or with stations on that continent, and the line above the grid says so ("with Europe, in 2025"). The DX Marathon's year is chosen there too.
- **Share the radio with WSJT-X and JTDX, without OmniRig.** For a radio connected through Hamlib, **Share the radio with WSJT-X / JTDX** in Radio… runs QSOXchange's rigctld on a fixed port (4532 to start with, this computer only). In WSJT-X or JTDX, choose **Hamlib NET rigctl** at `127.0.0.1:4532` with PTT on **CAT**: they tune and key the radio through QSOXchange while it keeps following the radio, so nothing else needs the COM port. If another program already has the port, Radio… says so.
- **UltraBeam antennas.** **Antenna…** in the title bar connects to an UltraBeam antenna's RCU-06 controller on its USB port. It shows where the antenna is tuned and whether its elements are moving, switches it between **Normal**, **180°** and **Both ways**, tunes it to the radio's frequency at a click, and retracts the elements (after a second click). With **Follow the radio's frequency**, the antenna retunes by itself when the radio has settled on a frequency more than a step (25 kHz to start with) from where the antenna is, from any radio QSOXchange controls, including FlexRadio and TCI radios the RCU-06 can't follow on its own.
- **A soft ping for chat.** A message from someone else that comes in while you're in another program plays a short, quiet two-note ping (once for a burst of messages). It's on to start with; turn it off, or hear it with **Test**, under Settings › Chat.
- **Tooltips in Settings › Integrations.** Pointing at a box, tick or button on the QRZ.com, Club Log, LoTW and eQSL pages (and at those four tabs) says what it's for and where to find what it asks for.

### Changed

- **The QRZ Logbook API key is hidden** as it's typed, as the Club Log token and the passwords already were.

## [26.12.23] - 2026-12-11

### Fixed

- **Clicking a spot tunes every kind of radio, not just TCI.** A radio connected through Hamlib (on a USB or serial port, or a rigctld you run), FLRig or a FlexRadio was followed, but clicking a spot (on the band spectrum, in the DX cluster, DXpeditions, the map, the ticker or the SPOTTED alert), or a band (on the entry line or in Conditions), didn't move it: only TCI radios were tuned, and the others were passed over without a word. Now each is tuned, and the mode set to the spot's (SSB on the band's sideband, CW, data on upper sideband data such as USB-D, RTTY, AM or FM) when the radio isn't in it already, so a filter set on the radio is kept. A mode the radio won't take leaves the mode alone and still tunes; a frequency it won't take is said on the entry line. FLRig gets CW, USB and LSB, as its other modes are named differently for each radio; a FlexRadio tunes the slice QSOXchange follows.

### Added

- **Awards.** **Awards** in the title bar (general logs) shows how far along you are with **DXCC**, **Worked All Zones**, **Worked All Continents**, **WPX** and **VUCC**, and a **Grid squares** report, in one window: a card for each with a bar to the next level, then for the one chosen, the confirmed and worked counts by mode (or, for VUCC, by band), every zone, continent, country, prefix or grid square by band (W worked, ✓ confirmed), and filters for what's not confirmed or not worked. Each award counts the confirmations its sponsor accepts (LoTW and QSL cards to start with); tick eQSL or QRZ.com to count those too. The **Claim list** gives the first confirmed contact for each, and how it's confirmed, with **Copy as CSV** for an application. **More DXCC…** opens the DXCC window as before.
- **Worked All States, IOTA and the DX Marathon** in Awards. WAS counts the 50 states (Alaska and Hawaii by their DXCC entity, Washington DC for Maryland), IOTA counts island groups, and the CQ DX Marathon counts the countries and CQ zones worked in a year you choose, confirmed or not. WAZ and WPX are now called **CQ WAZ** and **CQ WPX**.
- **eQSL.** Settings › Integrations › eQSL takes your eQSL.cc username and password (and a QTH nickname, if your account has more than one QTH), with **Test login**. **Upload new contacts** sends the contacts not yet on eQSL, 250 at a time, and marks the ones it took or already had, saying which it turned down and why; **Send each contact as it's logged** does it as you go, and **Upload to eQSL** is in the log's right-click menu. **Fetch confirmations** reads your eQSL inbox since the last fetch and marks the matching contacts confirmed by eQSL, noting AG (Authenticity Guaranteed); eQSL is also fetched with LoTW, Club Log and QRZ by the log's Fetch confirmations and every six hours. The log's column is now **LoTW·CL·QRZ·eQSL**, with an **E** badge (underlined for AG). eQSL confirmations still don't count as confirmed for DXCC; tick eQSL in Awards where an award takes them.
- **State and IOTA in the edit window.** A contact's state or province and its IOTA reference can be typed or corrected there, and **Look up on QRZ** fills a blank state. A contact logged while QRZ.com lookups are on keeps QRZ.com's state. Both are written to ADIF exports, and come in from ADIF imports (DXKeeper writes them).

### Changed

- **A contact's CQ and ITU zones come from its call**, not its country as a whole: a VK6 station is in CQ zone 29, where every VK contact used to be zone 30. A zone the contact carries itself (from an imported ADIF file) comes first.

- **The VK5GR cluster** (gate.vk5gr.id.au, port 7300) is in the list of DX clusters to choose from in Settings › DX cluster, as well as the HRD cluster.
- **The view is chosen from a View ▾ menu** in the title bar, instead of the Min, Std and Adv buttons, to save room: Minimal, Standard or Advanced, and **Reset panel layout** for the view you're in. In a narrow window it goes into More ▾ as View ▸.

## [26.12.22] - 2026-12-08

### Added

- **Confirmations are fetched by themselves**: from LoTW, Club Log and QRZ (each one set up), soon after a general log opens and every six hours while it's open, as the log's Fetch confirmations button does. Opening a log fetches only if it hasn't been fetched into in the last half hour. Turn it off in Settings › Confirmations.

### Fixed

- **A Club Log fetch keeps some of the day's requests back.** It stops when only 50 of Club Log's 500 a day are left, so contacts can still be sent, and says to fetch again tomorrow.

## [26.12.21] - 2026-12-08

### Fixed

- **Correcting a call no longer sends the cursor to the end of it.** Fixing a prefix in the middle of a call, the box put the cursor after the last letter as it turned the call into capitals. The exchange box did the same. Now the cursor stays where you're typing.
- **The report boxes hold 59 from the start, as in N1MM+** (599 on CW and RTTY; none for FT8 and other modes that report in dB). Moving into one puts the cursor at its end, so Backspace and a 5 make it a 55. A box takes no more digits than the report has: two on phone, three on CW and RTTY. Before, they were empty until you moved in, and then the whole report was selected.

## [26.12.20] - 2026-12-07

### Added

- **Alt+P spots the call on the entry line**, as N1MM+'s Spot It does: the spot box opens with the cursor in the comment, and Enter sends it.
- **A comment on a spot from the entry line or the log.** Spot on the entry line, and Spot in a contact's right-click menu, now open the spot box with the call and frequency filled in and the cursor in the comment: write one (or keep what's there) and press Enter. It starts with the entry line's comment, or the mode. Before, the entry line sent its contact comment without showing it, and the log sent just the mode. The box warns when the contact from the log was more than two hours ago. (#1)
- **A warning before closing with a contact not logged**, as N1MM+ gives. Closing QSOXchange (its ✕, Alt+F4, or ⌘Q on a Mac) with a call on the entry line asks first: go back and log it, or close without logging. (#7)

### Fixed

- **The title bar's free room drags the window again.** When the DXpedition ticker didn't fit, the buttons put away to make room for it stayed away, leaving a gap that couldn't be used to drag the window. Now they come back while they fit, and any room left is a place to drag the window by.

## [26.12.19] - 2026-12-06

### Added

- **Back to the latest contact in one click.** Scrolled well down the log, a **↑ Latest** button appears in its corner and goes straight back to the newest contact. With the log sorted by a column, **↑ Top** goes to the top of that sort and **Latest** puts the log back in its own order, newest first.

### Fixed

- **Fetching from Club Log copes with Club Log's faults.** Club Log can fail now and then partway through a big log ("The API hit an unexpected error"), and that stopped the whole fetch. Now QSOXchange waits and asks again (after 3, 10 and 30 seconds), then in smaller pages, and if Club Log fails on one contact every time, steps past it. It keeps to Club Log's 60 requests a minute, and waits when Club Log asks it to. If Club Log still won't go on, everything that came in before is used, and the message says where it stopped. (#6)

## [26.12.18] - 2026-12-06

### Added

- **N1MM+'s rotator keys.** **Alt+J** turns the antenna to the call on the entry line by the short path, **Alt+L** by the long path, and **Ctrl+Alt+J** stops it, as in N1MM+. Alt+T and Shift+Alt+T still work. On a Mac, Alt is the Option key.

### Fixed

- **A LoTW fetch that worked no longer ends on an "Internal Error" (500) page.** Its result reached the log without the fields left out when they're empty, and the log couldn't draw. Now it's filled in, as the Club Log and QRZ fetches' are, and a test checks every call that brings back the log.
- **Fetching confirmations from LoTW no longer fails on a big log** with "error decoding response body". A first fetch for a log of thousands of contacts can take LoTW several minutes to make and send, and QSOXchange gave up after three. Now it waits as long as LoTW keeps sending, and gives up only if LoTW goes quiet for three minutes (or after 20 in all), saying so plainly. It also asks LoTW for a smaller report, without the station details it doesn't use, which is quicker. (#5)
- **Fetching from Club Log gets past a contact Club Log can't send.** Club Log can fail on one contact in a log every time ("The API hit an unexpected error"), and that stopped the whole fetch. Now QSOXchange takes everything before it in smaller pages, steps past that one contact and carries on, then says how many were left out. It spends at most 80 of Club Log's 500 requests a day doing this. (#6)
- **A failed download says why:** a timeout or a dropped connection, rather than only "error decoding response body".

## [26.12.17] - 2026-12-06

### Added

- **Three views: Minimal, Standard and Advanced.** A switch in the title bar chooses how much is on screen. **Minimal** is the entry line and the log (with the score and time in a contest), with no side column, in a small window of its own: out of full screen, about 980 × 600 to start, and as small as 940 × 480. The UTC clock leaves the title bar. You're still told when you're spotted: a red **SPOTTED** alert in the corner for 30 seconds (click it to go to the frequency), and a notification when QSOXchange isn't in front. **Test the alert** is back in Settings › DX cluster: it shows the alert with a made-up spot of your call, and sends its notification. Leaving Minimal puts the window back as it was, maximised or full screen included, and each size is remembered. **Standard** adds DXCC countries, By band, Contest info, the DX cluster, the world map and Worked before. **Advanced** is everything: Conditions, DXpeditions, Chat, the Rotator and the band spectrum too. Each view remembers the panels you hide or show in it; **Reset panel layout** (in About) puts the view you're in back to how it started. If you've used QSOXchange before, it opens in Advanced, with your panels as they were.
- **Chat pop-ups.** A **Pop-ups** button in the Chat panel shows a message you're not looking at (the chat is out of sight, or it's in another room) for 8 seconds in the bottom right corner of the window. Click one to go to its room. Off until you turn it on.
- **Pictures of the Earth on the world map.** A new **◐** button beside the map's style changes how the Earth looks: **Dots** (as before, the clearest under spots), **Satellite** (NASA's Blue Marble, the Earth from space) or **City lights** (NASA's Black Marble, the Earth at night). With Night on, Satellite shows the city lights on the night side, blending into daylight across the gray line. They work on the World, Beam and Globe maps, and offline: the pictures come with QSOXchange.
- **The world map shows day and night properly.** With **Night** on, the whole night side is shaded, the sea too, the gray line (dawn and dusk) is a band of its own with a clearer line through it, and a sun marks where it's overhead. The sun's position is also exact now: it could be out by up to 4° of longitude.
- **Fetch confirmations from the log.** A **Fetch confirmations** button beside the log's dates fetches from LoTW, Club Log and the QRZ Logbook one after another, and marks the contacts they confirm. A line for each shows what it's doing as it goes (signing in, how much of the report has come, how many contacts so far, matching them with the log), how long it took, and what it found; one that isn't set up in Settings is skipped, and says so.

### Changed

- **NEW is now ATNO** (an all-time new one): the badge beside a first contact with a country in the log, and on a country you need in the DX cluster and DXpeditions panels.
- **The L, C and Q badges in the log turn blue when confirmed.** They're outlined while sent and not confirmed yet, and filled blue once confirmed: L by LoTW, Q by the QRZ Logbook, and C by a QSL card or LoTW (Club Log has no confirmations of its own, and counts those, as DXCC does). Before, only L showed a confirmation, and in green.

### Fixed

- **The title bar no longer squashes in a narrow window.** The menu's buttons were drawn under the radio, WSJT-X and clock readouts. Now the readouts keep their size, and the buttons that don't fit (Mission control first, then About, Keyer, Rotator, Radio, the view switch, Settings and Share) go into a **More ▾** menu (Share last of all). Under 1400 px wide the version number is left out, and the accent colour slider moves into More ▾ too.
- **The DXCC award window labels its "Any" column.** The column after the country, showing whether it's worked or confirmed on any band, had no heading, so its ticks looked like a band's. It's headed **Any**, with its count of confirmed countries, and set apart from the bands.

## [26.12.16] - 2026-12-05

### Fixed

- **The radio is never left transmitting by a voice message.** If the radio was slow to answer the key-up, the message gave up but its key-up still reached the radio later, with nothing to unkey it. Now an unkey always follows. Pressing another F-key during a message no longer unkeys the radio while the new one plays (messages take turns, as CW already did), and quitting QSOXchange during a message unkeys the radio first.
- **A typed é, Ü or Cyrillic letter can no longer crash a log.** In an exchange (a Field Day class, a shire code), a received locator, a call with no digit yet, or a signal report, a character that isn't plain ASCII could stop QSOXchange, and as the contact was already saved, stop the log every time it was opened.
- **A confirmation from LoTW, Club Log or QRZ only confirms a contact of the same mode** (phone, CW or data). One for an SSB contact could mark a CW contact with the same station on the same band confirmed.
- **Editing a contact keeps its seconds.** Saving any edit rounded the time to the minute, which moved the contact, and an online log matching to the second could take it for another.
- **Pressing Enter just after correcting a call no longer logs the previous call's exchange, locator or name.**
- **CW over TCI with a comma in the message** (TU, 5NN) is no longer cut short at the comma.
- **Only one TQSL runs at a time:** an upload from the log no longer overlaps one made as a contact is logged.
- **Importing into a contest with a text exchange** (a temperature, say) keeps the exchanges instead of clearing them.
- **Saving an edit no longer undoes a confirmation or upload that arrived while the edit was open.** A QSL, LoTW or eQSL status you didn't change keeps whatever it became meanwhile.
- **A contact logged while a contest log is being imported** (from WSJT-X, say) no longer lands in the half-imported log. The new log opens once its contacts are in.
- **Hiding the Chat panel no longer disconnects you from the chat.** It stays connected, so you stay online, but quiet: no notifications while it's hidden, and it shows the newest messages when you bring it back.
- **Sharing a log is harder to tie up.** A connection that never finished opening could hold a place among those that haven't yet said who they are, and enough of them kept operators out. Now a connection has 10 seconds in all to open and say hello, and one address can hold at most 4 of those places. The share server also waits a moment after a failed accept instead of looping.
- **Telnet commands from a DX cluster or the Reverse Beacon Network no longer lose a line.** A "do nothing" command (NOP, GA) swallowed the first character of the next line, and a command cut in two between reads leaked into the text; either could lose a spot. A character such as Ü cut in two between reads also comes out whole now, instead of as two `�`.
- **A spot goes out only on a live cluster connection.** After the settings change, one isn't taken until the new connection is up; and one queued just as a connection dropped is no longer sent later, at the next login: the DX cluster tile says it wasn't sent.
- **A contact WSJT-X logs twice at once** (its UDP message and its ADIF broadcast) is logged once, and a contact that can't be logged says why. A WSJT-X receive error that persists no longer spins the CPU, and an occasional one doesn't hold up the next contact.
- **A chat message posted just as you connect no longer shows twice.**
- **The spot box** takes only a plain number for the frequency (not `0x1F` or `1e3`), and no longer moves the cursor to the end when you type a lowercase letter in the call.
- **The callsign in the title bar is no longer cut off.** In a narrow window the title bar squeezed its own box, and the callsign at its end was trimmed or lost. It's always whole now; the log's name beside it is what gives way (shortened, and dropped in a window under 1400 px wide, where it's still shown when you point at the callsign).

## [26.12.15] - 2026-12-05

### Added

- **Double-click a panel's title to fill the side column**, and double-click it again to open it in a window of its own. The other panels are kept, just out of sight. **⤡ Back** (or Esc) returns it to the column without opening a window; a panel that can't open as a window (Rotator, the contest panels) shrinks back instead.
- **Spot a station by typing it.** **Spot…** in the DX cluster tile opens a box for a callsign, a frequency (in kHz, or MHz: 14195 or 14.195) and a comment of up to 30 characters, starting from the call on the entry line and the radio's frequency. It shows the band and the line the cluster will get, and a second click sends it.
- **Spot a station from the log.** Right-click a contact and choose **Spot … on the cluster…**: the first click asks (with the frequency, the mode and, for an older contact, when it was worked), and the second posts it to the DX cluster, with the mode as the comment. Needs the cluster connected and a frequency on the contact.
- **Hide a panel.** Point at a panel in the side column and a small **✕** shows on its top edge, at the right: it hides the panel. The hidden ones are listed at the foot of the column (**＋ DX cluster**, and so on) to bring them back, and **Reset layout** brings back all. Kept on this computer.
- **A mode filter in the DXCC award window.** **Any mode** beside the band filter narrows the country table, the marks and numbers by band, and the Over time chart to one mode in your log (FT8, SSB, RTTY…), within the Mixed, Phone, CW or Data box chosen. The award progress and totals stay by those four boxes.
- **More on the Rotator tile.**
  - The antenna's **beamwidth** is drawn as a wedge on the compass (set it in Rotator…, 0 for just the needle).
  - **Presets**: buttons you name and give a heading, for a direction you often want or where to park.
  - **The sun**: a marker on the compass at its bearing while it's up, and a **☀** button that turns the antenna to it.
  - **↺ and ↻ by the 180° button** make it turn anticlockwise or clockwise. They use the rotator's **travel** (0 to 360° unless you set otherwise, such as 0 to 450° for one that overlaps north), and a turn that would go past either end isn't sent.

### Changed

- **The Rotator tile is tidier.** The typed heading and Stop share a row, ↺ | 180° | ↻ are one joined group, SP and LP are two equal buttons, and the presets and the sun button have a row of their own under the compass.

### Fixed

- **A band button's tooltip no longer says a prefix is "not worked".** With only `SV2` typed, it said "SV2 not worked, Greece confirmed"; it now gives the country alone until a station's call is typed.

## [26.12.14] - 2026-12-05

### Added

- **Look up on QRZ in a log entry.** The edit dialog has a **Look up on QRZ** button that fills the contact's blank name, QTH and grid square from QRZ.com (the locator only, in a contest that has no name or QTH). What's already there is kept, and where QRZ.com differs, it says so. Nothing is saved until you click Save. Needs QRZ.com turned on in Settings; QRZ.com gives the grid and city only to accounts with an XML subscription.
- **A rotator on the network.** With **Controller on a USB or serial port (Hamlib)**, choose **Other…** and enter an address and port, such as `10.43.10.235:10010`, to use a controller on a serial server (a Lantronix XPort, for one). Hamlib opens the connection itself. Most of these take one connection at a time.

### Fixed

- **Turn rotator to a contact in the log no longer crashes the window** with a "500 Internal Error" page: the menu was read after it had closed.
- **The rotator's needle takes the short way round.** A turn across north (350° to 10°) swung the needle nearly all the way round the dial.
- The diagnostics report shows the keyer's settings (a setting named "keyer" was taken for a key and hidden); passwords, keys and tokens are still left out.

## [26.12.13] - 2026-12-05

### Added

- **A diagnostics report to send the developers** when something isn't working: About › Copy diagnostics report (or Save as a file…). It has the version and system, the database and log, the state of every connection (radio, rotator, WSJT-X, DX cluster, RBN and PSK Reporter), the connection log, QSOXchange's recent messages and any crash, and the settings with every password, key and token left out.
- QSOXchange now keeps its messages in `qsoxchange.log`, and a record of any crash in `crash.log`, in its settings folder: a released app has no console to show them.

### Fixed

- **The connection log no longer says RBN or PSK Reporter failed when they're only starting**, as when they're turned on or the DX cluster settings are saved; and it says "working" once, not again each time the number of reports changes.

## [26.12.12] - 2026-12-05

### Added

- **Switch a rotator between short and long path**: Alt+T turns to the call on the entry line by the short path, and pressing it again switches to the long path and back (Shift+Alt+T still goes straight to the long path). The Rotator tile lights up SP or LP for the path it was sent to.
- **A 180° button** on the Rotator tile turns the antenna round from where it's pointing (or going).

## [26.12.11] - 2026-12-05

### Changed

- **Contacts logged while running aren't spotted on the SDR's band display** (Thetis and other TCI software, and FlexRadio) any more: they only piled up on your own frequency. Contacts logged while searching and pouncing still are. Run or S&P is as the keyer bar has it: Run (or Alt+U) at your CQ frequency, and S&P once you tune away from it.

## [26.12.10] - 2026-12-05

### Added

- **Rotator control.** Rotator… (in the title bar) connects to a rotator controller on a serial or USB port through Hamlib's rotctld (now included with the Windows installer), to a rotctld already running, or to PstRotator. A Rotator tile shows where the antenna points on a compass, with SP and LP buttons for the call on the entry line, a box to type a heading, and Stop; click the compass to turn there. Alt+T turns to the call on the entry line (Shift+Alt+T the long path), right-clicking a spot or a contact offers "Turn rotator to…", Alt-click on the map turns there, and the map draws where the beam points.
- **WSJT-X's ADIF broadcast**, by UDP or TCP: the Secondary UDP Server that N1MM and Log4OM use (usually port 2333) can now be listened for as well as, or instead of, the UDP Server.
- **A WSJT-X light** by the clock: green while data is coming in, grey while waiting, red on a problem. Click it for the WSJT-X settings, which now say "Receiving data successfully".
- **Send each contact to the QRZ Logbook, or sign and upload it to LoTW, as it's logged**, as Club Log already could. Both are off until turned on in their settings.
- **Chat notifications**: a message from someone else, when QSOXchange isn't in front, the chat is out of sight or it's in another room, shows as a Windows notification and flashes the taskbar button. It can be turned off in Settings › Chat.
- **Open database… and New database…** in the Log menu. Their windows start in Documents\QSOXchange, and a new one gets a name that isn't taken.
- **Open my database when QSOXchange starts** can now be turned off (About, or the start screen), or on for macOS.

### Fixed

- **QSOXchange no longer shows only a white window when started with WSJT-X turned on.** Listening for WSJT-X at startup crashed it, every time, until the setting was turned off.
- Closing the main window now closes popped-out panels and mission control too: they kept QSOXchange running.
- rigctld and rotctld now always end with QSOXchange on Windows, even if it crashes, so they can't hold the serial port or their files.
- **Uninstalling cleans up properly.** The installer closes a stuck QSOXchange (and any rigctld or rotctld it left running) before installing or uninstalling, so an uninstall no longer stops part way, leaving the app and its Start menu entry behind; afterwards it removes any leftover shortcuts, the Hamlib folder and the window's cache. Your settings go only if you tick "Delete the application data"; your databases and backups are kept.

## [26.12.9] - 2026-12-04

### Security

- **Passwords no longer appear in error messages.** QRZ.com and LoTW take your password in the web address, and a failed connection could show that address (and so the password) in the message and the connection log. Errors from every online service now leave the address out.
- **A content security policy** limits the window to the app's own files and its chat and shared-log connections, as a second line of defence.
- **Sharing a log is harder to guess into.** The passphrase must be at least 8 characters (was 4), a computer that gets it wrong 5 times in 5 minutes is turned away for the rest of that time, and only 32 connections that haven't yet given a passphrase are accepted at once. The connection isn't encrypted, so share only on a network you trust.
- Saving a picture or video refuses a path that isn't a full one, or that leads to a link or anything but an ordinary file.
- The release build's GitHub Actions are pinned to exact versions.

### Changed

- **Year in review**: the card now fits a short window instead of being cut off at the top, the distance on the furthest-contact card shrinks to sit inside its circle, and after the last card it goes back to the first.
- Upgraded to SvelteKit 3 and adapter-static 4, which clears the npm audit findings. The build settings moved from `svelte.config.js` into `vite.config.js`.

## [26.12.8] - 2026-12-03

### Added

- **"New one!"** Log a first contact with a country, or with a country on a new band or mode (Phone, CW, Data), and it's celebrated: a banner (NEW ONE!, NEW BAND!, NEW MODE!) with a burst of sparks, and rings and sparks from the country on the world map. Reaching 100, 150, 200, 250, 275 or 300 countries, or the Honor Roll's 331, gets a bigger show. Click to dismiss. General logs only; just the banner when Windows is set to reduce animations.
- **Your log as a time-lapse**: **▶ Time-lapse** on the DXCC tile replays the whole log on a world map: each contact leaves a glow where the station was, countries light up with their name as they're first worked, arcs fly out from you, and the month, contacts and DXCC count run along the top. Play, pause, jump with the slider, choose 20, 40 or 80 seconds, and **Save video** records it as a WebM to share.
- **Aurora on the map**: the world map's **Aurora** layer shows NOAA SWPC's live OVATION forecast, a green glow where the aurora can be seen, stronger where it's likelier: polar paths through it fade and flutter. Fetched every ten minutes.
- **Your year in review**: **Year in review** on the DXCC tile tells a year on the air in seven animated story cards (contacts, countries and the new ones, the furthest contact, the busiest day and hour, the favourite band and mode, the rarest catch, the year in numbers); they move on by themselves, or click or use the arrow keys, and **Save this card** saves it as a square picture to share.
- **Mission control**: **Mission control** in the title bar opens a dashboard in a window of its own, for a second screen or a projector: the score (or today's contacts and countries), a rate gauge with your last and best hour, contacts by band in the last hour, the latest contacts sliding in, the contest's time to go, and the live world map. **Full screen** (or F11) fills the screen; Esc leaves it.

### Changed

- The light theme is light throughout: the readouts (the DXCC count, the solar figures, the radio and clock in the title bar), the Day and Night switch, the chat and the world map were kept dark like a radio's display, and are now a pale panel with dark figures, following the colour bar as before.
- **A compact entry line, for more log.** Run and S&P, the twelve F-keys (each "F1 CQ" on one line), CQ repeat and the entry buttons (Stop, Wipe, Edit, QRZ, Spot) now share one row; on a narrow window the F-keys fold into two rows of six. Log It is gone, as the Log button does the same. What the keyer is doing (TX, recording, CQ repeat) shows at the end of the check line under the call instead of a line of its own, and the keyboard tips are behind a **?** by Call. The entry panel is about 120 px shorter, some five more rows of log.

### Changed

- **More room for the log.** The menu row is gone: its buttons are in the title bar, with **Log ▾** (new, open, import and export, and a contest's Cabrillo, score sheet and QTCs) and **Share ▾** (join or share a log, or leave one) as drop-downs, and the DXpedition ticker and messages after them. The band buttons go across the top of the entry panel instead of down its side, and each shows what's worked on that band underneath, for Phone, CW and Data: the call being entered worked (amber) or confirmed (green), or faintly its country; the mode you're on is the taller mark. That replaces the separate worked grid, and the row with the Band and Mode lists and Enter time is gone: the band row chooses the band; without radio control, a Mode list and a clock button (to log at a time you type, for a contact made earlier) sit at its end, and with the radio connected and followed neither shows, as the radio gives the mode and the time is now. Point at a band for the details.

## [26.12.7] - 2026-12-03

### Added

- **When bands open**: on the By band tile, a chart of your contacts by band and UTC hour, shaded by how many, so it shows when each band has opened from your station. Filter by continent, mode and month of the year (for the seasons), shade each band by its own busiest hour or by the busiest overall, and point at an hour for its count and top countries; **Show numbers** puts the counts in the cells.
- **Upload from the log**: right-click a contact, or a selection of them, for **Upload to QRZ Logbook**, **Upload to Club Log** and **Upload to LoTW**. The contacts chosen are sent whether or not they're marked as sent already (each service skips ones it has), with the key, token or Station Location in Settings, and marked Q, C or L when they're done. Beside the log's search box, a note shows the upload under way (how many of how many for the QRZ Logbook, which takes them one at a time), then how it went. Not offered in a log joined from another computer, as it uses this computer's settings.
- **A live band spectrum**: the spectrum above the entry line now moves like a receiver's. The noise floor breathes, a faint peak-hold line sinks slowly behind the trace, and a new spot's peak grows out of the floor with a ripple while its callsign types in. Under the trace, a **waterfall** shows each spot's streak from when it was first spotted (in the last 30 minutes) to now, coloured as needed or worked. The radio's frequency glides to a new one and shades its passband (CW round it, data and phone on their sideband). The trace follows the app's colour (the colour bar at the top of the window) unless a fixed colour is picked from its dots. **Sweep** sends a band of light across every seven seconds that makes peaks flare, like a radar scan, for the look only (off to start with); **Waterfall** turns the waterfall off, and **Reset** puts both back. It's still when Windows is set to reduce animations, and isn't drawn while the window is hidden. Zooming no longer needs a mouse wheel: drag across a stretch of the spectrum to zoom into it, or use its **−** and **+** buttons (or the - and + keys, with 0 for the whole band), which suits a trackpad.
- **DXCC on the world map**: the map's **DXCC** layer colours the land by DXCC entity: confirmed (by LoTW or card), worked, or not worked yet, with a count of each, and a dot for entities too small to show (islands, and the UN and ITU). Pick a band under the map to see it for that band; point at a country for its name and how it stands. The entities' land is worked out from Natural Earth's country outlines (public domain) and the country file (`scripts/make_dxccland.py`).
- **Where you're heard**: **Heard chart** on the world map shows the stations hearing you, from the Reverse Beacon Network and PSK Reporter, by beam heading and distance from your station, shaded by signal strength, with the busiest directions. Choose how far back (15 minutes to everything kept), the band and the source; it updates as reports come in.
- **Contest rate graph**: **Rate graph** in Contest info charts your contacts per 10 minutes or per hour through the whole contest, with your best 60 minutes (anywhere, not just on the hour) marked.
- **DXCC over time**: the DXCC award window has an **Over time** view, a line of countries worked and one of countries confirmed, month by month, for the mode chosen, with DXCC's 100 marked. Point at a month for its counts.

## [26.12.6] - 2026-12-03

### Added

- **LoTW and Club Log at a glance**: a LoTW·CL column in general logs. **L** is outlined when the contact is uploaded to LoTW and green with a tick when LoTW has confirmed it; **C** is outlined once it's been sent to Club Log. Click the header to sort by it. Contacts sent to Club Log (as they're logged, or with the whole log) are now marked as sent, also in ADIF exports (`CLUBLOG_QSO_UPLOAD_STATUS`). Club Log's **Fetch from Club Log** (was Fetch confirmations) now reads Club Log's whole list of your contacts and marks every one it holds as sent there (C), and ones it says are uploaded to LoTW (L), as well as LoTW's confirmations, and says how many it marked. A big log takes a few dozen of the 500 requests Club Log allows a day.
- **Uploading to the QRZ Logbook**: Settings › QRZ.com has **Upload new contacts**, which sends the contacts not yet in your QRZ Logbook (500 at a time, as the logbook takes them one by one) and marks them with a **Q** in the LoTW·CL·QRZ column, along with ones it already had. **Fetch from QRZ** (was Fetch confirmations) now reads the whole logbook, marking every contact in it with a Q as well as its confirmations. Sent contacts carry `QRZCOM_QSO_UPLOAD_STATUS` in ADIF exports.
- **DXCC award progress**: **Award progress** on the DXCC countries tile opens every current DXCC entity against your log, in Mixed, Phone, CW and Data: confirmed and worked counts, how many more for DXCC (100), the Honor Roll and #1 Honor Roll, the DXCC Challenge (band-countries, 160 to 6 m) and 5-Band DXCC. A grid shows each country on each band (W worked, ✓ confirmed), with a search, filters for what's not confirmed or not worked (on any band or one), and each band's confirmed count. Confirmed means by LoTW or QSL card, as ARRL counts it; QRZ.com confirmations can be added with a tick.
- **Managing the chat from QSOXchange**: the chat server's operators (`QSOX_CHAT_ADMINS` on the server) get a **Callsigns** button in the chat, with who's waiting, approved and blocked, and Approve, Remove and Block (Remove and Block ask for a second click). It shows a count, and pulses, when someone is waiting, and says so as soon as someone new asks to join.

### Changed

- Club Log's **Test token** no longer fails when Club Log can't say how many requests have been used today (its usage count has been failing on Club Log's side); it checks the token by reading the log instead. **Fetch from Club Log** tries a page again once when Club Log's server has a fault, instead of stopping.
- Right-clicking where QSOXchange has no menu of its own no longer opens the web view's (Back, Refresh, Print), where Refresh would reload the app. Text boxes and selected text keep theirs, for cut, copy and paste.
- Fixed: in the log, the LoTW·CL·QRZ badges of rows scrolled under the column headings showed through them.
- Fixed: the spectrum's summary ("hover the dots, or zoom") ran under its Reset button; it now shortens to fit.
- Fixed: a build could show a blank window, when the page and its code were given different version stamps.
- QSOXchange opens straight to the database and log used last time, instead of the start screen (not on macOS, which asks before an app opens Documents).
- Club Log's **Upload whole log** is now **Upload new contacts**: it sends only the contacts without a C, so a log isn't sent twice. Club Log skips a contact it has only when the time matches to the second, so sending a log again (from another program, say, with times rounded to the minute) made copies there. **Re-send all** still sends everything, after a second click.
- LoTW's **Fetch confirmations** asks only for confirmations since the last fetch for the open log, which is much quicker with a big log. **Fetch all** asks for every one again; importing contacts into a log does that on the next fetch too.
- Faster with big logs: opening one takes about half as long. The log's rows are written straight from its contacts instead of every contact (with the ADIF fields it carries) being copied first, and the contacts' ADIF fields are read on all the computer's cores. The panels share one list of what's been worked instead of each making its own, and a DXpedition spot no longer looks through the whole log. Typing a call no longer redoes the log filter's work for every contact on each key, and start-up asks for everything it needs at once.

## [26.12.5] - 2026-12-03

### Added

- **Settings › Connections**: when the DX cluster, the Reverse Beacon Network, PSK Reporter and the chat connected, dropped or were refused, and why, since QSOXchange started, newest first. **Copy** puts it on the clipboard, for asking for help.

### Changed

- The tiles can be put in any order. In the side panel (DX cluster, DXpeditions, chat, map, conditions, scores, Worked before and the rest), and in the main column (the band spectrum, the entry line and the log), drag a panel by the grip on its top edge, shown on hover; side panel tiles can also be dragged by their titles. A line shows where it will go, and the order is kept for next time. The band spectrum is now a panel of its own, above the entry line to start with. **About › Reset panel layout** puts both columns back in their first order, and the side panel back to its first width.
- The DX cluster is chosen from a list (Settings › DX cluster, and the setup guide): the HRD cluster (WA9PIE) to start with, and **Add my own cluster…** for any other node, which stays in the list, with Remove to take it off.
- A new install has the QSOXchange chat server (`wss://chat.vk2yi.com:23755/ws`) filled in; chat is still off until it's turned on.
- When the DX cluster refuses the login (the callsign is logged in from another program, say), QSOXchange tries again five minutes later instead of giving up until it's restarted, and says so.

## [26.12.4] - 2026-12-02

### Added

- **A setup guide on first launch.** A new install opens a short guide: your station (callsign, grid, name, email and address, which fill in new logs and Cabrillo headers), the online logbooks (QRZ.com, Club Log, LoTW), the DX cluster, the chat, backups and updates, then an offer to set up the radio. Any step can be skipped, or the whole guide; what's filled in is kept, and everything can be changed later in Settings. About has **Run the setup guide…** to go through it again. Existing installs don't see it; settings brought across from OpenVKCL do, filled in from them.

### Changed

- About shows an update's notes as plain text, just what's new.

## [26.12.3] - 2026-12-02

### Added

- **A Cabrillo check.** Cabrillo… checks the log before you save it, and lists what it finds at the top: errors to fix first (no callsign, a category not chosen or not one of the contest's, a mode the contest doesn't have, a callsign that doesn't look like one, no contacts) and warnings worth a look (contacts that won't count or have an exchange problem, contacts out of time order, a serial number sent twice, dupes, no email or name, a multi-operator entry with no operators). Click a contact in the list to edit it. With errors, Save as… becomes Save anyway….

### Changed

- The chat server keeps the rooms' recent messages through a restart or an update, in `history.json` in its data volume (`QSOX_CHAT_SAVE_HISTORY=0` to keep them in memory only), and stops cleanly on `docker stop`.
- The chat server's admin commands can be typed as `qsoxchat list`, `qsoxchat approve VK2ABC` and so on, with its `qsoxchat` script installed on the server; `reset` is now `remove`. Run without a command while the server is already running, it says so and lists the commands.

### Fixed

- The chat no longer gets stuck on "Connecting…" (26.12.2): waiting for approval, it asked the server again at once instead of every 30 seconds, ran into the server's limit of connections a minute, and stopped trying for a while.

## [26.12.2] - 2026-12-02

### Changed

- **Callsigns in the chat are registered.** The first time you join a chat server, it registers your callsign to this computer with a secret key, which QSOXchange keeps in its settings; from then on no one else can chat as you. New callsigns wait for the server's operator to approve them: the chat says it's waiting and asks again every 30 seconds. A callsign registered to someone else is refused with a message saying to ask the operator to remove it. If the key never reaches QSOXchange, the server gives a new one to the same address for 10 minutes, and QSOXchange says so if it can't save the key. The chat server has `list`, `approve`, `remove` and `block` commands (typed as `qsoxchat approve VK2ABC` once its `qsoxchat` script is installed), and keeps the registrations in a volume.
- A chat room with messages you haven't seen pulses until you open it, and its button says how many.
- The chat server can email its operator (through Gmail or any SMTP account) when a new callsign is waiting for approval, at most 20 an hour.
- The chat only connects to an encrypted (`wss://`) server; a plain `ws://` address is refused with a message saying so, except one on this computer, for trying a server out.
- The chat server (`chat-server/`) limits each address to 5 connections at once and 10 a minute, and 8 messages in 10 seconds over all its connections; drops a connection not heard from in 75 seconds; removes invisible formatting characters (direction overrides, zero-width spaces) from messages; and logs connections, refusals and slow-downs (never what's said). Its README has a locked-down `docker run` and turns off Caddy's HTTP/3.

## [26.12.1] - 2026-12-02

### Added

- **A CW keyer.** In CW the F-keys send typed messages as Morse, with N1MM's macros: `*` your call, `!` the call on the entry line, `#` the serial number and `{EXCH}` the exchange sent (599 goes out as 5NN). They're sent by the radio's own keyer, through Hamlib, FLRig (1.4 or later, with its CW keyer set up), TCI or a FlexRadio (CWX), or by a K1EL WinKeyer on a serial port. Run and S&P sets, F1 as CQ with CQ repeat, Esc to stop and the right-click to the settings all work as for voice. PgUp and PgDn change the speed by 2 wpm, and the speed shows beside CQ repeat. The messages are set under Keyer…, on its CW tab, with ▶ Send to try one.
- **WSJT-X and JTDX.** A contact logged in WSJT-X (or JTDX) is logged in the open log here too, with its time, band, mode, reports, grid square and any contest exchange; one already in the log (same station, band and mode within two minutes) is skipped, and one the log doesn't take (a contest log on another band) is reported rather than logged. Turn it on under Settings › WSJT-X, which also says whether WSJT-X is running. A multicast address (such as 224.0.0.1) lets JTAlert or GridTracker listen too.
- **Backups.** The database is copied whole into a Backups folder beside it (or a folder you choose) when it's opened, every hour while it's open and when QSOXchange closes, each time only if it has changed; the newest 20 are kept. Settings › Backups has Back up now, how many to keep and where, and the newest backup's time.
- **Updates.** QSOXchange looks for a new version a few seconds after starting (this can be turned off in About), and an Update button appears in the toolbar when there is one: it downloads, installs and restarts. About also has Check for updates.

- **LoTW.** Settings › LoTW uploads the open log's contacts not yet sent, signed by TQSL with your certificate and Station Location (contacts LoTW already has are skipped), and marks them sent. Fetch confirmations logs in to LoTW and marks the contacts it has confirmed; nothing is added to the log.
- The DXpeditions spotted in the last half hour take turns in the toolbar's notice, a few seconds each, with the frequency, band and time of the latest spot; ones to a country or on a band not yet in the log come first, in the accent colour, and a newly needed one is shown at once. Click one to work it. Other messages still show first, for a few seconds.

### Changed

- The Voice keyer… button is now Keyer…, with Voice and CW tabs.
- The main window has no frame: the header is its title bar (drag it to move the window, double-click it to maximise), with the version beside the name and minimise, maximise and close at the right.
- The band spectrum starts taller (120 px rather than 60). A height you've set is kept.

## [26.11.20] - 2026-12-02

### Added

- A computer joined to a shared log now rejoins by itself if the connection drops, trying again after 1, 2, 4, 8 and then every 10 seconds, and loads the log again when it is back. The nav bar says it is rejoining, and a contact entered meanwhile is refused rather than going into the wrong log. It gives up only if the host stops sharing or the passphrase no longer works. A joined computer says it is there every 10 seconds, so a dead connection is noticed within 30 seconds, and the host lets go of a computer that is silent for 45.
- A World map tile, which pops out into a window of its own and fills it. Each cluster spot is drawn as an arc, by default from the DX station to your station (or, with the Spotter switch, from the spotter's country to the DX), coloured by band, and each contact you log as a white arc from your station to theirs, with the callsign. Stations spotted in the last half hour stay as dots, and a key under the map lists the bands in use: click one to show only that band. In a general log, countries you haven't worked are marked in gold. Between new spots, Ambient flies recent ones again so the map keeps moving, and Replay flies the last half hour. The dark half of the world is dimmed with the gray line, from the real time. Hover a dot for the call, country, frequency and band, and click a spot to tune to it. Spots, QSOs, Night and Ambient can each be switched off. Places are the middle of each country from the country file, so arcs end at the country, not the station. The ▦ button cycles three maps: World (flat), Beam (centred on you, so straight lines are the beam heading, with rings at 5000, 10000 and 15000 km) and Globe (turn it by dragging). Drag to move the map, use the + and − buttons or Ctrl or Cmd and the wheel to zoom (the wheel alone in the popped-out window), ⌖ centres on your station, and a double-click resets the view. The call you are typing gets a dashed path from your station with its beam heading and distance, short and long path (also in a popped-out map). Heard marks a ring for each station that heard your call in the last half hour and draws an arc from you when a new one arrives, from the DX cluster's spots of your call and, if you turn them on in Settings, DX cluster, the Reverse Beacon Network (skimmers hearing your CW and RTTY, a live connection) and PSK Reporter (stations hearing your FT8, FT4 and other digital signals, asked every five minutes, placed by their grid squares). Log shows every contact in the log as a dot in its band's colour, at its grid square when it has one and otherwise the middle of its country. Hovering a station shows its beam heading and distance from you. A time slider under the map goes back up to six hours (as far as the spots go): drag it, or press play to watch spots, reports, your contacts and the day and night line go by at 30, 120 or 600 times real speed. The coastlines are finer (Natural Earth 1:50m), which shows when zoomed in.
- A popped-out panel has a Pop back in button along its top, which closes the window and puts the panel back in the main window.
- A Reset button on the spectrum puts it back to its factory view: amber trace, the usual height and the whole band.
- A ↻ button on the spectrum and on the DX cluster tile asks the cluster for its recent spots again (`sh/dx`), so the list and spectrum catch up when they look stale.
- Right-clicking an F-key on the voice keyer opens the voice keyer settings.
- An Op column in the log shows who made each contact, while the log is shared or you are joined to one. The host's own contacts show the host's callsign.
- The world map's ⤓ button saves it as a PNG, with a title, the time and the key to the band colours.

### Changed

- The log table loses its # column. The general log's columns are now UTC, Call, Freq, Mode, Sent, Rcvd, Prefix, Country and Name (then Comment, if shown), with the band shown when a contact has no frequency.
- The DX cluster's spots are kept for six hours, up to 8000, instead of two hours and 5000, for the map's time slider.
- The Voice keyer tick box is gone: the voice keyer is always on, and the Voice keyer… button is always there.

### Fixed

- The SPOTTED alert for your own callsign now uses the station callsign from Settings when the open log has none of its own.

## [26.11.19] - 2026-12-01

### Added

- **Multi-operator logging over a network.** One computer keeps the log and **shares** it (Share log…, with a
  passphrase); others **join** it (Join shared log…, with the host's address, the passphrase and their own callsign) and
  log into the same log together. The host scores and checks dupes and gives out the serial numbers, so they can't clash,
  and every computer sees the others' contacts as they're made. Contacts carry the operator's callsign. Each computer keeps its
  own radio, voice keyer and DX cluster. The connection isn't encrypted: use it on a trusted network or a VPN. A joined
  computer can't make or open logs, import, export or make the Cabrillo; the host does. See `docs/multi-station-logging.md`.

## [26.11.18] - 2026-12-01

### Added

- **YUDX (International YUDX HF Contest)**, for stations outside Serbia and for YU and YT stations (it
  tells which you are from your callsign): RST and a serial number from you,
  and a county (like SBB) from YU and YT stations. 10 points for a YU or YT station, 1 for your own country,
  2 for another country on your continent, 4 for another continent. Multipliers are each DXCC country and
  each Serbian county, once per band whatever the mode; the same station can be worked once per band and mode.
  Written from the published rules and checked only against worked examples. The county list is a best effort,
  and an unknown county still counts and is flagged; whether Serbia also counts as a country multiplier is
  taken as no, which hasn't been checked against a real log.
  A YU or YT station sends its own county, set in the log setup, and scores 1 point for another YU or
  YT station, 2 for another country in Europe and 4 for another continent, with the DXCC countries only,
  once per band, as multipliers.

## [26.11.17] - 2026-12-01

### Added

- **Snd buttons in the QTC window mark each line as sent**: **Snd Hdr** and **Snd 1 to Snd 10** grey a
  line out, so you can see where you are in the series (press one again to send it again, **Clear**
  starts over). With **Use voice** on they also say the line.
- **A Series column in the log** for contests with QTCs: `QSO`, or `SQTC` and its series such as 39/2.
  A QTC row shows the time, call and serial it reports in the Sent and Rcvd columns, as in N1MM+, and
  isn't opened in the contact editor.
- **Select several contacts in the log**: Ctrl or Cmd click adds or removes one, Shift click selects a run,
  Shift with the arrow keys extends it, and Ctrl or Cmd and A selects them all. With several selected, a
  **Delete** button (or the Delete key, or the right-click menu) removes them all after one more click, and
  Escape or **Clear** drops the selection. Deleted contacts stay in the database file, as before.

## [26.11.16] - 2026-12-01

### Added

- **WAE DX Contest (SSB and CW)**, for stations outside Europe. Exchange: RST and a serial number.
  1 point for each contact and 1 for each QTC; the multiplier is each WAE country (Sicily, Shetland,
  African Italy and the rest of the WAE list as well as the DXCC countries of Europe) once on each band,
  worth 4 on 80 m, 3 on 40 m and 2 on 20, 15 and 10 m, with the total of those values as the
  multiplier. Two of three real N1MM+ SSB logs score exactly the same as N1MM+ (34,968 and 75,168); in
  the third, N1MM+'s own multiplier marks look inconsistent. The ADIF of the 2026 log gives every contact the same
  points and multiplier as N1MM+.
- **QTCs**: for WAE a **QTC…** button (or **Ctrl+Z**, as in N1MM+) opens a window to send QTCs to a
  European station: it lists the contacts not yet reported (not with that station), up to ten at a time and
  ten in all to each station, and a box takes the number of QTCs to send (the oldest contacts are taken). It
  shows the series (1/10) and what to read out (time, call and serial number), and logs them as rows of
  their own. An option, **Use voice**, speaks each QTC over the radio: the computer's own speech (`say` on a
  Mac, Windows speech, or espeak on Linux) says the time and serial in digits and the call in the phonetic
  alphabet, and it's played through the voice keyer's output and key. It's off unless you turn it on.
  QTCs score a point each, show in the score as QTCs, and are in the Cabrillo file as QTC lines, not in the
  ADIF. The QTC line layout hasn't been checked against the DARC specification.
- Importing an N1MM+ database brings in WAE QTCs as well (N1MM+'s ADIF export leaves them out).
- A contest file can weight a multiplier by band (`band_value`) and give points for QTCs (`qtc_points`).

## [26.11.15] - 2026-11-30

### Changed

- The contest list in New log is grouped by where the contests come from: General logging and
  the generic contest first, then Worldwide (CQ WW, CQ WPX, CQ 160, IARU HF, CWT), Australia &
  Oceania, North America, Asia and Europe. A contest file can set its own `region`.

## [26.11.14] - 2026-11-30

### Fixed

- Importing an N1MM+ database now includes contacts that N1MM+ hasn't yet written into the main file
  (they sit in a "-wal" file beside it, and are all there is of a log that's open in N1MM+ right now).
- Importing an older N1MM+ database whose frequencies are in kilohertz (as in 2020 databases)
  no longer drops every contact: the unit is worked out from the band. The IOTA setup
  ("# OC001") is read from the database too.
- The RSGB IOTA Cabrillo file now has N1MM's layout: a four-digit serial, then the IOTA reference or
  six dashes (`599 0001 OC-001 N2GC 599 0026 ------`), line for line as N1MM+ writes it.

## [26.11.13] - 2026-11-30

### Added

- **RSGB IOTA Contest**: RST, a serial number and, from an island station, its IOTA reference
  (OC-001, typed with or without the hyphen). Set the log's IOTA reference to yours if you're on
  an island and leave it empty if you're not. An island station scores 5 for a world station or
  one on its own reference and 15 for a different reference; a world station scores 2 for a world
  station and 15 for any island station. The multiplier is each IOTA reference, once on each
  band and mode. Written from the rules and checked only against worked examples, not yet
  against a real N1MM log.

## [26.11.12] - 2026-11-30

### Added

- **JIDX (CW and SSB)**: Japanese stations and DX stations work only each other. RST and
  a number: a Japanese station's prefecture (01 to 50, the JD1 islands being 48 to 50) and
  everyone else's CQ zone. 4 points on 160 m, 2 on 80 and 10 m, 1 on 40, 20 and 15 m. A DX
  station's multiplier is each prefecture per band. A real N1MM export of 191 SSB contacts
  scores 8,272, the same as N1MM. Scoring from a Japanese station isn't checked.
- **All Asian DX (CW and Phone)**: RST and your age. Only contacts with Asian stations score
  (160 m 3 points, 80 and 10 m 2, others 1) and the multiplier is each Asian callsign prefix
  per band; other contacts count for no points. A real N1MM export of 443 Phone contacts
  scores 139,461, the same as N1MM. Scoring from an Asian station isn't checked.
- Importing from N1MM+ reads these exchanges too (the JIDX prefecture, the All Asian age).
- **IARU HF World Championship**: RST and your ITU zone (or, for a headquarters station, its
  society's abbreviation). 1 point for your own zone or a headquarters station, 3 for another
  zone on your continent, 5 for another continent; multipliers are each ITU zone and each
  headquarters station, once per band. A real N1MM export scores the same as N1MM (120 points
  and 3 zones in the example log).
- **CQ 160 (CW and SSB)**: RST and a state, province or CQ zone; 2, 5 and 10 points by
  country and continent; multipliers are US states, Canadian provinces and DX countries, once
  for the contest. From the published rules, not yet checked against a real log.
- **ARRL 10 Meter**: W, VE and Mexican stations send a state, province or Mexican state and
  everyone else a serial number; 2 points on phone, 4 on CW; multipliers (counted on each
  mode) are states, provinces, Mexican states and DX countries, with W, VE, XE, Hawaii and
  Alaska counted only as states. Two DX stations can't work each other. From the published
  rules, not yet checked against a real log.
- **ARRL Field Day**: class and section, typed as `3A CT`; 1 point for phone and 2 for CW or
  digital, times the power multiplier (5 for QRP, 2 for 100 W or less). Bonus points are not
  included. Not yet checked against a real log.
- **CWops CWT**: name and number, typed as `BOB 1234`; 1 point a contact, times the number of
  different callsigns worked. Not yet checked against a real log.

## [26.11.11] - 2026-11-30

### Changed

- Popped-out panels are told what changed when you log, edit or delete a contact, instead of
  fetching the whole log again each time, so they keep up on a long contest log.

## [26.11.10] - 2026-11-30

### Changed

- Opening, creating, importing and exporting logs, saving settings and editing contacts
  now run off the window's main thread, so the window no longer freezes while a big log
  loads or an import runs.
- A fault in one action no longer leaves later actions failing until QSOXchange is
  restarted: the locks that guard the log, settings and radio recover from it.
- Call suggestions as you type no longer copy every callsign in the log each time.
- Settings are saved whole or not at all, so a crash while saving can't leave a damaged
  file, and only you can read the file (it holds your QRZ.com password and Club Log
  token). A settings file that can't be read is kept as `settings.json.bad` instead of being
  written over.
- The chat server refuses new connections past a limit (500, or `QSOX_CHAT_MAX_CONNECTIONS`),
  so a flood can't use up a small server, and its locks recover from a fault too. Update the
  server to get this.

## [26.11.9] - 2026-11-30

### Added

- **Import an N1MM+ database.** Import log file… now takes an N1MM+ database (`.s3db`) as
  well as an ADIF file: a new log is made for each contest in it that QSOXchange has,
  with the callsign and CQ zone from the database, and the contacts added. The database
  is read from a copy and left as it was. Contests QSOXchange doesn't have are listed as
  skipped.
- **Search in the Open log window**: type to narrow the list by name, contest, callsign,
  date or number of contacts; the arrow keys and Enter work on what's shown, and
  Escape clears the search.

## [26.11.8] - 2026-11-30

### Added

- An **accent colour slider** in the title bar: drag to change the colour of the
  interface from amber to any colour, double-click to go back to amber. It's kept
  between runs and followed by pop-out windows.
- In the Conditions tile, the band you're on now **glows** and gently pulses.

### Changed

- Logging, editing or deleting a contact in a contest no longer sends the whole log back
  to the screen: only the contact and any contacts whose dupe, multiplier or "work again"
  status changed come back, with the new score. A long contest log stays quick to the end.

## [26.11.7] - 2026-11-29

### Added

- **CQ WPX (CW and SSB)**: RST and a serial number; 3 points to another continent and
  1 on your own on 10 to 20 m, doubled on 40 to 160 m, 1 for your own country on any
  band (2, or 4 on the low bands, for another country within North America); each
  callsign prefix counts once for the whole contest. A real N1MM export of 1,297 SSB
  contacts scores 2,442,068, the same as N1MM.
- **Import log file** now takes an ADIF file from N1MM+ (or another contest logger):
  it makes a new log for the contest named in the file, with your callsign and the
  contest start, and adds the contacts, including the CQ WW zone, Sweepstakes
  precedence, check and section, and ARRL DX state that N1MM writes. A real CQ WW SSB
  export and an Oceania DX export import to the same contact counts as N1MM shows.
  A file for a contest QSOXchange doesn't have is refused, and **Import ADIF**
  still adds contacts to a log you've made yourself.

## [26.11.6] - 2026-11-29

### Added

- **CQ WW DX (CW and SSB), ARRL DX (CW and SSB) and ARRL Sweepstakes (CW and
  Phone)**, with scoring, dupe checking, exchange checking and Cabrillo and ADIF export.
  - CQ WW: RST and CQ zone; 3 points to another continent, 1 on your continent
    (2 within North America), 0 in your own country; CQ zones and countries each
    count once per band.
  - ARRL DX: W/VE stations work only DX and DX works only W/VE (Alaska and Hawaii are
    DX); W/VE send a state or province and DX sends power; 3 points a contact; W/VE
    count countries per band and DX count states, DC and provinces per band.
  - Sweepstakes: serial, precedence, check and section, typed as `A 72 CT`; 2 points
    a contact; the 83 sections count once each; one contact per station whatever
    the band; QRP doubles the score.
  - These need the country file (Settings, Lookups); contacts say so until it's loaded.
- **Oceania DX Contest (CW and SSB)**: Oceania stations work everyone and everyone else
  works Oceania only; 3 points outside Oceania, 1 for another Oceania country, 0 for
  your own; the multiplier is the CQ zone of the other station once per band. A real
  N1MM export of 338 SSB contacts scores 25,245, the same as N1MM.
- Contest files can now have several multipliers, points by country or continent
  (`kind = "region"`), multipliers by country, CQ zone, state or section, and an
  exchange of fixed shape (`number_rules`).

### Fixed

- Calls with a portable suffix and a number, like JA3WNJ/P1, are now placed in their
  country instead of none.
- Contests without RST in the exchange no longer show report fields or a report in
  the sent exchange.

## [26.11.5] - 2026-11-29

### Added
- A settings cog on the DX cluster tile opens Settings on the DX cluster tab.
- DX cluster spot filters: choose which bands (including a Microwave group, or HF bands only) and which modes (CW, Phone, Digital) to show. Filtered spots are hidden from the cluster tile, the band spectrum and the DXpedition alerts. Your own callsign is always shown.
- **Look up a station**: right-click a station in the DX cluster list, or its label
  on the band spectrum, and choose **Look up**. A card shows what QRZ.com has on
  it (name, QTH, grid and position), fetched through your QRZ.com login in Settings
  without opening the website, and the **distance and beam headings from your own
  grid locator**, short path and long path, in kilometres and miles. A free QRZ.com
  account gives only a name and country, so the position then falls back to the
  middle of the country, and the card says so. The menu also has **Work**, as a
  click does.

### Changed

- Being spotted is now shown inside the DX cluster tile: your spot appears as a red
  row that flashes for five minutes (and in the contest Info tile). The full-width
  banner, the sound and the dock-icon bounce are gone.
- The run frequency, which decides when tuning switches the keyer between Run and
  S&P, is now set only by the Run button or Alt+U. F1 (CQ) still switches to Run
  but no longer moves it, so sending CQ while pouncing can't change what Run means.

## [26.11.4] - 2026-11-29

### Fixed

- A DX cluster connection that's dropped because another program logged in with
  the same callsign now says so: "Another program logged in as VK2YI on this
  cluster and replaced this connection", with what to do (log in as VK2YI-1 under
  Settings → DX cluster). It used to show only "closed the connection". QSOXchange
  also stops reconnecting in that case, rather than knocking the other program off
  in turn every 20 seconds, and when a cluster hangs up for any other reason the
  error now includes the last thing it said.

## [26.11.3] - 2026-11-29

### Added

- **Contest info** tile at the top of the side column in contest logs, after
  N1MM's Info window: the score at a glance; rate (an hour's worth at the last 10
  minutes' pace, the last hour, and the last 100 contacts), time since the last
  contact, and a chart of contacts per hour; on and off time (a gap of 30 minutes
  or more between contacts is a break), with the longest break, any break going on
  now, and time elapsed and left; **gray line** at your station, worked out from
  your grid square, and at the country of the call being entered, flagging when
  either is within 45 minutes of sunrise or sunset and when both are; contacts by
  band; and when you were last spotted. It can be popped out.
- **A loud alert when your own callsign is spotted** on the DX cluster: a large
  flashing red banner across the window with who spotted you, where and when, how
  many times in the last 10 minutes, and a button to go to that frequency; a
  three-note sound; and the dock icon bounces if QSOXchange is in the background.
  A portable suffix still counts (VK2YI/P), the cluster's backlog on connecting
  doesn't, and it can be switched off, or made silent, under Settings → DX
  cluster, where there's a Test the alert button.
- **One database for all your logs**, as N1MM does. Each operator has a single
  `.qsodb` file (by default `Documents/QSOXchange/QSOXchange.qsodb`) holding every
  log: everyday logging and each contest get a log of their own in it. Starting
  QSOXchange asks you to open your database (or make it, the first time), then to
  choose a log from a list showing each log's name, type, station, number of
  contacts and when it was last used. Logs can be renamed and deleted there
  (deleted ones, like deleted contacts, stay in the file). New logs are given a
  name and made in the database, with no save dialog.
- **Import log file…** adds a single-log `.qsox` file, or an OpenVKCL `.ovkcl`
  log, to the database as a new log, deleted contacts included. The file is read
  from a copy and left exactly as it was. The log you had open last is offered
  for import the first time. Double-clicking a `.qsox` or `.ovkcl` file imports it;
  double-clicking a `.qsodb` opens that database.
- Arriving in a signal report field puts the mode's usual report there (59 on
  phone, 599 on CW and RTTY), selected so typing replaces it. A report you
  haven't changed follows the mode; modes with dB reports (FT8) stay empty.
- In the log table, click a contact to select it: the arrow keys move one
  contact at a time (Page Up and Down, Home and End too), Enter edits it, and
  Delete removes it after asking once more.

### Changed

- **Club Log now uses its REST API, with your own token.** On clublog.org, under
  Settings, API, create a token (it starts `cl_`) and paste it in Settings → Club
  Log: that is all it needs. The application API key and the Club Log password
  that earlier versions asked for aren't used any more, and a password saved by an
  older version is dropped the next time settings are saved. Each contact is sent
  as it's logged, the whole log can be uploaded (Club Log skips contacts it
  already has and reports how many were new), and Fetch confirmations marks the
  contacts Club Log has matched with LoTW. A **Test token** button checks the
  token and that your callsign is on its account, and if Club Log refuses the
  token, real-time sending stops until it's fixed, rather than repeating requests
  Club Log would count against you.
- Opening a log, creating one and converting an OpenVKCL log no longer go through
  file dialogs; they work on the database. The file types are `.qsodb` for your
  database and `.qsox` for single log files, now only imported.

## [26.11.2] - 2026-11-29

### Added

- **Conditions** panel: HamQSL's solar flux, sunspots, A and K indices and a
  good, fair or poor forecast for 80m to 10m, by day or night (it starts on
  whichever it is at your station). Click a band to go there: over TCI the radio
  tunes to where you last operated on it. Refreshes every three hours, works
  offline from its last copy, and can be popped out.
- **Entry area like a contest logger**: a band strip down the left with the
  current band circled and one click to change band; Run and S&P above the
  F-keys; and a row of buttons for Stop, Wipe, Log It, Edit (the latest
  contact), QRZ and **Spot It**, which sends the station and the radio's
  frequency to the DX cluster after a second click.
- The spectrum zooms with the mouse wheel (around the pointer), moves along the
  band when you drag it or scroll sideways, and a double-click shows the whole
  band. The spot you clicked is highlighted, with a clear button that does what
  Esc does.

### Changed

- The log table draws only the rows on screen, so a log of 20,000 contacts
  scrolls in tens of milliseconds. Show all and Show more are gone: the whole
  log is there to scroll.
- The entry row runs Call, RST sent, RST rcvd, Name, Comment and the Log button
  with the button right beside Comment, however wide the window.
- Spot labels on the spectrum sit just above their own peaks, and the strip
  follows the light theme.
- The last log is offered on the start screen as **Reopen** instead of opening
  as the app starts, so macOS asks for the Documents folder when you choose to,
  and its prompt now says why.
- A spot click sends the tune to the radio first, and the per-call check, tuning
  and partial-call lookup no longer run on the window's main thread.

## [26.11.1] - 2026-11-28

QSOXchange's first release under its own name. Versions are now YY.MM.N: the
year, the month, and the release number within that month (26.11.1 is the first
release of November 2026).

### Added

- **Band spectrum**: in general logs, a strip across the top of the entry panel
  shows the current band's DX cluster spots from the last 30 minutes at their
  frequencies, glowing by whether the country (amber) or band (yellow) is
  needed, with DXpeditions ringed and the radio's frequency marked. It follows
  the band. Clicking a spot fills in the call and sets the mode from the spot
  (its comment, the FT8/FT4 frequencies, or the band plan); over TCI the radio
  is switched to that mode and tuned to it. Click CW, Digital or Phone on the
  band-plan bar to zoom in; drag its bottom edge to make it taller; pick the
  trace colour (amber, green, cyan, blue or white).
- **DXpeditions**: NG3K's Announced DX Operations list is downloaded and kept up
  to date. A DXpeditions panel lists who's on the air now and who starts in the
  next 30 days, marks countries still needed, and works a recently spotted one
  with a click. Cluster spots of a DXpedition are marked DXP and always shown,
  and one to a needed country or band is announced in the toolbar.
- **Confirmations**: DXCC confirmed counts include contacts confirmed on QRZ
  Logbook as well as by LoTW or card. Confirmations are fetched from QRZ
  Logbook (with its API key), from Club Log, or from an ADIF file such as
  LoTW's `lotwreport.adi`, and matched to contacts by call, band and time;
  nothing is added to the log.
- **Club Log**: each contact can be sent as it's logged, or the whole log at
  once. This needs an API key issued to QSOXchange by Club Log.
- **Chat** with other QSOXchange stations, in General, DX, HF and VHF/UHF
  rooms, through a small server you host (`chat-server/`). Turn it on, with
  the server's address, under **Settings → Chat**.
- **Pop-out panels**: DXCC countries, By band, DX cluster, DXpeditions and Chat
  can each be opened in a window of their own, for a second screen. Closing
  it puts the panel back.
- The side column can be made wider by dragging its edge, and every log table
  column can be resized by dragging its header's edge (double-click resets).
- While a callsign is being typed, the log shows only contacts with it.
- The window reopens at the size and place it was closed at.

### Changed

- **Settings** replaces the Setup and Lookups buttons, with a tab for each part:
  log setup, QRZ.com, Club Log, confirmations, DX cluster, chat, country file,
  Super Check Partial and contest code lists.
- The compact band and mode grid sits at the end of the band and mode row, so
  the entry fields run Call, RST sent, RST rcvd, Name, Comment, Log.
- The voice keyer is on unless it's been turned off.

### Added

- `.qsox` logs are registered with the system: double-clicking one opens it in
  QSOXchange, which shows them with its icon. On Windows and Linux, a second
  log double-clicked while QSOXchange is open goes to the running app rather
  than starting another copy. The Linux `.deb` and `.rpm` packages install a
  MIME type for `.qsox` files.

### Changed

- **A new look**: a radio-console theme with warm charcoal panels and an amber
  accent, the frequency and clock in recessed LCD-style readouts with a
  connection LED, console-style buttons, and the QSOXchange mark in the
  header, start screen, About box and app icon. The light theme follows the
  same style. The layout is unchanged.
- **Renamed QSOXchange**, forked from OpenVKCL. Logs are `.qsox` files.
  OpenVKCL's `.ovkcl` logs aren't opened directly: choosing one with **Open
  log** saves a `.qsox` copy and opens it, leaving the original untouched, and the
  start screen offers it for the last log OpenVKCL had open. On first run,
  OpenVKCL's settings, country file, MASTER.SCP, voice keyer recordings and
  custom contests are copied into QSOXchange's own settings folder, leaving
  OpenVKCL's untouched.
  The program now introduces itself to radios and services (FlexRadio, TCI,
  QRZ.com, ADIF and Cabrillo files) as QSOXchange.

### Added

- **WIA VK Shires** contest: RS(T) plus shire code (VK) or CQ zone (DX), 4-hour
  repeat slots on each band and mode, and shires and zones as multipliers on
  each band and mode. Shire codes are checked against the WIA's `Shire.db3`,
  which downloads at first startup and can be updated or imported under
  **Settings** like the other lookup files. The entry line and setup dialog
  show which shire a code is, warn about unlisted codes, and list matching
  shires as you type part of a code or a place name. Rovers change shire with
  **Moved…** on the entry line, and count multipliers again in each shire.
- Contest definitions can name a `number_list` file of valid codes, which lets
  the number field take letters as well as digits.

### Changed

- The F-key controls and **Voice keyer…** appear only while **Voice keyer** in
  the toolbar is ticked.
- In a contest, Space and Tab stop on RST sent before RST received.
- Phone, CW and RTTY reports can be 59 or 599.
- A generic contest: name, length, bands and one exchange (none, serial, locator
  or text). RST is optional. No dupes and no score; the contact count is kept.
- Faster with long general logs. Editing or deleting a contact sends only the
  rows that changed rather than the whole log (about 6 MB for a 20,000-contact
  logbook), and the log table redraws only those rows. Contacts imported
  before the country file was downloaded get their DXCC numbers stored the
  next time the log opens, so checking a call no longer looks up every
  contact's country again. Contest logs are scored once per keystroke instead
  of twice.

## [0.6.0] - 2026-11-23

### Fixed

- Black window on older macOS (Big Sur / Monterey): the frontend was built for
  Safari 16.4+ while the system WKWebView is Safari 14–15, so the script never
  parsed. Release builds now target ES2020 / Safari 14 (Chrome 105 on Windows),
  and the macOS minimum is Big Sur (11.0).

### Added

- **General logging (DX)**, a log type for everyday operating and DX
  chasing, offered first in **New log**. There's no contest period, scoring
  or dupes, and it covers every band from 2190m up with ADIF modes (SSB, CW,
  FT8, FT4, RTTY, …). Each contact can have a name, comment and QSL card,
  LoTW and eQSL status.
- DXCC countries in general logs. As a call is typed, the entry line shows
  the station's country, continent and CQ/ITU zones, and whether it's a new
  country, or new on this band or mode. A band-by-mode grid shows where the
  station and its country have been worked and confirmed. The side panel
  counts countries worked and confirmed, by band and by phone/CW/data.
- From/To dates above a general log's table, which narrow the log and the
  country counts, e.g. to contacts since 1 January 2026.
- **Import ADIF…** for any log. Contacts already in the log are skipped, and
  a contest log only takes contacts from the contest period on its bands and
  modes. Imports and **Export ADIF…** can be limited to a date range, and
  ADIF fields the log has no column for are kept and written back out.
- The cty.csv country file, under **Lookups…**. It and MASTER.SCP download
  in the background at startup when missing or more than a week old.
- WIA contests that restart serial numbers at 001 on each band tick
  "Separate serial numbers on each band" when that category is chosen.
  The VHF-UHF Field Day does this for any multi-operator entry, including
  multi-single. John Moyle does it for multi-two and multi-multi, and
  Trans-Tasman for multi-multi. Single-operator and multi-single entries
  keep one series across all bands. Changing back to those categories
  clears the tick. The box can still be changed by hand until the category
  changes again, and opening an existing log leaves its saved choice alone.
- **FlexRadio** under **Radio…**, for 6000, 8000 and Aurora series radios,
  straight over the network with the SmartSDR API: no SmartSDR CAT or DAX,
  so it works on macOS and Linux as well as Windows. The entry line follows
  the transmit slice's band, mode and frequency, logged contacts can be
  marked as spots on the panadapter, and **Find radios** fills in the
  radio's address. On a Mac, allow OpenVKCL under System Settings → Privacy
  & Security → Local Network the first time.
- A voice keyer on F1–F12 for phone, as in N1MM: Run and S&P sets of .wav
  messages, played to a chosen sound output with PTT through the radio
  connection (FlexRadio, TCI, Hamlib, rigctld or FLRig) or the radio's VOX.
  F1 is CQ; Alt+R repeats it after a pause set with Ctrl+R until a call is
  typed or Esc is pressed. Ctrl+Shift+F-key records a message from the
  microphone, Shift+F-key plays the other set's key, and Alt+U switches sets.
  Devices and messages are under **Voice keyer…**.
- A warning when a contact's time is more than a minute ahead of the clock,
  on the entry line when **Enter time** is ticked and when editing a contact.
- A DX cluster tile under **By band** in general logs. It only shows spots
  of DXCC countries not yet in the log, or optionally countries new on the
  spotted band, from a chosen time frame of 10 minutes to 2 hours. Clicking
  a spot fills in the call, band and mode. It connects to the WA9PIE network
  (hrd.wa9pie.net:8000) with your callsign by default; the cluster, port and
  login callsign are under **Lookups…**.

### Changed

- Opening a contest log adds the general logging columns without changing
  its version, so older versions of OpenVKCL can still open it.
- RST sent is shown before RST received. In a contest, Space moves from the
  call to RST received, then the serial, number and locator. In a general
  log it moves through call, RST sent, RST received, name and comment.
- The header clock, contest timer and re-work countdowns keep their own
  timers, so the rest of the window is not redrawn every second.

### Contributors

Thanks to everyone who contributed to this release:

- [@ezypezy22](https://github.com/ezypezy22) — general (DX) logging and ADIF import,
  FlexRadio, DX cluster, log search/sort/countdowns, right-click edit/delete,
  long-log performance, and log schema compatibility
- [@hilaryb](https://github.com/hilaryb) — light/dark header toggle, and local
  time zone only when a contest scores by local time
- [@zl2brg](https://github.com/zl2brg) — releases, contest definitions, and
  macOS Big Sur / build fixes

