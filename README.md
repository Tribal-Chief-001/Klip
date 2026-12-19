<div align="center">

<img src="docs/assets/banner.svg" alt="klip: two devices joined by a line, and the word klip" width="760">

### Copy on one device, paste on another. Peer-to-peer, end-to-end encrypted, no account, no cloud.

[![CI](https://img.shields.io/github/actions/workflow/status/Tribal-Chief-001/Klip/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/Tribal-Chief-001/Klip/actions/workflows/ci.yml)
[![Android build](https://img.shields.io/github/actions/workflow/status/Tribal-Chief-001/Klip/android.yml?branch=main&style=flat-square&label=Android)](https://github.com/Tribal-Chief-001/Klip/actions/workflows/android.yml)
[![Release](https://img.shields.io/github/v/release/Tribal-Chief-001/Klip?include_prereleases&style=flat-square&label=release)](https://github.com/Tribal-Chief-001/Klip/releases)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue?style=flat-square)](LICENSE-MIT)
![Status](https://img.shields.io/badge/status-alpha-orange?style=flat-square)

[**Install**](#install-in-30-seconds) · [**Pair & Sync**](#pair-and-sync-in-3-steps) · [**Platforms**](#platforms-and-testing) · [**Commands**](#commands) · [**Guides**](#guides-and-deep-dives) · [**Hinglish**](docs/guide/12-hinglish.md)

</div>

> [!NOTE]
> **Alpha software.** Linux ↔ Android is tested on real hardware. macOS and Windows are built and tested on GitHub CI runners only — never on a real Mac or PC yet. There has been **no independent security review**. See [what is tested and what is not](docs/STATUS_AND_LIMITS.md) before relying on it for sensitive workflows.

---

## Install in 30 seconds

One step per platform. Every desktop installer verifies the **SHA-256 checksum**, sets up **PATH**, enables **login autostart** for both the daemon and tray icon, and **starts Klip right away**.

### Linux & macOS (Apple Silicon) — 1 command

```bash
curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash
```

<sub>Linux x86_64 (X11; [Wayland note](docs/guide/01-linux.md#wayland-important)) · macOS M1–M4 (`arm64`; removes quarantine flag & loads LaunchAgent). Re-run the same command anytime to update.</sub>

### Windows 10 / 11 — 1 command or 1-click installer

```powershell
irm https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.ps1 | iex
```

**Prefer no terminal?** Download and run [**`Klip-Setup-0.13.0.exe`**](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Setup-0.13.0.exe) (Next → Next → Finish; starts daemon + tray icon automatically).

<sub>No admin rights required. If Windows SmartScreen warns (unsigned alpha build), click **More info → Run anyway**; allow **Private networks** if Firewall asks.</sub>

### Android 8.0+ — 1 tap

- [**Download `Klip-Android.apk`**](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Android.apk) (64-bit, almost every phone since 2017, ~13.6 MB)
- Older 32-bit phone? [`Klip-Android-armv7.apk`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Android-armv7.apk) · Checksums & older releases: [Releases](https://github.com/Tribal-Chief-001/Klip/releases)
- After installing, open **Klip → Setup** and set battery usage to **Unrestricted** (+ brand auto-start if shown) so Android keeps Klip alive.

<details>
<summary><b>What do the 1-line installers do? · Uninstall · Android ADB 1-liner</b></summary>

<br>

**`scripts/install.sh` (Linux & macOS)**
- Detects OS/architecture, finds the newest matching asset via the GitHub Releases API (or `--version <tag>`), and verifies SHA-256 (fails closed on mismatch).
- Atomically installs to `~/.local/bin/klip` (adds `~/.local/bin` to your shell rc if missing) and clears `com.apple.quarantine` on macOS.
- Installs and **(re)starts** the login service (`systemd --user` on Linux; `~/Library/LaunchAgents/com.klip.daemon.plist` on macOS).
- Installs and starts the tray / menu bar icon when a desktop session is active (skip with `--no-tray` or `--no-service`).

**`scripts/install.ps1` (Windows)**
- Stops any running `klip.exe`, downloads the newest `klip-windows-x86_64.exe`, and verifies SHA-256 (fails closed on mismatch).
- Installs to `%LOCALAPPDATA%\Klip\bin\klip.exe` and adds it to your User `PATH` (`REG_EXPAND_SZ` safe).
- Registers login autostart for **both** the daemon (`HKCU\...\Run\Klip`) and tray (`klip tray install`), then launches both immediately.

**Uninstall (keeps your settings, keys, and `Downloads/Klip` intact)**

```bash
# Linux & macOS
curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash -s -- --uninstall
```

```powershell
# Windows (PowerShell)
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.ps1))) -Uninstall
```

**Android via USB (`adb`)**

```bash
curl -fsSLO https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Android.apk && adb install -r Klip-Android.apk
```

</details>

---

## Pair and sync in 3 steps

1. **On your computer**, run:
   ```bash
   klip pair
   ```
   A single-use QR code appears in your terminal (valid for 2 minutes).
2. **On your phone** (or second computer), open Klip → **Add a device** → **Scan a code** (or run `klip pair <ticket>`).
3. **Approve** on your computer by pressing `y` after checking the fingerprint matches.

Copy text anywhere and paste on the other device — it just works.

```text
╭── ●─● klip ───────────────────────────────────────────────────────────────╮
│                                                                          │
│ ● STATE    Active                                                        │
│ ● SYSTEM   Linux (X11)                                                   │
│ ● NETWORK  n0 public relays + discovery                                  │
│ ● RELAY    relay connected (https://aps1-1.relay.n0.iroh.link./)         │
│ ● DEVICE   VCUU-LBYY-ES2H                                                │
│                                                                          │
│ Linked devices                                                           │
│   └─ 🟢 Pixel 8  [75A6-H66R-SQDW]  connected                            │
│                                                                          │
│ Last sync  4s ago · "https://github.com/…" (38 B)                        │
╰──────────────────────────────────────────────────────────────────────────╯
```

> [!TIP]
> **Both devices must be on and online at the same time.** There is no cloud mailbox: a clip copied while the other device is off is intentionally never stored on a server or delivered later.

---

## Why Klip?

| Feature | How it works |
|---|---|
| **Zero account, zero cloud** | Direct peer-to-peer over QUIC (`iroh`), end-to-end encrypted. No sign-up, no server of ours. |
| **Text auto-sync, selective images** | Copied text syncs automatically; images wait locally until you click send (so private screenshots don't fly everywhere). |
| **Files & folders** | `klip send-file photo.jpg` or **Share → Klip** on Android. Integrity-checked, never overwrites, resumable if interrupted. |
| **Works on LAN & across networks** | Connects directly on the same Wi-Fi (even without internet) and traverses NAT via public relays when on mobile data. |
| **Two-step pairing** | Single-use QR / ticket **plus** explicit approval on the host device. |
| **Honest delivery feedback** | Tells you whether the other device actually received the clip/file — or exactly why not. |
| **Native tray + full-screen TUI** | Lightweight system tray / menu bar icon on Linux, macOS, and Windows, plus a terminal UI (`klip`). |

---

## Platforms and testing

| Platform | Direct download (`v0.13.0-alpha`) | Guide | Status |
|---|---|---|---|
| **Linux** (64-bit, X11) | [`klip-linux-x86_64`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/klip-linux-x86_64) | [Linux guide](docs/guide/01-linux.md) | ✅ Tested on real hardware |
| **Android** 8.0+ | [`Klip-Android.apk`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Android.apk) · [`armv7`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Android-armv7.apk) | [Android guide](docs/guide/04-android.md) | 🟡 Emulator + one real phone |
| **macOS** (Apple Silicon) | [`klip-macos-arm64`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/klip-macos-arm64) | [macOS guide](docs/guide/02-macos.md) | 🟡 CI-tested only, never on a real Mac |
| **Windows** 10 / 11 (64-bit) | [`Klip-Setup-0.13.0.exe`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/Klip-Setup-0.13.0.exe) · [`klip-windows-x86_64.exe`](https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/klip-windows-x86_64.exe) | [Windows guide](docs/guide/03-windows.md) | 🟡 CI-tested only, never on a real PC |
| **iPhone / iPad** | — | — | ❌ Not possible (Apple blocks background clipboard) |

Every release asset has a matching `.sha256` file on the [Releases page](https://github.com/Tribal-Chief-001/Klip/releases).

---

## Commands

```bash
klip                            # open the full-screen terminal app
klip status                     # check linked devices, relay, and memory
klip pair                       # link a new device (QR code + approval)
klip copy "text"                # copy & broadcast (or: cat file | klip copy)
klip paste                      # print current clipboard content to stdout
klip send "text"                # send text directly without touching clipboard
klip share                      # send the last copied image
klip send-file FILE_OR_FOLDER   # send files or folders (--to NAME for one device)
klip pause 600 / klip resume    # pause syncing for 10 min, then resume
klip start / klip stop          # control the background daemon
```

Full reference: [Commands guide](docs/guide/08-commands.md).

---

## Guides and deep dives

| Guide | What's inside |
|---|---|
| [**Guide map**](docs/guide/README.md) | Complete index and plain-English glossary |
| [Linux](docs/guide/01-linux.md) · [macOS](docs/guide/02-macos.md) · [Windows](docs/guide/03-windows.md) · [Android](docs/guide/04-android.md) | Install, autostart, manual setup, update, uninstall |
| [Link your devices](docs/guide/05-link-devices.md) | Step-by-step pairing and fixes if pairing fails |
| [Everyday use](docs/guide/06-daily-use.md) | Text, images, files, folders, pause, history |
| [Settings](docs/guide/07-settings.md) · [Commands](docs/guide/08-commands.md) | Every config option and CLI command |
| [FAQ](docs/guide/09-faq.md) · [Troubleshooting](docs/guide/10-troubleshooting.md) | Quick answers and common fixes |
| [Privacy and security](docs/guide/11-privacy-and-security.md) | What leaves your device, in plain words |
| [Hinglish quick guide](docs/guide/12-hinglish.md) | Short Hindi-English walkthrough |

**Deep dives:** [Status and limits](docs/STATUS_AND_LIMITS.md) · [Tray icon & terminal app](docs/TRAY_AND_TERMINAL_APP.md) · [Android details](docs/ANDROID_DETAILS.md) · [Audit and roadmap](docs/AUDIT_AND_ROADMAP.md) · [Research](docs/RESEARCH_2026.md) · [Original design brief](docs/ARCHITECTURE_AND_RESEARCH.md)

---

<details>
<summary><b>Build and test from source (Rust 1.91+)</b></summary>

<br>

```bash
cargo build --release -p klip-cli
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
android/build-core.sh arm64-v8a             # Rust engine + Kotlin bindings (cargo-ndk, NDK r28+)
cd android && ./gradlew assembleDebug
```

**Workspace layout:** `klip-proto` (clip/clock/IPC types) · `klip-crypto` (identity, keystore) · `klip-diff` (compression/image/entropy) · `klip-net` (QUIC node, pairing) · `klip-core` (engine) · `klip-platform` (OS clipboard drivers) · `klip-daemon` + `klip-cli` (desktop + tray) · `klip-tui` (terminal app) · `klip-android` (FFI) · `android/` (Kotlin app).

</details>

## Help and feedback

Hit a snag? Check [Troubleshooting](docs/guide/10-troubleshooting.md), then open a [GitHub issue](https://github.com/Tribal-Chief-001/Klip/issues). Real-world reports from macOS and Windows machines are the most helpful right now.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
