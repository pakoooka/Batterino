# Batterino 0.1.0 release candidate testing report

## Windows x64 automated tests

| Component | Result |
| --- | --- |
| App, locked offline release tests | PASS: 40 passed, 2 live-hardware tests excluded from the default run |
| Installer and uninstaller, locked offline release tests | PASS: 17 standard tests on this build. The prior isolated installer run passed 19 tests including the lifecycle and worker. |
| Isolated install lifecycle | PASS: fresh install, reinstall, upgrade over an earlier 0.1.0 build, both shortcuts, startup opt-in, registry, both uninstall choices, and cleanup |
| Non-administrator install harness | PASS: ran under a standard user token |
| App and installer release builds | PASS |
| Executable string scan | PASS: no local username or workspace path markers |
| Source archive | PASS: required hidden files, source, assets and notices present |

The installer tests exposed and verified a fix for startup registry handling. With startup disabled, an absent per-user Run key is treated as already disabled. When startup is enabled, Setup creates that key and writes the startup value. The isolated lifecycle tests ran with a disposable profile and redirected test registry subtree. They did not alter the existing Batterino installation or preferences.

The installed app payload was checked against the built app. Installer and uninstaller actions were tested through the shared install/remove code in an isolated harness. The GUI walkthrough and Windows Settings page were not tested in a separate desktop. Cross-version upgrade was not tested because no differently numbered release was available. The connected Lemokey G2 passed a separate hardware test at 86% on receiver 362D:D028. The other hardware test remained skipped. Executables are unsigned.

See [THIRD_PARTY.md](THIRD_PARTY.md) for provenance questions that remain, including the original source of JBL report constants 0x68 and 0x49.

The device audit build passed all 40 routine app tests, the separate live G2 test, and the 1600 × 900 README capture using the JBL receiver at 30% and G2 receiver at 86%. Sony status checks use synthetic reports. See [the audit](docs/COMPATIBILITY.md).

## Latest v0.1.0 package

The locked offline Windows release build passed 40 app tests and 17 installer and uninstaller tests. Two live hardware tests were skipped. The installer suite exercised the packaged payload and temporary uninstall worker. The normal window README screenshots were rendered at 2000 × 1080 and visually checked. The live Explorer taskbar behavior, installer GUI walkthrough, and physical hardware were not retested for this package.

## Owner manual testing

The project owner reports having tested the latest installer. No separate step-by-step GUI log, specific Windows version, or cross-version upgrade result was supplied with that confirmation, so the automated and isolated test results above remain unchanged.

## Rust brand asset generator update

The developer's local build report confirms successful app and installer builds after replacing the JavaScript asset generator. An independent comparison of the submitted image files against the prior snapshot confirmed identical decoded RGBA pixels for the README logo and all seven ICO sizes (16, 24, 32, 48, 64, 128 and 256 px). PNG compression and binary hashes changed. The new Rust generator and Windows builds were not re-executed in this repository review environment; no additional hardware or installer test results are claimed.
