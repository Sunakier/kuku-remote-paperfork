# Contributing & Building from Source (`CONTRIBUTING.md`)

Welcome! Every crate in this repository compiles cleanly out of the box with zero proprietary dependencies.

## 1. Prerequisites

- **Rust**: `1.89+` (`edition = "2024"`)
- **Node.js & pnpm**: Node `22+`, `pnpm 9+`
- **Platform SDKs** (only for the target OS you are building):
  - **Linux (Ubuntu/Debian)**: `sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf libssl-dev pkg-config`
  - **Linux (KuKu Remote Lite only, no WebKitGTK)**: `sudo apt-get install -y build-essential nasm pkg-config libssl-dev libx11-dev libxext-dev libxfixes-dev libxtst-dev libfontconfig1-dev libxkbcommon-dev`
  - **Windows**: Visual Studio 2022 C++ Build Tools + WebView2 Runtime
  - **macOS / iOS**: Xcode Command Line Tools (`xcode-select --install`)
  - **Android**: JDK 17, Android SDK Platform 35, Build-Tools `35.0.0`, NDK `27.0.12077973`

## 2. Quick Start (Desktop Development in 3 Minutes)

```bash
# 1. Install frontend dependencies & verify i18n keys
pnpm install --frozen-lockfile
pnpm run i18n:check

# 2. Launch interactive Tauri 2 desktop client
pnpm tauri dev
```

> **Note on Community Builds**: Standalone source checkouts automatically set `KUKU_IS_COMMUNITY_BUILD=1` (`is_split_ota_allowed() == false`) so official hot-update bundles never overwrite your local code changes, and Android/iOS builds automatically append `.oss` to the bundle identifier so self-built packages can be installed side-by-side with official releases.

## 3. Building Headless Linux / macOS Server Agent (`kuku-remote-agent`)

```bash
cargo build --release -p kuku-remote-agent
./target/release/kuku-remote-agent --help
```

## 4. Building KuKu Remote Lite (`src-lite`, pure-CPU `cpui` UI, no WebView)

Lite shares the `kuku-remote-backend` engine with the full client and builds as a single native binary:

```bash
cargo build --release -p kuku-remote-lite
./target/release/kuku-remote-lite
```

Release builds keep strict legacy-OS baselines (these are enforced in CI):

| Target | Baseline | How it is built and checked |
|---|---|---|
| Linux x64 / ARM64 | `glibc <= 2.28` (UOS 20, Kylin V10 SP1, Debian 10+, Ubuntu 20.04+) | Build inside a `debian:10` container, then `python3 scripts/check-linux-glibc.py target/release/kuku-remote-lite --max-glibc 2.28 --max-glibcxx 3.4.25 --max-cxxabi 1.3.11`; package with `scripts/package-linux-lite-deb.sh` |
| macOS arm64 / x64 | macOS 11 Big Sur | `MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p kuku-remote-lite`, then `python3 scripts/check-macos-compat.py --max-minos 11.0 <binary>`; package with `scripts/package-macos-lite-dmg.sh` |
| Windows x64 | Windows 7 SP1 (no WebView2) | Static CRT + [YY-Thunks](https://github.com/Chuyu-Team/YY-Thunks) v1.2.3, then `python3 scripts/fix-win7-pe-imports.py` and `python3 scripts/check-win7-pe.py <exe>` (see `.github/workflows/release.yml`) |

## 5. Building Android 3 Flavors (`controller` / `agent` / `full`)

```bash
pnpm tauri android init --ci
python3 scripts/ci_setup_android_flavors.py full
pnpm tauri android build --apk --split-per-abi --target aarch64
```

## 6. Regenerating README Screenshots & GIFs

All README images are produced from fictional fixture data (no real accounts, devices or IPs) by build-gated demo modes that are compiled out of every release build:

- **Full client** (`VITE_KUKU_DEMO=1` Vite build + Playwright): see [`scripts/readme-demo/README.md`](./scripts/readme-demo/README.md).
- **KuKu Remote Lite** (`--features readme-demo`, headless `cpui` offscreen rendering + `ffmpeg`): see [`scripts/readme-demo/LITE.md`](./scripts/readme-demo/LITE.md).

Outputs are written to `assets/readme/en/` and `assets/readme/zh/`.

## 7. Mandatory Zero-Warning Quality Gate (`-D warnings`)

Before opening a Pull Request (and by submitting, agreeing to [`CLA.md`](./CLA.md)), verify that all checks pass with **zero warnings**:

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
pnpm run i18n:check
pnpm run build
```
