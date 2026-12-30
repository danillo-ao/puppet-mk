# Architecture

Implements `specs/features/0.architecture.md`. Decisions were settled in a grill-me session
(2026-11-11); the core was derived from reverse-engineering ShareMouse 7.0.29 with REA.

## Technologies

| Concern | Choice | Why |
|---|---|---|
| Core language | Rust (edition 2024) | Native input hooks on 3 OSes, one language for daemon + UI backend |
| Desktop UI | Tauri v2 | Small binaries, Rust backend, built-in bundler and updater |
| Frontend | React 19 + TypeScript + Vite | Ecosystem for polish (Sonner, Base UI) |
| Styling | Tailwind v4 + shadcn/ui (Base UI), re-themed per `DESIGN.md` | Accessible primitives, own look |
| i18n | i18next, `en` + `pt-BR` | |
| Processes | `puppet-mkd` daemon + Tauri UI | Daemon keeps running with the window closed and on the lock screen |
| Discovery | UDP broadcast beacon (JSON) | Same model as ShareMouse; easy per-interface filtering |
| Sessions | TCP (Nagle off), length-prefixed JSON; optional network password → PBKDF2 keys + ChaCha20-Poly1305 per frame | Same model as ShareMouse (TCP, encryption off by default); no QUIC/TLS stack needed on a LAN |
| Input | macOS CGEventTap + CGEventPost; Windows low-level hooks + SendInput (scancodes); Linux evdev capture (devices grabbed while on a puppet) + uinput keyboard and absolute pointer; X11/XWayland for monitors (RandR), cursor and foreground window | Keys travel as HID usages (`input/keymap.rs`); evdev/uinput sit below X11 and Wayland, so the lock screen works |
| Settings | TOML per client; the master is authoritative and pushes versioned snapshots | CLAUDE.md: settings must sync across clients |
| macOS signing | Developer ID (`SIGN_IDENTITY`); `make release` notarizes the `.dmg` (`PUPPETMK_NOTARY_PROFILE`) | TCC keys Accessibility permission on the signing identity, so it survives updates; notarization lets Gatekeeper open it without **Open Anyway** |
| Packaging | Tauri bundler: `.app`/`.dmg`, NSIS `.exe`, `.deb` | The `.deb` ships a udev rule (`src-tauri/linux/`) giving the logged-in user the input devices; built on the Mac in Docker (`make build-linux`). No AppImage: it cannot install the rule, and its mount path breaks the login item |

## Layout (Clean Architecture + DDD)

```
crates/
  domain/          Entities, value objects, invariants. No I/O, no OS, no network.
                   client.rs (Client, Mode, single-master rule), display.rs (Layout,
                   edge crossing, resolution mapping), settings.rs (Settings aggregate)
  application/     Use cases + ports (traits). Depends only on domain.
                   ports.rs (SettingsRepository, Discovery, InputCapture, InputInjector)
                   use_cases.rs (set_mode, discover_peers)
  infrastructure/  Adapters implementing the ports.
                   persistence/ (TOML), network/ (UDP discovery, interface listing),
                   system/ (login item, lock-screen agent, macOS permissions)
                   input/{macos,windows,linux}.rs (capture, injection, monitors)
apps/
  daemon/          puppet-mkd: composition root for the background service
  desktop/         Tauri app
    src-tauri/     composition root for the UI; Tauri commands call use cases
    src/           React: domain/ (TS types), infrastructure/ (Tauri invoke),
                   features/<section>/, components/ (shadcn ui + layout), i18n/
```

The dependency rule is enforced by Cargo: `domain` has no workspace deps, `application`
depends on `domain` only, and only the two apps depend on `infrastructure`.

## ShareMouse findings (REA, `/Applications/ShareMouse.app` 7.0.29)

Sources: `Info.plist`, `Resources/Defaults.plist`, `com.bartelsmedia.ShareMouseAgent.plist`,
Mach-O imports and strings of the arm64 slice. (Hopper decompilation was not available.)

