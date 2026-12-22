<p align="center"><strong>English</strong> · <a href="README.zh-CN.md">简体中文</a></p>

# Echotide · 听澜

Dictate into the app you're using. Switch to command mode to scroll, press a key, or run a plugin after reviewing the action.

[![Echotide — Your voice, at the cursor. Watch the 45-second product film.](docs/media/Echotide-45s-EN-cover.png)](https://xavier-chen.github.io/Echotide/)

<p align="center">
  <a href="https://xavier-chen.github.io/Echotide/"><strong>Watch the 45-second demo</strong></a> ·
  <a href="https://github.com/xavier-chen/Echotide/releases/latest">Download Echotide</a> ·
  <a href="#first-dictation">Quick start</a> ·
  <a href="#shortcuts">Shortcuts</a> ·
  <a href="#plugins">Plugins</a>
</p>

Echotide runs in the system tray. The portable builds include an offline Mandarin model. For English or another language, connect a compatible speech API that supports it.

The app interface is in Simplified Chinese. The [film](https://xavier-chen.github.io/Echotide/) uses an illustrated English interface, synthesized narration and [captions](docs/media/Echotide-45s-EN.srt). See the [actual workbench](docs/workbench.png).

## Get Echotide 0.2.0

| Platform | Package | Before you start |
| --- | --- | --- |
| Windows x64 | [Portable ZIP](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-windows-x86_64.zip) | Unsigned cross-build. Allow microphone access. Offline mode may require the [Visual C++ runtime](https://aka.ms/vs/17/release/vc_redist.x64.exe). |
| Linux x86-64 | [Portable tar.gz](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-linux-x86_64.tar.gz) | Requires X11 or XWayland, ALSA, XKB, Fontconfig, CJK fonts and session D-Bus. See [Wayland](#wayland). |
| macOS 13.4+ · Apple Silicon | [arm64 ZIP](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-macos-arm64.zip) | Choose this for a Mac with an Apple M-series chip. |
| macOS 13.4+ · Intel | [x86_64 ZIP](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-macos-x86_64.zip) | Choose this for a Mac with an Intel processor. |

[Release notes](https://github.com/xavier-chen/Echotide/releases/tag/v0.2.0) · [SHA-256 checksums](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-SHA256SUMS) · [Source archive](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-source.zip)

**On macOS**, choose Apple menu → About This Mac to identify your chip. Unzip the matching package and move **Echotide.app** to Applications. Both builds use ad hoc signatures and have not been notarized by Apple. macOS may block first launch. Grant Microphone access for dictation, Accessibility for desktop input and Screen Recording only if you use the screen assistant.

[GitHub Actions](https://github.com/xavier-chen/Echotide/actions/runs/51007688128) built and tested the Mac packages on their respective architectures. The checks cover command previews and offline model loading. Microphone capture and desktop input on a Mac have not been tested interactively. Linux desktop input was tested under virtual X11, Wayland portals were simulated, and the Windows build was cross-compiled. [Verification details in Chinese](docs/verification.md).

## First dictation

1. Extract the entire archive. Open **Echotide.app** on macOS. On Windows run `echotide.exe` and on Linux run `./echotide`, keeping the voice helper and models beside the executable.
2. Open a blank note and place the cursor in it. Press **Ctrl + Alt + Space** on Windows or X11, or **⌘ + Shift + Space** on macOS. Say **明天下午三点开会**.
3. Pause briefly or press the shortcut again. Echotide inserts the transcript at the cursor. To review the text first, record with the microphone in the workbench instead.

For a command, press **Ctrl + Alt + K** (**⌘ + Shift + K** on macOS), say **向下滚动** (“scroll down”), and check the preview. Confirm to scroll or cancel to discard it. In dictation mode, the same words are inserted as text.

<p align="center"><img src="docs/workbench.png" width="760" alt="Echotide workbench with microphone, transcript editor and dictation shortcuts"></p>

### Shortcuts

| Action | Windows / Linux X11 | macOS |
| --- | --- | --- |
| Start or stop dictation | Ctrl + Alt + Space | ⌘ + Shift + Space |
| Start or stop a command | Ctrl + Alt + K | ⌘ + Shift + K |
| Confirm preview | Ctrl + Alt + Enter | ⌘ + Shift + Return |
| Cancel | Ctrl + Alt + Esc | ⌘ + Shift + Esc |

The tray menu also starts dictation. Close the panel to keep Echotide in the tray, or use **退出听澜** to quit. Without a tray host on Linux, closing the window exits the app.

### Wayland

Under **设置** (Settings), use **授权快捷键** to request global shortcuts and **授权键鼠** to request keyboard and pointer access. The desktop portal assigns the shortcuts. Reconnect after restarting the app. Keep the target field focused during dictation. Wayland cannot reliably check that the active window stayed the same. If the clipboard bridge is unavailable, copy from the panel instead. Screen assistance on Wayland is limited to questions and answers.

## Speech and privacy

- **Offline Mandarin** runs on your device. Each recording ends after a short pause or 20 seconds. Echotide does not save recordings or a transcription history.
- **Speech API** sends the finished recording to the selected service as a 16 kHz mono WAV. In [Settings](docs/settings.png), choose **语音 API**, enter the base URL, deployed model ID and any required key, then save. The service must accept `POST /audio/transcriptions` and return a JSON `text` field. Keys entered in the app last for the session. Provider charges may apply.
- **Screen assistant** sends a screenshot and your question to a separately configured vision service when you choose **截屏并发送**. Review the destination and remove sensitive content first. Suggested actions require confirmation.
- **Desktop input** on Linux uses the clipboard. Clipboard managers may retain text and non-text clipboard content may be lost. Use a blank note for testing and check the target before confirming Enter or a click.

## Plugins

Import [meeting.rhai](plugins/meeting.rhai) from **插件 → 导入插件**. Check the permissions, turn it on and try **会议 项目例会** in command mode. The preview should show **【会议】项目例会**. New imports start disabled. Editing an enabled script requires another review after reloading.

A plugin is a UTF-8 Rhai script with a one-line JSON manifest. This example turns text after the trigger into uppercase.

```rhai
// {"name":"Uppercase","trigger":"caps","about":"Write in uppercase","permissions":["type","answer"]}
if arg == "" { [answer("Try caps hello")] }
else { [write(arg.to_upper())] }
```

Plugins run inside the app with a restricted set of actions and resource limits. Review the source and the proposed actions before enabling a script. [Plugin guide in Chinese](docs/plugins.md) · [Examples](plugins) · [Plugin manager](docs/plugins.png)

## Build from source

Install Rust 1.95 or newer, Python 3, CMake and a native C/C++ toolchain. On Linux, install `pkg-config` and the development packages for Fontconfig, XKB and ALSA. Windows builds use the Windows SDK and a C++ toolchain.

```sh
cargo build --release --workspace --locked
python3 scripts/components.py
cargo test --release --workspace --locked
```

The component script downloads and verifies the pinned model, vocabulary and ONNX Runtime for offline recognition. For API-only use, keep both executables and skip the download.

On macOS, install the Xcode command line tools and run `bash scripts/build-macos.sh`. The script builds a locally signed app in `dist/`. It has not been notarized.

[Chinese setup guide](README.zh-CN.md) · [Architecture](docs/architecture.md) · [Verification](docs/verification.md) · [Third-party notices](NOTICE.md)
