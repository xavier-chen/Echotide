# 验证记录 · Echotide 0.2.0

## 构建与自动检查

在 Linux x86-64 主机编译 Rust 工作区。通过 `cargo fmt --all -- --check`、Clippy（所有目标，警告视为错误）、18 项工作区测试以及关闭麦克风特性后的 7 项语音子项目测试。命令如下。

```bash
cargo fmt --all -- --check
cargo clippy --release --workspace --all-targets --locked -- -D warnings
cargo test --release --workspace --locked
cargo test --release --locked -p echotide-voice --no-default-features
```

测试覆盖模型字节解码、混音重采样、静音端点、指令匹配和动作边界、插件权限和内容变更、密钥持久化检查、截图变化、视觉接口和音频接口。音频测试在本机回环地址解析 HTTP 请求并验证路径、鉴权、模型、WAV 采样和响应处理，包含重定向、鉴权失败、限流和服务错误。

## 桌面验证

- **Linux X11**　在隔离的 Xvfb 和 D-Bus 会话模拟 StatusNotifierWatcher。确认仅托盘启动不显示面板，菜单激活可打开，关闭后保留托盘。虚拟 ALSA 设备按时间送入示例语音，本地模拟服务收到 16 kHz WAV。用全局听写键触发后，独立 GTK 输入框收到「复制」两个汉字。录音途中取消未发出请求，焦点丢失时转写留在面板。语音指令经确认后向 GTK 窗口发送了单击和回车。
- **插件**　通过模拟文件选择器导入「会议主题」脚本，验证默认关闭、启用和重新加载。输入「会议 项目例会」得到「【会议】项目例会」文字动作。单元测试另行验证同名拒绝、脚本语法错误和内容被替换时停用。
- **Wayland**　在独立 D-Bus 会话中模拟 GlobalShortcuts 和 RemoteDesktop，验证会话创建、按键绑定、键盘与指针授权、激活事件、粘贴组合键、鼠标相对移动和关闭会话。没有使用真实合成器授权，原生应用的焦点与剪贴板桥接仍需真机验证。
- **Windows x64**　交叉编译生成 PE32+ 主程序及语音程序，检查资源与 DLL 导入。未在 Windows 上运行，便携包未经签名。
- **macOS**　在 [GitHub Actions](https://github.com/xavier-chen/Echotide/actions/runs/51007688128) 的 Apple Silicon 和 Intel 构建机上分别从 `v0.2.0` 编译并执行工作区测试。解压 ZIP 后检查架构、应用清单和临时签名，运行 `echotide --help` 与 `echotide plan "scroll down"`，并向 `echotide-voice --pcm --stream` 传入一秒静音，验证离线推理库和模型可加载。应用清单的最低系统版本为 13.0，随附的 ONNX Runtime 动态库要求 13.4，因此完整安装包按 macOS 13.4+ 发布。未进行交互式图形界面、麦克风、辅助功能授权或真实屏幕录制测试。两个应用包均未经 Apple 公证。

未使用真实麦克风、付费转写服务或远程视觉模型。上述验证不衡量识别准确率或外部服务可用性。

## 复测

Linux 下安装 Xvfb、dbus-run-session、libXtst、Python 3、PyGObject 和 GTK 3。以下脚本仅在新建的虚拟 X11 显示和会话总线上运行，向临时目录中的主程序提供固定文字结果，不访问麦克风。它验证听写、取消、切换窗口、确认后单击与回车。

```bash
python3 tests/linux_input.py target/release/echotide
```

离线识别可从[模型样本目录](https://huggingface.co/csukuangfj/sherpa-onnx-streaming-zipformer-small-ctc-zh-int8-2025-04-01/tree/main/test_wavs)下载 `0.wav` 和 `1.wav`，在配齐组件后运行以下命令。

```bash
python3 scripts/bench.py target/release/echotide-voice 0.wav 1.wav
```

脚本比较 WAV 与原始 PCM 输出并统计 5 次运行中位耗时。首条样本的本地转写为「对我做了介绍那么我想说的是呢大家如果对我的研究感兴趣呢」。
