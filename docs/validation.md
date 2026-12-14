# Release validation

## v1.3.1 public package

- Formatting, Clippy with warnings denied, and all 16 tests passed. An export of the staged source also passed these checks without the local handoff or distribution.
- The optimized 8,000,000-byte executable uses the Windows x64 GUI subsystem and imports only Windows DLLs. The public build remaps local build paths. The packaged executable matched its SHA-256 checksum, and its embedded notice resource matched the separate notice file.
- On Windows 10, the executable started from a relocated folder with a separate working directory. It honored the test settings beside the executable, started hidden, showed its GUI on request, and exited normally. The release folder contains no personal settings.


## 1.3.1 Escape hotkeys

- Formatting, Clippy with warnings denied, all 16 Rust tests, and the optimized Windows x64 build passed. Tests cover the Escape virtual key with Shift, Ctrl, and Alt, the `Esc` spelling in TOML, and persistence of `Shift+Escape`.
- On Windows 10, bare Escape left the recorder active and asked for a modifier. **Cancel recording** dismissed it. Recording and applying Shift+Escape saved it to `settings.toml`, and the next tray-only launch used the saved shortcut to switch the connected mouse while another window had focus.
- Repeated keydown events toggled the profile once. A conflicting Shift+Escape registration displayed the conflict and **Retry shortcut** recovered it after release. The tests restored Profile 1.

## 1.3.0 notification styles and messages

- Formatting, Clippy with warnings denied, all 16 Rust tests, and the optimized build passed. The Windows x64 GUI executable is 7,510,528 bytes (7.16 MiB). SHA-256 is 748069FCBA9112B15C0278294C3B6D38861FA17E979CB834FF8190D2C255C574.
- Visually checked both styles and both profile previews on Windows 10. At 100% DPI the default Minimal tooltip measured 69 × 23 px, and a longer message with accented text and an ampersand measured 229 × 23 px. The same longer message measured 280 × 31 px in Styled, with its rounded border and green accent. The final text was visible in both styles. GDI tests also verified measurements at 150% DPI.
- Both previews used draft messages without changing the device. Saved Unicode text and style appeared on subsequent verified hotkey switches, and custom Styled messages also appeared on automatic and tray switches. Redundant and external switches stayed quiet.
- Live checks confirmed click-through, focus retention, cursor anchoring, replacement timing, edge placement, and visibility over a borderless fullscreen window. The tray-only process recorded 0 ms of CPU time in each six-second idle sample before and after notifications.

## 1.2.0 profile notification

- Formatting, Clippy with warnings denied, all 15 Rust tests, and the optimized build passed. The Windows x64 GUI executable is 7,478,272 bytes (7.13 MiB). SHA-256 is 4A24A60EFFC3BD299ED4FAB7E022F390FE79D537EF8732422EFC114E12DBFE20.
- Visually inspected the charcoal tooltip and its Settings controls on Windows 10. On the single test display, it appeared 16 pixels below and to the right of the cursor at normal placement, stayed in place as the cursor moved, and repositioned inside the work area at the bottom-right edge. Placement tests also cover a negative-coordinate monitor and 150% DPI.
- The release passed actual mouse click-through and foreground retention checks, including over a borderless fullscreen test window. It used the same native overlay when switching again and stayed visible beyond the first notification's deadline.
- The default popup dismissed 0.98 seconds after first observation. A 1500 ms duration saved in the GUI also controlled Preview. Preview left the hardware profile alone. Disabling notifications silenced the overlay while hardware switching and explicit Preview continued working.
- Verified automatic, hotkey, GUI, and tray switches displayed their new profiles. Redundant selections, ordinary reads, and external hardware changes stayed quiet. Focus and title changes, manual overrides, and second-instance activation passed the release regression checks. The mouse finished on its original Profile 1.
- The tray process recorded 0 ms of CPU time in two six-second idle samples. Working set was 8.9 MiB before showing a notification and 14.3 MiB once the tooltip had been used and dismissed. The main GUI stayed uninitialized during both samples.

## 1.1.0 desktop refinement

The default client area is 768 × 542 logical pixels, with a 138-pixel navigation rail. The rail uses an icon-only layout when the available logical width falls below 510 pixels.

