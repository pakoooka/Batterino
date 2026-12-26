# Batterino device compatibility audit

## Evidence levels

**Physically tested** means Batterino read the connected model on the listed transport. **Fixture-tested** means an automated test exercised decoding or classification with synthetic bytes based on a report layout. **Generic only** means the device needs a percentage from Windows or a standard HID battery feature report. **Unsupported** applies to the dedicated protocol or transport listed, even where an alternative connection could expose generic battery data. USB IDs alone identify hardware and do not establish battery support.

| Brand and representative devices | Protocol reviewed | Batterino support and evidence |
| --- | --- | --- |
| Logitech MX Master, G502 Lightspeed, G733, G935 | HID++ 1.0/2.0 features and receiver routing via Solaar. Gaming audio uses model-specific requests in HeadsetControl. | Generic only. Proprietary Unifying, Bolt, Lightspeed and gaming headset battery queries are unsupported. Receiver IDs can represent multiple peripherals. |
| Razer Viper V3 Pro, DeathAdder V3 Pro, Basilisk V3 Pro, BlackShark | OpenRazer documents model-specific channels and request handling. Product and collection differences affect command routing. | Generic only. Dedicated Razer receiver and headset battery queries are unsupported. |
| Corsair Harpoon, Dark Core, Void Wireless | USB ID Repository corroborates Harpoon IDs. HeadsetControl documents Void receiver battery queries. | Generic only. Dedicated mouse and headset queries are unsupported. Harpoon identification has fixture coverage. |
| SteelSeries Arctis 7, Nova 7, Nova Pro Wireless | HeadsetControl documents different commands and response layouts by product and firmware. | Generic only. Direct Arctis receiver queries are unsupported. Selected headset IDs have fixture coverage. |
| HyperX Cloud II Wireless, Cloud III Wireless, Cloud Flight | HeadsetControl and public device reports distinguish Cloud II/III from Flight receiver mappings. | Generic only. Dedicated HyperX queries are unsupported. An identified receiver alone provides no percentage. |
| JBL Quantum 910 Wireless | Receiver 0ECB:2088, usage FF13. HID feature reads for link and percentage. | Physically tested at 30% through its wireless USB receiver. Status logic has fixture coverage. Wired charging remains unverified. Quantum 810 and alternate 910 IDs are classification only. |
| Keychron M3, M5, M6 and Ultra-Link receivers | Official Launcher ecosystem and previously audited GPL-2.0-only Keychron Linux driver. | Generic only. Proprietary Keychron queries remain excluded. The Lemokey result does not qualify Keychron devices. |
| Lemokey G2 | Receiver 362D:D028, interface 4, FFC1:0001. Output B3/06 and input B4/06. | Physically tested at 86% over 2.4 GHz. Wired and Bluetooth are generic only and unverified. |
| ASUS ROG Keris, Harpe, Chakram, Azoth | ASUS families use differing query formats. Linux hid-asus also documents an ASUS battery input report for selected hardware. | Generic only. Dedicated ROG protocols and shared receiver routing are unsupported. |
| Sony DualShock 4, DualSense, DualSense Edge | Linux PlayStation input layouts. USB report 01 and extended Bluetooth reports 11 (DS4) or 31 (DualSense). | Fixture-tested wired and extended Bluetooth status/level decoding. Basic Bluetooth reports omit battery. No physical Sony test in this audit. |
| Microsoft Xbox Wireless Controller, Elite Series 2 and Bluetooth accessories | Windows can expose device battery properties. XInput's native battery level is categorical. | Generic only. XInput-only controllers and the Xbox wireless adapter's proprietary protocol are unsupported. Wired devices without a reported battery are omitted. |

## State, polling and privacy

- The Windows path reads properties on present devices and rejects entries Windows explicitly marks disconnected. It rejects percentages over 100. Windows may cache its own property values.
- The generic HID path queries only descriptor-declared battery fields. It caches unsupported collections for 60 seconds and retries on transient failures. It does not interpret a missing response as 0%.
- Sony uses bounded passive input reads. Known charging, full and discharging states now reach the existing device status line. Invalid or insufficient reports are ignored.
- Lemokey uses one allowlisted status request per scan and waits at most approximately 500 ms. A receiver with no valid reply does not invent a reading. The JBL reader distinguishes a reported radio disconnect from a level and infers charging from a rising level, since the wire report lacks an explicit charging flag.
- The monitor scans every five seconds, with a manual refresh and device-change wakeups. A failed JBL read no longer speeds up scans for all devices.
- New battery handling reuses the existing monitor and UI. No service, telemetry, network calls, new dependency or HID setting writes were added. CPU and memory were not benchmarked in this audit.

## Protocol and licensing references

- [Bluetooth Battery Service](https://www.bluetooth.com/specifications/specs/battery-service/) and [USB HID usage tables](https://www.usb.org/hid) describe generic battery reporting. Batterino reads the OS property or descriptor field directly.
- [Solaar](https://github.com/pwr-Solaar/Solaar) and [OpenRazer](https://github.com/openrazer/openrazer) document existing Logitech and Razer protocol implementations. The descriptor and header credits and licenses used for existing identifier data are in THIRD_PARTY.md. No new provider code was imported.
- [HeadsetControl](https://github.com/Sapd/HeadsetControl) publishes GPL v3 code and device notes. Battery support in that project is not equivalent to support in Batterino.
- [Linux PlayStation HID driver](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-playstation.c) uses GPL-2.0-or-later. The Sony report layouts and state values guided the Rust reader. The copyright credit remains in THIRD_PARTY.md.
- [Official Lemokey Launcher](https://launcher.lemokey.com/) corroborated the G2 wire facts. No vendor JavaScript or GPL-2.0-only Keychron code ships. JBL probe history remains incomplete, as described in THIRD_PARTY.md.
- [Linux ASUS HID driver](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-asus.c) and [rogctl](https://github.com/Humblemonk/rogctl) informed ASUS research. No ASUS source was imported.
- [Microsoft XInput battery API](https://learn.microsoft.com/en-us/windows/win32/api/xinput/nf-xinput-xinputgetbatteryinformation) returns level categories, which Batterino does not convert to invented percentages.

The final Windows x64 app build passed 40 routine tests. The connected G2 test and the live JBL/G2 screenshot capture passed separately. One other hardware test remained skipped.
