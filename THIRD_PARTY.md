# Third-party notices and provenance

Batterino is licensed under [GPL-3.0-only](LICENSE). The following dependencies retain their own licenses. The license texts from the locked Cargo packages are included under [licenses](licenses/). Keep the applicable notices with binary releases as well. This inventory covers the Rust dependency graph. Any toolchain runtime DLLs added to a later distribution need their own license review.

| Package | Locked version | Declared license |
| --- | --- | --- |
| hidapi | 2.6.7 | MIT |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| libc | 0.2.192 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| cc | 1.15.0 | MIT OR Apache-2.0 |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| shlex | 2.0.1 | MIT OR Apache-2.0 |

Batterino builds with hidapi-rs's **windows-native** backend. The Rust wrapper declares MIT. The vendored release source ZIP also includes upstream C HIDAPI under `vendor/hidapi/etc/hidapi/`, with its upstream choice of GPL-3.0, BSD-style, or original HIDAPI terms and all three license texts. The C backend is not compiled into this Windows release.

## Hardware data and artwork

### Verified source credits

Preserved copyright credits and notices are under [licenses/upstream-references](licenses/upstream-references/).

- **Soup** by Calamity, Inc. and **usb-rea** by Emir Mrkaljević supplied hardware references for the Rust lookup tables. Some model names and ID pairs were carried over. Keep the upstream MIT notices in [licenses/upstream-references](licenses/upstream-references/). [Soup keyboard source](https://github.com/calamity-inc/Soup/blob/senpai/soup/AnalogueKeyboard.cpp) · [usb-rea device table](https://github.com/emirmrkaljevic/usb-rea/blob/main/docs/known-devices.md)
- **OpenRazer** headers credit Terri Cain and, for the keyboard header, Tim Theede. The reviewed mouse, keyboard, and accessory headers say GPL-2.0-or-later. **Solaar**'s descriptor file credits Daniel Pavel and also permits GPL v2 or later. These include device ID references. For any redistributed material covered by those terms, Batterino uses GPL v3 and retains upstream notices. [OpenRazer mouse header](https://github.com/openrazer/openrazer/blob/master/driver/razermouse_driver.h) · [OpenRazer keyboard header](https://github.com/openrazer/openrazer/blob/master/driver/razerkbd_driver.h) · [OpenRazer accessory header](https://github.com/openrazer/openrazer/blob/master/driver/razeraccessory_driver.h) · [Solaar descriptors](https://github.com/pwr-Solaar/Solaar/blob/master/lib/logitech_receiver/descriptors.py)
- **The USB ID Repository**, maintained by Stephen J. Gowdy and community contributors, offers its database under GPL v2 or later or BSD-3-Clause. Logitech ID references from that database can be used under GPL v3. [USB ID Repository terms](https://usb-ids.gowdy.us/)
- **Sony Interactive Entertainment**, copyright 2020–2022, authored the Linux PlayStation HID driver used as a reference for the Sony report layout and battery status values. The specific driver file permits GPL v2 or later. **SDL**'s PlayStation HID sources were consulted as protocol references and are available under the zlib license. No upstream driver files are shipped. [Linux PlayStation driver](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c) · [SDL license](https://github.com/libsdl-org/SDL/blob/main/LICENSE.txt)
- The headset table also cites **HeadsetControl** and **Wireless Device Battery Monitor**, whose repositories provide GPL v3 text, and **Arctis Sound Manager**, whose GPL v3 notice credits loteran and Giacomo Furlan. Those credits document hardware references. Repository licenses alone do not automatically license a third party's issue comment, attachment, or image. [HeadsetControl](https://github.com/Sapd/HeadsetControl) · [Wireless Device Battery Monitor](https://github.com/ferloom/Wireless-Device-Battery-Monitor) · [Arctis Sound Manager license](https://github.com/loteran/Arctis-Sound-Manager/blob/main/LICENSE)

### Release-copy findings

- **Controller and earbuds.** The v0.1.0 review replaced earlier drawings with original GDI artwork. The v0.1.1 release candidate restores the earlier rounded controller and stemmed earbud drawings in [src/icons.rs](src/icons.rs). On 2026-12-29, the project owner confirmed ownership or permission to redistribute the restored icons and explicitly requested their inclusion. No additional artwork source or license documentation was supplied for this integration.
- **Brand mark.** The old mark's complete origin could not be established. Its replacement is original procedural geometry in [src/brand_mark.rs](src/brand_mark.rs). That geometry is used for runtime icons and the generated executable icon and README logo. Batterino renders installed Windows fonts and ships no font files.
- **Keychron and Lemokey.** The independence of the proprietary Windows battery query could not be established. Removed it from this source copy. Chris Sutcliff's [keychron-battery-dkms](https://github.com/csutcliff/keychron-battery-dkms) is GPL-2.0-only. The archived driver is excluded. Generic Windows and standard HID battery reporting remain available. G2 support for receiver 362D:D028 was restored with a new Rust reader based on wire-format facts from the [official Lemokey Launcher](https://launcher.lemokey.com/) and direct testing. The [Launcher bundle reviewed](https://launcher.lemokey.com/main.832c81200faf1239.js) uses output report B3, a 63-byte payload starting with 06, and battery payload offset 19 (7-bit level and a charging bit). Direct requests to the connected G2 produced 64-byte HIDAPI input reports with header B4 06 and battery byte 56 hex at offset 20, which decodes to 86%. This was a direct device probe, not a capture of a Launcher session. No vendor JavaScript or GPL-2.0-only implementation is included in the replacement.
- **Corsair.** The [USB ID Repository](https://usb-ids.gowdy.us/read/UD/1b1c) independently lists Harpoon Wireless mouse and dongle IDs 1b1c:1b5e and 1b1c:1b65. Removed the uncorroborated classification IDs 1b35, 1b64, 1b4b, 1b51, 1b80, 1b81, 1b7e, 1b7f, 1b4c and 1b66 that had previously been referenced to ckb-next. Public [Hypercolor documentation](https://hyperb1iss.github.io/hypercolor/hardware/device-quirks/) also lists some of those IDs. This review did not establish its data was collected independently of ckb-next. Some models remain classifiable by their names.
- **Audio IDs.** Compared the headset lookup entries against usb-rea's MIT-licensed table. Retained 0951:16c4 using the USB ID Repository and 1532:0f19 using OpenRazer's GPL-2.0-or-later accessory header. HyperX Cloud III Wireless IDs 03f0:05b7 and 03f0:0c9d are factual device identifiers from [Wireless Device Battery Monitor issue 277](https://github.com/ferloom/Wireless-Device-Battery-Monitor/issues/277). The JBL 0ecb:2088 receiver is corroborated by [HaloBattery issue 90](https://github.com/HeyOkay/HaloBattery/issues/90). SteelSeries 1038:22ad and 1038:225d are documented by [OpenChatMix](https://github.com/Swiftlyx/OpenChatMix). No issue code or attachments are included. JBL Quantum 810 ID 0ecb:2069 is corroborated by [OpenRGB hardware enumeration](https://gitlab.com/CalcProgrammer1/OpenRGB/-/issues/3773) and [DriverHub device metadata](https://www.drvhub.net/devices/sound-cards/jbl/quantum-810-wireless-game). [JBL Quantum 910 driver metadata](https://treexy.com/products/driver-fusion/database/sound-video-and-game-controllers/jbl/quantum-910-wirelessstar/) documents 0ecb:209c. Removed the unverified 0ecb:2089 alias. The JBL receiver reader remains. It identifies the receiver by vendor/product ID 0ecb:2088 and HID usage page 0xff13, then issues feature-report requests 0x68 and 0x49. These request identifiers and reply-field interpretations are protocol facts, not source code, and do not by themselves establish derivation from another implementation. The reader in this release copy is a short Rust implementation using hidapi. No upstream JBL driver code is bundled. The 0ecb:2088 receiver identity is corroborated by [HaloBattery issue 90](https://github.com/HeyOkay/HaloBattery/issues/90), which records the ID and observed report behavior. The issue is a factual hardware reference, and Batterino does not copy its code or attachments. The earliest available project snapshot, work/archive/before-picker.rs, already contains the same report IDs and HID request structure. No Git history or earlier source in the available project workspace establishes where that code originated. No direct hardware capture or contemporaneous device trace documenting the report IDs was found in the project evidence. The report IDs are factual protocol values and are not copyrightable expression by themselves, but these facts alone cannot establish that the implementation was independently authored. The exact original provenance therefore remains unresolved. A later review found [JBL Quantum 360 protocol documentation](https://github.com/Cluxnei/omarchy-jbl-quantum/blob/2dad8b135af744d97260f645a14b2cf52afa6ac9/README.md#protocol-notes) by Cluxnei, describing 0x49 as battery percentage and 0x68 as the wireless link (1 means connected). Its README declares MIT. This corroborates the protocol facts on a related model, not the historical authorship of the Quantum 910 reader. No code from that project was added. The Quantum 910 previously reported a battery level on hardware, but the original raw capture remains unavailable. The unverified USB cable ID no longer forces charging status.

### JBL Quantum 910 feature report provenance

The available archived Rust snapshots already contain feature report `0x68` for the receiver link state and `0x49` for battery. The available build checkout has no Git commits and the snapshots supply no original citation or contemporaneous hardware trace.

[HaloBattery issue 90](https://github.com/HeyOkay/HaloBattery/issues/90) independently identifies receiver `0ECB:2088` and collection `FF13:0001`. Its hardware observations concern a different, passive input-report path and do not verify either feature report ID. [Wireless Device Battery Monitor](https://git.krisgfx.com/krisgfx/Wireless-Device-Battery-Monitor) lists HIDV1 feature-report support for the Quantum 910 and credits the same two IDs for the related Quantum 810. This corroborates the protocol family and related-model report meanings. It does not establish how the values entered Batterino. See the direct receiver observation below for the exact Quantum 910 replies.

The original source of the constants and the reader's independent origin remain unverified. No upstream implementation was imported during this review, and JBL support is unchanged.

### Direct Quantum 910 receiver observation

A read-only Windows HIDAPI probe used receiver `0ECB:2088`, usage `FF13:0001`. The headset was powered on. Three samples, two seconds apart, gave the same results.

| Feature request | Reply length | Byte 0 | Byte 1 | Observed interpretation |
| --- | ---: | --- | --- | --- |
| `0x68` | 64 | `0x68` | `0x01` | The report returned 1 while the headset was connected. |
| `0x49` | 64 | `0x49` | `0x14` | Batterino decoded byte 1 as 20%. |

The existing reader returned link state 1 and battery level 20 on every sample. These were feature reads only. No output or SET_FEATURE reports were sent. An off-state response and accuracy across the battery range were not tested. The user reported that JBL QuantumENGINE displayed 20% during the comparison, matching Batterino at that point. This checks agreement with JBL software at one charge level.

This observation independently verifies the two responses on this receiver. It does not identify who first discovered the IDs, trace their original inclusion in Batterino, or establish the original implementation's authorship.

### Remaining release checks

- Review any future reintroduction of the proprietary Keychron or Lemokey query and omitted ID mappings against direct hardware observations or appropriately licensed sources.
- A lookup match verifies model identification only. JBL report meanings are corroborated by public protocol documentation for a related headset; original implementation provenance remains unverified. The direct Quantum 910 hardware observation above confirms present report behavior and agreement with JBL software at one charge level; it does not establish historical authorship. No vendor driver code was identified in the current source snapshot.
- Distribute applicable dependency notices and offer the matching Corresponding Source alongside any binaries. Review any added toolchain runtime DLLs before shipping them.

## Historical release review — 2026-12-26 (v0.1.0)

- **Current dependency notices:** all nine locked third-party packages have license texts in this repository. The listed MIT and Apache-2.0 terms are compatible with GPLv3 (see [GNU's GPLv3 compatibility guide](https://www.gnu.org/licenses/quick-guide-gplv3.html)). Dual-licensed packages offer the MIT option. Preserve the notices on redistribution; this check does not independently authenticate each locked crate archive or audit final linked compiler runtimes.
- **Current source:** replacement artwork, hardware-data credits and the G2 reader are present. No incompatible dependency or bundled vendor driver was identified in the reviewed current snapshot. The remaining JBL original-authorship uncertainty is documented above.
- **History:** this repository is being initialized from the reviewed snapshot only, without the earlier source revisions or removed artwork. The earlier unverified revisions were excluded from that snapshot. See the v0.1.1 artwork update above for the specifically authorized restored drawings.
- **Binary distribution:** offer exact matching Corresponding Source for the distributed executables, including required build scripts and applicable non-system dependency source, alongside the release. Provide the top-level GPL text and all applicable third-party notices with the binaries. Check additional compiler/runtime license obligations. The example workflow is inactive and not a verified release package. Verify actual release assets and checksums before publishing.

This is a practical release checklist, not a legal determination or an independent hardware test.

## Optional Rust brand asset generator

The generator has a separate [Cargo manifest](tools/brand-assets/Cargo.toml), [locked dependency graph](tools/brand-assets/Cargo.lock) and [license notices](licenses/brand-assets/). It is used only to regenerate artwork; the app and installer build from checked-in assets and do not link these generator-only dependencies.

| Package | Locked version | Supplied license notices |
| --- | --- | --- |
| adler2 | 2.0.1 | 0BSD, MIT, Apache-2.0 |
| bitflags | 1.3.2 | MIT, Apache-2.0 |
| cfg-if | 1.0.5 | MIT, Apache-2.0 |
| crc32fast | 1.5.6 | MIT, Apache-2.0 |
| fdeflate | 0.3.7 | MIT, Apache-2.0 |
| flate2 | 1.1.11 | MIT, Apache-2.0 |
| miniz_oxide | 0.8.9, 0.9.1 | MIT, Apache-2.0, zlib |
| png | 0.17.16 | MIT, Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| zlib-rs | 0.6.10 | zlib |

Every third-party package/version in the generator lockfile has a corresponding notice directory. The supplied permissive license terms are compatible with GPLv3; retain the applicable notices when distributing the generator. This checks the submitted notice files and lockfile, not independently downloaded crate archives.

### Lemokey G2 charging cable

Direct Windows enumeration with both paths connected identified the wired mouse as 362D:D035 and the Ultra-Link receiver as 362D:D028. Both expose interface 4, usage FFC1:0001. The receiver did not return a battery reading while the cable was attached. Querying the wired interface first with the existing B3 06 request returned 99% and Charging. After removing the cable with the receiver still attached, the same reader returned 100% and On battery. These are reported values from the connected device. The two paths map to one Lemokey G2 row.
