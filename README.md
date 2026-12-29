<p align="center">
  <img src="docs/assets/logo.png" width="104" height="104" alt="Batterino logo">
</p>

<h1 align="center">Batterino</h1>
<p align="center">Battery levels for your wireless gear, right in the Windows system tray.</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-x64-0078D4?logo=windows" alt="Windows x64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-blue" alt="GPL-3.0-only"></a>
  <a href="https://github.com/PusztitoPako/Batterino/releases"><img src="https://img.shields.io/github/v/release/PusztitoPako/Batterino?label=latest%20release" alt="Latest GitHub release"></a>
</p>

<p align="center">
  <a href="https://github.com/PusztitoPako/Batterino/releases"><img src="https://img.shields.io/badge/Download%20Batterino-Windows-00843D?style=for-the-badge" alt="Download Batterino for Windows"></a>
</p>

## Screenshots

![Batterino showing battery levels for a headset and mouse](docs/assets/device-view.png)

![Batterino Customize screen with theme, accent, layout, and tray settings](docs/assets/settings.png)

*The Devices screenshot shows recorded readings from a JBL Quantum 910 and a Lemokey G2.*

## Features

- See supported wireless battery levels and charging status from one window.
- Put a favorite device's battery level in the system tray.
- Choose card or list layouts, with ring, tick, or bar meters.
- Pick a preset theme or enter custom HEX colors for the theme and accent.
- Hide devices you rarely check and restore them from Settings.
- Choose whether Batterino starts at login or stays in the tray when closed.

## Device compatibility

See the [device compatibility audit](docs/COMPATIBILITY.md) for verified transports, fixture coverage, and unsupported vendor protocols.

Batterino targets **64-bit Windows on x86-64**. Battery readings depend on the exact model and how it connects.

| Battery source | Examples and limits |
| --- | --- |
| Windows-reported Bluetooth battery | Peripherals that expose a battery level to Windows. |
| Standard HID battery report | Compatible gear that supplies battery data over USB or a receiver. |
| Model-specific reports | JBL Quantum 910 and Lemokey G2 via its 2.4 GHz receiver. |

Batterino recognizes additional device names and hardware IDs for display. A recognized device may still lack a readable battery level. If a device is missing, wake it, reconnect it, and try **Refresh**. Some proprietary receivers and firmware variants need additional support. Other Keychron and Lemokey devices need a Windows-reported or standard HID battery level.

## Install

1. Open [GitHub Releases](https://github.com/PusztitoPako/Batterino/releases) and download **BatterinoSetup.exe** from the release assets.
2. Run the installer as your normal Windows user. It installs under **%LOCALAPPDATA%\Programs\Batterino**.
3. Choose any shortcuts you want. **Start Batterino at login** is off by default for a fresh install.

To uninstall, open **Windows Settings → Apps → Installed apps → Batterino → Uninstall**. The uninstaller offers to remove your saved preferences.

## Privacy

Batterino reads device names, hardware identifiers, and battery reports locally. It has no telemetry or network client. Preferences and device lists are saved under **%LOCALAPPDATA%\Batterino**. **Copy HEX** writes the displayed code to the Windows clipboard.

## Build from source

You’ll need 64-bit Windows, the Rust **x86_64-pc-windows-gnu** toolchain, and a compatible MinGW-w64 toolset. Use **windres.exe** on PATH or set **WINDRES** to its location. The project was tested with Rust 1.100.1 and LLVM MinGW.

Run these commands from the repository root in PowerShell. Stop if a command fails.

~~~powershell
cargo test --locked --release --bin Batterino
cargo build --locked --release --bin Batterino
Copy-Item -LiteralPath target/release/Batterino.exe -Destination Batterino.exe -Force
cargo test --locked --release --features installer --bin BatterinoSetup
cargo build --locked --release --features installer --bin BatterinoSetup
~~~

Both executables are built in **target/release**. Setup embeds the copy of **Batterino.exe** beside **Cargo.toml**, so build and copy the app before building Setup.

### Regenerate the icon and logo

Run this from the repository root to regenerate the Windows icon and README logo from the shared Rust artwork.

~~~powershell
cargo run --locked --release --manifest-path tools/brand-assets/Cargo.toml
~~~

The generator uses Rust and Cargo. Its PNG dependencies are separate from the app and installer, which build using the checked-in assets.

## Contributing

Open an [issue](https://github.com/PusztitoPako/Batterino/issues) for a bug or device-support request. Include your Batterino version, Windows version, exact device model, and whether it connects over Bluetooth, USB, or a wireless receiver. Remove personal identifiers, device serial numbers, Bluetooth addresses, and home-directory paths from attachments.

For pull requests, describe the change, run the relevant tests, and say which devices or Windows versions you tested.

## Development

Batterino started as a personal project to make checking wireless device batteries easier. It was built primarily using OpenAI Codex, with some assistance from Claude, and tested on real hardware. Feedback and contributions are welcome as the project continues to grow.

## License

Batterino is licensed under the [GNU General Public License v3.0 only](LICENSE). See [third-party notices and hardware references](THIRD_PARTY.md) for dependency licenses and the status of artwork and hardware-data provenance.
