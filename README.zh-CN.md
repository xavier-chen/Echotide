<p align="center"><a href="README.md">English</a> · <strong>简体中文</strong></p>

# 听澜 · Echotide

在任意应用中把光标放好，按下快捷键，说出想写的内容。听澜常驻系统托盘，支持离线普通话听写，也可以接入语音 API。切换到指令模式后，你可以用语音移动鼠标、发送按键或调用插件，确认后再执行。

[![听澜产品视频封面，点击观看 45 秒英文演示](docs/media/Echotide-45s-EN-cover.png)](https://xavier-chen.github.io/Echotide/)

<p align="center"><a href="https://xavier-chen.github.io/Echotide/"><strong>观看 45 秒演示</strong></a> · <a href="https://github.com/xavier-chen/Echotide/releases/latest">下载听澜</a> · <a href="docs/plugins.md">开发插件</a> · <a href="docs/verification.md">测试记录</a></p>

演示采用英文重绘界面、英文合成旁白和字幕。当前桌面应用的界面为简体中文。英文听写需要接入支持英语的语音 API。

## 下载 0.2.0

[Windows x64 便携包](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-windows-x86_64.zip) · [Linux x86-64 便携包](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-linux-x86_64.tar.gz) · [Mac · Apple Silicon](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-macos-arm64.zip) · [Mac · Intel](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-macos-x86_64.zip) · [SHA-256 校验值](https://github.com/xavier-chen/Echotide/releases/download/v0.2.0/Echotide-0.2.0-SHA256SUMS)

四个安装包均含普通话离线模型。Windows 版由 Linux 交叉编译，尚未在 Windows 上实测。两个 macOS 版本由 [GitHub Actions](https://github.com/xavier-chen/Echotide/actions/runs/51007688128) 在对应架构上构建。点开苹果菜单 →「关于本机」，看到 Apple M 系列芯片请选择 Apple Silicon，看到 Intel 处理器请选择 Intel。

![听澜工作台](docs/workbench.png)

[语音设置](docs/settings.png) · [语音指令](docs/commands.png) · [插件管理](docs/plugins.png) · [关于](docs/about.png) · [插件开发](docs/plugins.md) · [实现说明](docs/architecture.md) · [验证范围](docs/verification.md)

## 开始使用

完整解压便携包，打开主程序。点面板的关闭按钮可回到托盘，彻底退出请在菜单里选「退出听澜」。使用 `--tray` 参数可以直接在托盘启动。Linux 未检测到托盘宿主时会打开独立窗口，关闭即退出。

| 平台 | 启动与授权 |
| --- | --- |
| Windows x64 | 双击 `echotide.exe` 并允许麦克风访问。离线语音库可能需要 [Visual C++ x64 运行库](https://aka.ms/vs/17/release/vc_redist.x64.exe)。便携包未经代码签名。 |
| macOS 13.4+ | 解压后将 `Echotide.app` 拖到「应用程序」。两个版本均使用临时签名，未经 Apple 公证，系统可能阻止首次打开。听写需要麦克风权限，系统输入需要辅助功能权限，截屏时另需屏幕录制权限。 |
| Linux x86-64 | 运行 `./echotide`。需要 X11 或 XWayland、Fontconfig、中文字体、XKB、ALSA 及会话 D-Bus。托盘使用 StatusNotifierItem。Wayland 用户请先阅读下方的授权步骤。 |

**听写到光标**　把光标放在其他应用的输入框里，按听写快捷键（Mac 为 ⌘ + Shift + Space）或选托盘菜单「听写到光标」。托盘图标出现红点时说话，再按一次结束，也可以停顿约 0.9 秒自动结束。每次最长 20 秒。听写模式下，说「复制」只输入文字，不调用插件或发送快捷键。点击工作台麦克风时，结果留在面板，可校对、复制或预览输入。

**语音指令**　按指令快捷键，试说「全选」「鼠标向右移动一百像素」「单击」「双击」「右击」「向下滚动」「页内查找 听澜」。核对预览后确认。面板隐藏后，键盘输入会发送到前台应用。相对移动、指针点击和滚动会留出 3 秒，方便把鼠标放在目标位置。请避免在密码、付款、终端等敏感界面试用。回车可能直接提交内容。

| 操作 | Windows / Linux X11 | macOS |
| --- | --- | --- |
| 听写到光标，再按结束 | Ctrl + Alt + Space | ⌘ + Shift + Space |
| 开始语音指令，再按结束 | Ctrl + Alt + K | ⌘ + Shift + K |
| 确认面板上待执行的操作 | Ctrl + Alt + Enter | ⌘ + Shift + Return |
| 丢弃录音或停止任务 | Ctrl + Alt + Esc | ⌘ + Shift + Esc |

快捷键可能被其他应用占用。听澜通过全局快捷键和前台输入工作，不需要切换系统输入源。直接听写会在发出文字前比对前台窗口（macOS 比对前台应用）。检测到变化会将文本留在面板，无法识别同一窗口内的所有光标变化。Linux 使用剪贴板和 Ctrl + V 输入 Unicode，若原来是纯文本且没有其他程序改写，会尝试恢复。图片、富文本等格式可能丢失，剪贴板管理器也可能保留转写。终端或不支持标准粘贴快捷键的应用可使用「复制文字」。

### Wayland

在「设置」分别点「授权快捷键」和「授权键鼠」。系统通过 [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html) 分配快捷键，组合以授权对话框为准。[RemoteDesktop](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html) 仅请求键盘和指针，不请求共享屏幕。再次点击即可断开对应会话。重启后需要重新连接。**Wayland 上无法可靠读取目标窗口，直接听写时请保持输入框不变。** 输入还依赖合成器的 XWayland 剪贴板桥接。缺少门户、授权或桥接时，可用面板听写、复制、手动粘贴。屏幕助手在 Wayland 只提供答疑。

## 本地识别与语音 API

默认使用自带的 Zipformer 普通话模型，无需服务和密钥。选择「设置 → 语音 API」，填写接口地址、模型和需要的密钥，点击「保存设置」。每次录音结束后会将这段录音发送给所选服务，可能产生费用。服务必须兼容 [音频转写接口](https://developers.openai.com/api/docs/guides/speech-to-text/)。

| 选项 | 示例或说明 |
| --- | --- |
| 接口地址 | `https://api.openai.com/v1`，也支持含 `/audio/transcriptions` 的完整地址。本机服务可用 `http://127.0.0.1:8000/v1`。 |
| 模型名称 | 填写所选服务已部署的转写模型 ID。 |
| 密钥 | 面板输入的密钥只在本次应用运行期间保留，关闭面板后仍可使用，退出后清除。无鉴权的本地服务可以留空。 |

长期使用可由启动环境提供 `ECHOTIDE_SPEECH_BASE`、`ECHOTIDE_SPEECH_MODEL`、`ECHOTIDE_SPEECH_KEY`。已保存的语音地址和模型优先于环境变量，仍需在界面选择 API 模式。环境密钥只发送至匹配的地址，未指定环境地址时只绑定默认的 OpenAI 地址。切换供应商后，请重新填写密钥。

API 模式只需要主程序和旁边的 `echotide-voice` 录音程序，Windows 下两者均带 `.exe`。不加载本地模型。上传内容为单声道 16 kHz PCM16 WAV，使用 multipart 字段 `model` 和 `file`，服务返回 JSON，例如 `{"text":"今天的会议改到三点。"}`。听澜不写入录音文件，不保存听写历史。请求超时 40 秒，不跟随重定向，不会自动切换服务商。停止后不会采用迟到的结果，已经发出的数据无法撤回。

## 插件和屏幕助手

- 「插件 → 导入插件」可加载单个 `.rhai` 脚本，也可以在插件目录添加文件后点刷新。新导入的插件默认关闭，核对权限后打开开关，点「试一试」。修改过的插件刷新后需重新启用。详见[插件开发](docs/plugins.md)。
- 「屏幕助手」仅在点「截屏并发送」后，向独立配置的兼容视觉接口发送截图、任务和本轮已执行步骤。默认示例为 `http://127.0.0.1:11434/v1` 与 `qwen2.5vl:3b`。需服务支持 `POST /chat/completions`、JPEG data URL 和 JSON 动作数组。视觉密钥通过匹配的 `ECHOTIDE_API_BASE` 和 `ECHOTIDE_API_KEY` 提供，与听写密钥分开。
- 截图前请关闭敏感内容。Windows 和 macOS 使用主屏，X11 限单显示器，Wayland 使用系统截图门户。macOS 使用临时文件，Wayland 门户可能保留副本。每轮只返回一条回答或一个待确认的操作，最多 8 轮。视觉点击会显示目标局部图，确认后在本机复核画面是否变化，无法保证模型判断正确。

## 开发与打包

使用 Rust 1.95+、平台 C/C++ 构建工具、CMake 和 Python 3。Linux 还需 pkg-config、Fontconfig、XKB 和 ALSA 开发包，如 Debian 的 `libfontconfig1-dev libxkbcommon-dev libasound2-dev`。Windows 建议使用 Visual Studio C++ Build Tools 及 Windows SDK。macOS 使用 Xcode Command Line Tools。

```bash
cargo build --release --workspace --locked
python3 scripts/components.py
cargo test --release --workspace --locked
cargo clippy --release --workspace --all-targets --locked -- -D warnings
```

构建产物位于 `target/release`。组件脚本按 SHA-256 校验模型与运行库，仅使用 API 时可跳过。也可通过 `ECHOTIDE_MODEL` 和 `ECHOTIDE_ORT` 分别指定中文模型目录和可信运行库路径。

```bash
./echotide plugins
./echotide new
./echotide import /path/to/custom.rhai
./echotide plan '页内查找 听澜'  # 打印预览，不执行
./echotide-voice sample.wav --stream
./echotide-voice --mic --stream
./echotide-voice --pcm < sample.s16le
./echotide-voice sample.wav --api  # 读取语音 API 环境变量，上传样本
```

通过命令行直接调用 `--api` 时须显式设置语音地址与模型，文件或 PCM 单次不超过 60 秒。原始 PCM 为 16 kHz、单声道、有符号 16 位小端序。Windows GUI 子系统程序建议通过管道读取命令行输出。

```bash
python3 scripts/package.py linux-x86_64
python3 scripts/package.py windows-x86_64
bash scripts/build-macos.sh
python3 scripts/package.py source
```

[第三方组件](NOTICE.md) · [测试说明](docs/verification.md)
