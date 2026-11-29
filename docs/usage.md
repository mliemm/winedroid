# Usage

[Back to README](../README.md)

The commands below assume `winedroid` is on your `PATH`; when running from a
source checkout, use `./target/release/winedroid` instead.

Platform notes
--------------

The desktop build targets macOS on Apple silicon and Windows on x86_64. See the
[platform support matrix](../README.md#platform-support) for what each host
implements.

The default prefix is resolved from `HOME` (`src/prefix.rs`). Windows shells do
not always define `HOME`, so set `WINEDROID_PREFIX` explicitly there:

```sh
WINEDROID_PREFIX=C:/winedroid/default ./target/release/winedroid app.apk
```

`scripts/validate.sh` and the other shell scripts need a POSIX shell. On Windows
run them from Git Bash or MSYS2.

Commands
--------

Inspect an APK:

```sh
winedroid inspect /path/to/app.apk
```

Run an APK (installs into the default prefix, then launches):

```sh
winedroid /path/to/app.apk
```

Install an APK without launching it:

```sh
winedroid install /path/to/app.apk
```

List installed packages:

```sh
winedroid list
```

Launch an already-installed package from the prefix store:

```sh
winedroid launch com.example.app
```

Display configuration
---------------------

The prefix config at `~/.winedroid/default/config.json` owns the logical Android
display size. Both dimensions are required when `display` is present:

```json
{
  "ui_mode": "system",
  "frame_rate": "host",
  "display": {
    "width": 420,
    "height": 760
  }
}
```

The default is `420x760`. Width and height must each be from 1 through 4096,
and their product must not exceed 2,097,152 logical pixels. The configured size
drives Android display metrics, configuration and resource selection, layout,
input coordinates, rendering, and the host surface as one immutable session
value.

Uninstall a package:

```sh
winedroid uninstall com.example.app
```

Headless runs
-------------

`WINEDROID_HEADLESS=1` runs the activity session without a host window. The same
automation harness runs in this mode: `run_headless_activity_session` reads the
automation script, the autoclick targets, the screenshot directory, and the
autoclose deadline (`src/host_window/headless.rs`). This is how the validation
gate and the benchmarks drive an APK on a machine with no display.

| Variable | Effect |
| --- | --- |
| `WINEDROID_HEADLESS=1` | Run without a host window (`src/host_window/headless.rs`). `true` is also accepted. |
| `WINEDROID_PREFIX=<dir>` | Prefix root for installs and app data. Defaults to `$HOME/.winedroid/default`. |
| `WINEDROID_AUTOMATION_SCRIPT=<file>` | Timed input driver, one step per line (`src/host_window/session.rs`). |
| `WINEDROID_WINDOW_AUTOCLOSE_MS=<ms>` | Close the session after N milliseconds. The value must parse as a `u64`. |

A headless run with a script and an autoclose:

```sh
WINEDROID_HEADLESS=1 \
WINEDROID_PREFIX=/tmp/winedroid-auto \
WINEDROID_AUTOMATION_SCRIPT=/tmp/calc.auto \
WINEDROID_WINDOW_AUTOCLOSE_MS=2000 \
./target/release/winedroid /path/to/app.apk
```

The automation script format and the remaining automation variables are
documented in [AGENTS.md](../AGENTS.md).

Validation and goldens
----------------------

`scripts/validate.sh` is the canonical gate. It exports `WINEDROID_STRICT=1`,
runs `cargo fmt --check`, `cargo test --offline`, a release build, the benchmark
smokes, and the golden journeys. It needs a POSIX shell: on Windows run it from
Git Bash or MSYS2.

The golden journeys replay `tests/journeys/<package>/<name>.auto` headless and
exact-diff each `dump ui` checkpoint against
`tests/goldens/<package>/<journey>/<checkpoint>.xml`. `*.reference.xml` files are
real-Android captures for parity work and are never machine-compared.

A checkpoint whose projection legitimately differs per host gets an override.
`validate.sh` derives `GOLDEN_PLATFORM` from `uname -s` (`macos` on Darwin,
`windows` on MINGW, MSYS, or CYGWIN, `linux` otherwise) and prefers
`tests/goldens/<package>/<journey>/<platform>/<checkpoint>` over the shared
`<checkpoint>.xml` when that file exists. The loop is driven by the shared
`*.xml` files, so an override only applies to a checkpoint that also exists in
the shared directory.

The checked-in overrides are font-metric deltas on the Open Calculator `input`
field, recorded in each `NOTES.md`. Regenerate a golden deliberately: rerun the
journey, review the diff, then copy the new dump. Never hand-edit a golden.

The real-Android side of parity work is macOS-only as checked in:
`scripts/capture_oracle.sh` hardcodes `$HOME/Library/Android/sdk` for `adb` and
the emulator. `scripts/emu_journey.py` resolves `adb` from `PATH`.

Benchmark APKs
--------------

The gate and the benchmarks read three APKs from `$HOME` by default and accept
overrides:

| Variable | Default |
| --- | --- |
| `WINEDROID_OPENCALC_APK` | `$HOME/com.darkempire78.opencalculator_53.apk` |
| `WINEDROID_MEDTIMER_APK` | `$HOME/com.exner.tools.meditationtimer_10.apk` |
| `WINEDROID_OPENNOTES_APK` | `$HOME/com.opennotes_14.apk` |

`scripts/bench.sh` measures the Open Notes and Meditation Timer scenarios against
`benchmarks/baseline.json`; `--update-baseline` rewrites it and `--check` exits
nonzero on a regression above 1.5x. `scripts/profile_apk.sh <apk>` runs the APK
under `cargo run` with `WINEDROID_TRACE` set to
`perf,runtime,launch,inspect,install,ui,render`.

Browser build
-------------

The browser target uses Emscripten so the existing Skia renderer can run on
WebAssembly. Install Emscripten with `emcc` on `PATH`, then install the Rust
target and build the web bundle:

```sh
rustup target add wasm32-unknown-emscripten
scripts/build_web.sh
```

The build script downloads rust-skia's matching Emscripten archive on its first
run and writes `winedroid.js` and `winedroid_web.wasm` under `web/dist`. Serve
the directory over HTTP and open the printed local URL:

```sh
python3 -m http.server 4173 --directory web
```

Choose or drop an APK in the page. The browser build runs DEX through the
interpreter, presents Skia frames on the canvas, and routes pointer, wheel, and
keyboard input through the same activity session used by native hosts. App data
currently lives in Emscripten's in-memory filesystem and is lost on reload.
Cranelift JIT and Android native `.so` execution are not available in the
browser; reaching native code returns an explicit missing-primitive error.
The browser phone defaults to a `420x910` logical display. Add a display query,
for example `?display=360x800`, to choose another valid size without adding page
controls.

Run the generated-module smoke, or include an APK for the end-to-end APK path:

```sh
node scripts/test_web_runtime.mjs
node scripts/test_web_runtime.mjs /path/to/app.apk
```

Installed packages live under the prefix (`~/.winedroid/default/apps/<package>`).
Apps also share an emulated external storage volume at
`~/.winedroid/default/storage` (the guest `/storage/emulated/0`), holding the
standard public directories (`Download`, `Documents`, `DCIM`, ...) plus per-app
`Android/data/<package>` directories. An app only ever sees this volume, never
the host's real home directory.

While an app window is focused, pressing the screenshot shortcut (Super+S, which
is Command+S on macOS) saves the current frame as a PNG into the emulated
`Pictures/Screenshots` directory, mirroring Android, and plays a brief on-top
confirmation flash. The capture is the clean app frame and the flash never
touches the running app. The shortcut is handled by the shared desktop window
backend (`src/host_window/desktop.rs`), which is compiled for every non-Emscripten
target.

Profile an APK launch with runtime timing traces:

```sh
scripts/profile_apk.sh /path/to/app.apk
```

Check runtime prerequisites:

```sh
winedroid runtime-check
```

Probe host ART availability:

```sh
winedroid art-probe
```
