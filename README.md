# SM809 Auto-Profile Switch

A lightweight Windows utility for the Solakaka SM809 that automatically switches between your mouse's two onboard profiles based on the active window. Built with Rust and egui.

<p>
  <img src="assets/screenshots/general.png" alt="General tab showing the connected mouse and profile controls" width="48%">
  <img src="assets/screenshots/rules.png" alt="Application rules tab showing executable and window-title rules" width="48%">
</p>

## Features

- Switch profiles automatically when the foreground executable or window title matches a rule.
- Switch manually from the app, system tray, or a configurable global hotkey. The default is **Ctrl+Shift+O**. Manual overrides last for the current focus session.
- See profile changes in an optional cursor tooltip, with a choice of styles and custom text.
- Use a dark-mode interface and run quietly in the system tray, with optional launch at Windows sign-in.
- Keep settings beside the executable. Normal use needs neither administrator privileges nor manufacturer software.
- Windows events drive switching without background polling. In [Windows 10 idle tests](docs/validation.md), tray-only startup used about 9 MiB of memory and accumulated no measurable process CPU time over a 12-second sample.

## Installation

1. Download **SM809-Auto-Profile-Switch-x64.exe** from [GitHub Releases][releases].
2. Place it in a folder you can write to.
3. Connect your mouse and run the executable.
4. Configure your rules and preferences in the app.

No installer or separate runtime is required. The release also provides a SHA-256 checksum and third-party notices.

[releases]: https://github.com/orx-ibx/SM809-Auto-Profile-Switch/releases/latest

## Usage

1. In **General**, choose the profile to use by default. Matching applications use the other profile.
2. In **App rules**, add a rule or select **Capture window**. Enter an executable filename such as `javaw.exe`, a title substring such as `Minecraft`, or both. Matching is case-insensitive. If both fields are set, both must match. Any enabled matching rule selects the other profile.
3. Use the profile buttons, tray menu, or global shortcut to switch manually. Automation reevaluates when focus moves to a different window or a title change alters the rule result. Disable **Automatic switching** to keep the selected profile until you change it.

Left-click the tray icon to show or hide the app. Right-click it for profile controls and **Exit**. In **Settings** you can record a shortcut, adjust the switching delay, customize notifications, and choose how the app opens or hides. Select **Apply changes** to save settings edits.

The app saves `settings.toml` beside the executable. Move both files to carry your settings to another folder. If Windows startup is enabled, run the executable once from the new location to update the startup path. To edit settings in a text editor, exit the app first and refer to [the example configuration](settings.example.toml).

## Compatibility and requirements

- **Mouse** · Wired Solakaka SM809, verified with USB ID `04D9:A09F` and device revision `0301`. The **SM809 Pro and wireless variants are unsupported**. Other mice sharing the USB ID are outside the supported scope.
- **Windows** · Windows 10 or 11 x64. Hardware and desktop validation was performed on Windows 10. The interface uses the system’s OpenGL support.

## Building from source

Install Rust 1.95 or newer with the `x86_64-pc-windows-msvc` target and the Visual Studio Desktop development with C++ workload, including a Windows SDK.

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc
```

The resulting executable is `target/x86_64-pc-windows-msvc/release/sm809-auto-profile.exe` unless you use a custom Cargo target directory. See [validation](docs/validation.md) for the checks and [the protocol notes](docs/protocol.md) for the device signature and verified HID packets.

## Known limitations and troubleshooting

- **Mouse disconnected or profile read failed.** Check that you have the wired SM809. Close other mouse configuration tools and select **Read profile**. Concurrent access can interfere with device replies.
- **Rule not matching.** Check the foreground details under **General**. Some protected processes restrict executable lookup. A title-only rule can work if the title is available.
- **Shortcut unavailable.** Windows can reserve key combinations, and another app may already be using yours. Choose another shortcut or retry after it becomes available.
- **Profile appears out of date.** Changes made outside the utility are reflected on its next device read. Select **Read profile** to refresh immediately.
- **Tooltip missing in a game.** Exclusive fullscreen can hide desktop overlays. Windowed or borderless mode usually lets the tooltip appear.
- **Settings won’t save.** Use a writable folder. If the TOML file is invalid, the app starts with automation disabled. **Debug** shows the error. Review logs before sharing them because they can include window titles and file paths.

## Credits and acknowledgements

Related Holtek and PCYes Argus research helped identify the framing and profile commands that were subsequently verified on the wired SM809. The Rust implementation uses the SM809’s own hardware test results. See [research credits](docs/research.md) for the references.

OpenAI Codex contributed to the implementation, testing, and release preparation.

## License

The project’s original work is released under [The Unlicense](UNLICENSE). Third-party code and bundled fonts retain their original licenses. [Third-party notices](THIRD-PARTY-NOTICES.txt)
