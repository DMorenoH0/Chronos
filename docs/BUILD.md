# Building Chronos

## Requirements

| Tool | Version | Notes |
| --- | --- | --- |
| Windows | 11 x64 (22000+) | Windows 10 is untested |
| Rust | stable, MSVC toolchain | `rustup default stable-msvc` |
| Visual Studio Build Tools | 2022, "Desktop development with C++" | Supplies the MSVC linker and Windows SDK |
| Inno Setup | 6.x | Only needed for `Chronos_Setup.exe` |

Rust and the build tools can be installed with:

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools
winget install JRSoftware.InnoSetup
```

If `cargo` is not on `PATH`, prepend the Cargo bin directory:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
```

## Development build

```powershell
cargo fmt
cargo check
cargo test
cargo build --release
```

The release profile enables thin LTO, one codegen unit, symbol stripping and
`panic = "abort"`. The executable is `target\release\chronos.exe` and embeds the
application icon and manifest through `build.rs` / `winresource`.

## Installer

The Inno Setup script is `installer\chronos.iss`. It expects the release binary
to exist first.

```powershell
cargo build --release
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\chronos.iss
```

Output: `installer\output\Chronos_Setup.exe`.

The script installs per-machine under `Program Files\Chronos`, creates Start
Menu and optional desktop shortcuts, and offers an optional sign-in entry
(`--minimized`).

## Running without touching real data

Chronos honors `CHRONOS_DATA_DIR`, which makes portable and test runs safe:

```powershell
$env:CHRONOS_DATA_DIR = "$PWD\testdata"
.\target\release\chronos.exe
```

## Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request:

1. `cargo fmt --all -- --check`
2. `cargo check --all-targets`
3. `cargo test --all-targets`
4. `cargo build --release`
5. uploads `chronos.exe` as an artifact.

Because the application is Windows-only, CI uses `windows-latest`.
