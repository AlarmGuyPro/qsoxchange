# Automated tests of the real app

These tests drive the real QSOXchange (a debug build) the way a person does: they start it from its opening page,
click the same buttons, type into the same boxes, and read what's on the screen. They use
[tauri-driver](https://v2.tauri.app/develop/tests/webdriver/) with WebKitWebDriver, which runs on Linux. They run
on Linux, and on GitHub when started by hand: Actions › End-to-end tests › Run workflow
(`.github/workflows/e2e.yml`). They don't run on every push, as each run builds the whole app.

Every test starts the same way:

- a **fresh home folder**, holding settings for a test station (KQ4WLR, home grid EM75wn) and no database, so the
  app opens on its first-run page;
- a **small park list** (`fixtures/all_parks_ext.csv`) in place of POTA's 10 MB one, so parks near you and park
  names are always the same;
- a **fixed position** (35.6000, -84.2000, grid EM75vo, by Tellico Lake TN), given to the app by
  `QSOXCHANGE_TEST_POSITION`, in place of the computer's location service. `denied` acts as location turned off,
  and `none` as no location service;
- for the GPS test, a **pretend GPS**: a pseudo-terminal sending NMEA, named by `QSOXCHANGE_TEST_GPS_PORT`.
- for the hunting test, **POTA spots from a file**, `fixtures/pota_spots.json`, named by `QSOXCHANGE_TEST_SPOTS`.

Nothing needs the internet. The app's downloads fail quietly, which also covers offline use.

## Running them

Once:

```sh
sudo apt-get install webkitgtk-webdriver xvfb socat   # webkit2gtk-driver before Ubuntu 24.04
cargo install tauri-driver --locked
cd e2e && npm install
```

Each time:

```sh
npx tauri build --debug --no-bundle          # from the repository root
cd e2e && xvfb-run -a npm test
```

The screens at the end of each test are saved in `e2e/screenshots/`.

## What they cover

| File | Test plan | Checks |
|---|---|---|
| `01-new-log.test.mjs` | 1, 2 | Type of log and each choice's help, and the Contest list of contests only; everyday and contest logs keep the home grid from Settings; a field log's grid from your location; a typed grid kept; Locate; location turned off |
| `02-parks.test.mjs` | 3, 4 | Parks near you in order; the nearest put in the box to check; a typed park named; a far park and an unknown park flagged; the Activating strip and its count; P2P; dupes not counted |
| `03-summits.test.mjs` | 5, 6 | Summit tidied; My summit and Their summit; four stations (W4EEE and W4EEE/P as one); S2S; a mistyped summit flagged; dupes; the Everyday log strip; Hunt and Chase from the edit window; a bad summit refused |
| `04-adif-gps.test.mjs` | 7, 8, 2 | MY_SOTA_REF and SOTA_REF out and back in; MY_SIG POTA and SIG_INFO for park-to-park; the grid from a plugged-in GPS |
| `05-hunting.test.mjs` | 9 | Nothing looked up while Park spots is hidden; a typed call spotted on your band gets its park; a two-fer gets both parks; a spot on another band is offered, and a click takes it; an unspotted call gets none; POTA_REF in the ADIF. Spots come from `fixtures/pota_spots.json` through `QSOXCHANGE_TEST_SPOTS` |
| `06-selfspot.test.mjs` | | A new park log offers to spot you when POTA answers; what's posted, only once Spot is pressed; the radio's frequency and mode (a stand-in rigctld), and Spot tuning it; a refused spot; offline, a line and no window; a call being typed isn't covered, but one left from the log before doesn't stop the offer; everyday and summit logs aren't asked. A stand-in for POTA's server, named by `QSOXCHANGE_TEST_POTA`, takes the spots, so none is real |
| `07-quick-start.test.mjs` | | The field view's quick start: Start says what's missing beside the button; Settings and Other devices open with no log; the log starts |
| `08-field-home.test.mjs` | | The field view's opening screen: its four choices; the radio's connection, lost, tried again and back; an everyday log made once, then opened again |

Export and import use the app's own commands rather than its file windows, which a test can't click.

What these can't check is on the Mac: the macOS location prompt and Location Services, a real GPS or radio, and
whether the screens read well. See the short manual list in the project notes.