| Area | ShareMouse does | Puppet MK equivalent |
|---|---|---|
| Capture (master) | `CGEventTapCreate`; while remote: `CGDisplayHideCursor` + `CGAssociateMouseAndMouseCursorPosition(false)`, sends deltas | `InputCapture::grab` |
| Inject (puppet) | `CGEventPost`, or `IOHIDPostEvent` when `HIDSimulation` (default on) | `InputInjector`; `MacosSettings.iohid_simulation` |
| Caps Lock | `IOHIDSetModifierLockState` (`SyncLockKeys`) | `InputEvent::CapsLock`, `sync_caps_lock` |
| Keyboard layout | TIS input sources (`SyncKbdLayout`) | later |
| Modifiers | `CustomKeyMap`, `SendFlagsAsKeyEvent` | `ModifierMap`; keys travel as USB HID usages |
| First launch | `FirstStart`/`ShowFirstStart` flags; no roles (any machine can control) | `Settings.initialized`; first-run mode picker, master disabled when the LAN already has one |
| Discovery | UDP 1046 broadcast, `AllowBroadcast`, `getifaddrs` | UDP beacon, default port 28720 |
| Data | TCP 6555, AES with a password-derived key when `DoEncrypt` (off by default) | TCP on 28721; `NetworkSettings.password` encrypts and authenticates; without it a puppet only accepts the master heard on the LAN at that address |
| Interface filter | `adaptersCombo` → `adapterIp`; UDP server bound to the chosen adapter | `NetworkSettings.interface` (name, survives DHCP changes); subnet broadcast per allowed interface, beacons from other subnets dropped (spec 2) |
| Lock screen | LaunchAgent with `LimitLoadToSessionType=LoginWindow` running `ShareMouse -agent YES` + an Authorization plugin | daemon installed as LoginWindow agent (macOS), service (Windows), systemd (Linux) |
| Layout | monitors keyed by vendor/model/serial; "sublayouts" per monitor configuration; `AutoFixLayout` | `DisplayId`, `Layout`, `Profile` |
| Display Manager | drag to arrange, snapped flush (`findNearestSnapPosition`); new client auto-placed ("autopos"); hide a display from a layout; layouts add/delete/select, edits saved into the active one; `LoopSwitch` "Wrap around displays"; `EasySwitch` "Equalize display dimensions"; tooltip with pixels, scale, computer | `Layout::{sync, snap, cross}`; `Settings::{move_display, set_display_enabled, save/activate/delete_profile}`; `DisplaySettings {wrap_around, equalize}`; displays travel in the beacon (`Client.displays`) (spec 4) |
| Switch rules | `CanSwitchCorners`, `CanSwitchFullScreen`, `NoSwitchApps`, `DoubleForceSwitch` | prevent-switch settings (spec 5) |
| Panic | `PanicKey` = Esc × `PanicCount` 2 | `GeneralSettings.panic_key/panic_count` |
| Clipboard / files | `DoClbSync`, `DoDnd` | `sync_clipboard`, `file_transfer` (200 MB) |
| Secure input | checks `kCGSSessionSecureInputPID` | later: warn when another app holds secure input |
| Permissions | `AXIsProcessTrustedWithOptions`, screen-capture preflight | macOS permission status (spec 5) |
| Updates | own updater: polls a versions feed (`NextUpdate`), "New version found" dialog (`UpdateDlg`), `AutoUpdate` on by default, validates the download, `ShareMouseUpdateInstaller.app` swaps the bundle and relaunches | Tauri updater: `latest.json` on the releases repo, minisign-signed (`make updater-key`), checked at start and every 6 h, toast + About page, `auto_install` installs without asking; the swapped `.app` keeps the stable signature so TCC grants survive (spec 6) |

## Minimum for the application to work

All in place: the desktop app starts `puppet-mkd` (`system::start_daemon`), which

1. announces itself and keeps the layout fed from beacons and the native monitor list
   (`input::displays`);
2. as master, runs the capture (`input::capture`) through `application::switcher` (edge
   crossing, prevent-switch rules, panic key, shortcuts, return points) and keeps one session
   per managed puppet (`daemon/master.rs`);
3. as puppet, accepts the master's session and replays events (`input::Injector`,
   `daemon/puppet.rs`);
4. syncs text clipboard on every switch and the shared settings (`Settings::shared`,
   versioned, master wins ties) to every connected client;
5. restarts itself when the mode, network settings or its own binary (update) change.

Not yet: Linux touchpad capture and mixed-DPI Wayland layouts, file/image transfer, keyboard layout sync, a Windows lock-screen service.