- Every tab, the rule editor, and the window capture picker were inspected on the Windows 10 desktop. The display reported 96 DPI. The minimum-sized window was also inspected at 150% in-app zoom, including the compact rail and scrolling to controls below the fold.
- The recorder captured the currently registered shortcut without toggling the mouse. A new combination remained a draft until Apply, then toggled and restored the hardware profile. Escape and clicking outside the recorder both canceled capture.
- All 13 Rust tests passed, including a round-trip check that recorded virtual keys retain their Windows registration values. Formatting and Clippy with warnings denied passed.
- The optimized x64 GUI executable is 7,451,136 bytes (7.11 MiB). SHA-256 is B7B141D92C40123F2E0040C02567788606D7DACC1368A6A7CE5A6CE07D070C22.
- Each seven-second idle sample recorded no process CPU time. Working set was 8.9 MiB before showing the GUI and 67.8 MiB after opening and hiding it. Caption-button hiding and standard Windows minimization still followed their respective paths.
- The release passed the live foreground, title-change, manual-override, hidden hotkey, and single-instance regressions. The mouse finished on its original Profile 1.

## 1.0.0 Windows and hardware baseline

Testing used Windows 10 Pro build 19045, a connected wired SM809, and Rust 1.100.1 on x86-64 MSVC. Cargo resolved eframe and egui 0.37.0 with the Glow renderer.

### Build checks

- Formatting and Clippy passed with warnings denied.
- All 12 Rust tests passed. They covered the handoff protocol vectors, serialized transaction order and failed readback, hotkey grammar, rule matching, focus sessions, debounce cancellation, and TOML parsing and replacement.
- The optimized release built successfully. PE inspection confirmed the x64 Windows GUI subsystem and only Windows DLL imports. The executable is 7,392,768 bytes (7.05 MiB).
- The packaged executable SHA-256 is 54EF6E7FF05DDD11705DD5E73686796C0491B76DC1A0486C172F41D3995CD18E.

### Windows and hardware

| Check | Result |
| --- | --- |
| Native foreground and title events | The mouse selected Profile 2 when the active window matched, returned to Profile 1 when it stopped matching, and followed title changes that changed match state. |
| Manual overrides | A separate hardware select stayed in effect across a title change that kept the match. Focusing another window mapped to the same profile reapplied the rule. The native hotkey overrode the default outside a rule, and showing the utility and returning preserved that override. |
| Hotkey and privileges | Ctrl+Shift+O toggled the hardware with automation disabled and the window hidden. A shortcut held through repeated keydown events toggled once. A conflicting registration was reported, and retry recovered it. A separate launch from Explorer ran with token elevation 0 and changed and restored the profile. |
| Tray and minimization | Actual title-bar and taskbar clicks took the distinct requested paths. Actual tray clicks hid and restored the window and opened the native menu. Its Exit item stopped the process. The close-to-tray path kept it running. |
| Hidden launch and second instance | Tray-only startup created no GUI window. Starting another copy opened the existing app. An Explorer launch also activated the existing elevated test instance without starting another HID worker. |
| Configuration and relocation | A portable copy launched with the Windows folder as its working directory and read its neighboring TOML. Window capture filled an executable and title, which the GUI saved to TOML. Disabling the rule persisted immediately. A relocation test updated the quoted executable path in the per-user Run entry. The test entry was removed afterward. |
| Physical reconnect | The user unplugged and reconnected the mouse. The app observed both interface events and confirmed Profile 1 within 8 ms of arrival without a manual refresh. An independent hardware query also returned Profile 1. |
| Diagnostic export | The native Save dialog exported the actual removal, arrival, and verified readback entries to a text file. |
| Visual inspection | General, Application rules, window capture, Settings, and Debug were inspected on the Win10 desktop. Tray-only startup and rule-row alignment were revised after inspecting the running app. |

The hardware profile was restored after controlled switches. External manual switching was reproduced using the Stage 1 interface while the utility was idle. The physical profile shortcut and vendor software were not used in that check. An earlier logical reconnect attempt on MI_02 was deferred by Windows. The deferred disable flag was cleared before the physical test, and Windows subsequently reported ConfigFlags 0 and ProblemCode 0.

### Resource measurements

| Release state | Working set | Private commit | CPU time accumulated |
| --- | ---: | ---: | ---: |
| Tray-only before the GUI was created | 8.9 MiB | 2.1 MiB | 0 ms in 12 s |
| Visible and idle | 69.4 MiB | 33.9 MiB | 0 ms in 5 s |
| Hidden after opening the GUI | 67.9 MiB | 32.2 MiB | 0 ms in 12 s |

Two tray-only launches exposed their control windows in approximately 41 ms and 261 ms under different system loads. Three warm visible launches took 155–181 ms, with a median of 178 ms. The first GUI display from a tray-only launch took approximately 150 ms. These samples use Windows process times and memory counters. The renderer initializes on demand and its allocations stay resident after the window hides. Background work is driven by Windows events and the pending debounce deadline.
