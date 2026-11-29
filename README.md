<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://winedroid.soham.sh/assets/logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="https://winedroid.soham.sh/assets/logo-light.png">
  <img src="https://winedroid.soham.sh/assets/logo-light.png" alt="WineDroid" width="240">
</picture>

An experimental Android compatibility layer for macOS, Windows, and the browser.
Inspired by Wine: run Android APKs without booting an Android OS.

**[Try the browser demo →](https://winedroid.soham.sh/demo/)**

Written in Rust, WineDroid executes DEX bytecode, implements Android framework
behavior, and renders app interfaces with Skia. Desktop builds include a
Cranelift JIT. The WebAssembly build runs the same runtime and renderer in your
browser, using the interpreter.

**Very early development.** Some apps and workflows run; compatibility is
limited. Expect missing APIs and broken apps.

## What runs today

The [AppDB](https://winedroid.soham.sh/appdb/) tracks app compatibility,
screenshots, and known issues:

| App | Version | Rating |
| --- | --- | --- |
| [Weather Overview](https://winedroid.soham.sh/appdb/1783189860.html) | 0.1 | Gold |
| [Candle](https://winedroid.soham.sh/appdb/1783192298.html) | 1.7.1 | Silver |
| [Open Notes](https://winedroid.soham.sh/appdb/1783214748.html) | 1.4.0 | Bronze |
| [Currency](https://winedroid.soham.sh/appdb/1782757383.html) | 1.58 | Bronze |
| [OpenCalc](https://winedroid.soham.sh/appdb/1781784356.html) | 3.2.0 | Bronze |
| [Meditation Timer](https://winedroid.soham.sh/appdb/1718264025.html) | 1.2.0 | Bronze |

See the individual reports for what works and what doesn't, and the
[rating definitions](https://winedroid.soham.sh/about.html#ratings).

## Platform support

| Host | Desktop build | Android native `.so` | Cranelift JIT |
| --- | --- | --- | --- |
| macOS on Apple silicon (aarch64) | Supported | Implemented | Yes |
| Windows on x86_64 | Supported | Not implemented | Yes |
| Browser (wasm32-unknown-emscripten) | Not applicable | Not available | No |

The desktop build targets macOS on Apple silicon and Windows on x86_64. Linux is
not a supported desktop target: `src/host_system/mod.rs` has no Linux backend, so
the `not(any(target_os = "macos", windows))` fallback in
`src/host_system/unsupported.rs` records a missing primitive for every host
system call.

Android native libraries are implemented only for aarch64 macOS. The whole
`src/native` layer is gated on `all(target_arch = "aarch64", target_os = "macos")`
in `src/native/mod.rs`, and `src/native_runtime.rs` classifies a Windows host as
`UnsupportedHostNative`, whose missing primitive is `native backend for this host
platform`. An APK that reaches native code on Windows reports that primitive
instead of running the library.

## Run locally

Install a recent stable Rust toolchain and native C/C++ build tools: Xcode
Command Line Tools on macOS, the MSVC build tools on Windows.

```sh
git clone https://github.com/sohzm/winedroid.git
cd winedroid
cargo build --release --locked --bin winedroid
```

Run the built binary. On macOS, or on Windows inside Git Bash or MSYS2:

```sh
./target/release/winedroid /path/to/app.apk
```

On Windows inside PowerShell or `cmd.exe`:

```powershell
.\target\release\winedroid.exe C:\path\to\app.apk
```

App data lives in `~/.winedroid/default`. Set `WINEDROID_PREFIX` to use another
directory. The default prefix is resolved from `HOME` (`src/prefix.rs`), so on
Windows set `WINEDROID_PREFIX` explicitly when `HOME` is not defined:

```sh
WINEDROID_PREFIX=C:/winedroid/default ./target/release/winedroid app.apk
```

See [usage](docs/usage.md) for package management, display settings, headless
runs, and profiling.

## Build and test

`scripts/validate.sh` is the canonical gate. It exports `WINEDROID_STRICT=1`,
then runs `cargo fmt --check`, `cargo test --offline`, a release build, the
benchmark smokes, and the golden journeys. It needs a POSIX shell: on Windows run
it from Git Bash or MSYS2, because it derives `GOLDEN_PLATFORM` from `uname -s`.

For a direct conformance run, set strict mode yourself:

```sh
WINEDROID_STRICT=1 cargo test --offline
```

`WINEDROID_STRICT` is read in `src/missing.rs` and must be exactly `1`. With it
set, a missing primitive returns an error carrying `policy: strict` instead of a
diagnostic substitute (`src/dex_run/missing_support.rs`).

The macOS arm64 target can be added and type-checked from a non-macOS host:

```sh
rustup target add aarch64-apple-darwin
cargo check --target aarch64-apple-darwin
```

`cargo check` type-checks without linking. Linking a macOS binary still needs a
macOS host.

## Run in your browser

With Emscripten's `emcc` on your `PATH` and Python 3 installed:

```sh
rustup target add wasm32-unknown-emscripten
scripts/build_web.sh
python3 -m http.server 4173 --directory web
```

Open [localhost:4173](http://localhost:4173) and choose or drop an APK. App data
is lost on reload. The browser build does not support Android native `.so`
libraries or the Cranelift JIT.

## Contributing

Development is intermittent. Contributions and reproducible bug reports are
welcome. Include the app version, host OS, steps to reproduce, and error output.

Read the [architecture](docs/architecture.md) and [contributor instructions](AGENTS.md)
before changing runtime behavior. Compatibility fixes should implement Android
primitives that benefit other apps too. The validation gate is
`scripts/validate.sh`; benchmark APK setup is described in `AGENTS.md`.

The gate replays the checked-in journeys in `tests/journeys/` and exact-diffs
every UI dump against `tests/goldens/<package>/<journey>/`. A checkpoint that
differs per host gets an override under `tests/goldens/<package>/<journey>/<platform>/`,
where `<platform>` is `macos`, `windows`, or `linux` as derived from `uname -s`.
See [usage](docs/usage.md#validation-and-goldens) for the override rules.

## License

[GPLv3 only](LICENSE). Third-party components retain their respective licenses;
see [third-party notices](THIRD_PARTY_NOTICES.md).

### Missing support during development

Execution is best-effort by default. When a guest method call reaches explicitly
reported missing support, winedroid prints `FIXME` with the primitive identity,
then substitutes void, numeric zero (including false),
or null according to the return type. Existing side effects are not rolled back.
This helps discover multiple missing primitives in one run; output after a
substitution is not evidence of Android compatibility. Guest exceptions and
unrelated runtime failures still propagate, and missing objects can cause later
app failures.

An interrupted caller is reported as `CONTEXT: abandoned ...; caused by: ...`
and grouped under the underlying primitive in the report, rather than counted
as a separate missing API. This relationship comes from the error being handled.
Substituted values are not tracked through later execution, so subsequent null
errors are not automatically attributed to an earlier missing call.

Use `WINEDROID_STRICT=1 cargo run -- /path/to/app.apk` to stop on missing support.
`scripts/validate.sh` forces strict mode. For direct conformance runs, use
`WINEDROID_STRICT=1 cargo test --offline`.

Set `WINEDROID_MISSING_PRIMITIVE_LOG=/path/to/missing.txt` to keep a report of
primitive identities, hit counts and first context. It is updated as discoveries
occur, so a later abnormal exit does not lose earlier reports. `FIXME` output is
emitted on first discovery, with an incomplete-execution summary at normal exit.

### Console output

Normal launches print a short header with runtime and app versions, host,
execution mode and start time. After that, missing support is reported once per
primitive as `FIXME: not implemented: ...`; errors remain visible. Installed
artifacts created before version metadata was recorded show an unknown app
version until the APK is installed again.

Use `--trace launch,runtime,ui,click` before the APK or command for startup,
activity, layout and interaction details. Add `automation` for successful
script-step timing and `missing` for full missing-call context and substitutions.
`--verbose` enables all trace categories. `WINEDROID_TRACE` accepts the same
comma-separated categories. Explicit inspection commands and requested dumps
still print their results. Missing-primitive report files retain full context
regardless of console verbosity.
