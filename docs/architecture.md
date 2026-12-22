# 软件结构

听澜把“听懂一句话”和“操作桌面”分开。语音库可以独立编译运行。桌面应用只认识转写文本和经过校验的操作计划，不链接语音模型。

```text
托盘和面板  echotide
  ├── 快捷键 / 菜单 / 工作台
  ├── echotide-voice --mic --stream [--api]    一句话后退出
  │     └── CPAL → 单声道重采样 → 离线模型或语音 API
  ├── 全局听写 → 校验单行文字和输入目标 → 输入文字
  ├── 工作台听写 → 校对 / 复制 / 预览输入
  └── 语音指令 / 插件 / 用户发起的屏幕助手
        └── Plan → 答复或预览 → 用户确认 → 执行
```

| 边界 | 实现位置 | 主要职责 |
| --- | --- | --- |
| 生命周期 | `src/host.rs`、`src/tray.rs` | 系统托盘、快捷键、单面板管理和进程回收。Linux 通过 ksni，Windows 与 macOS 通过 tray-icon。 |
| 展示 | `ui/`、`src/art.rs`、`src/main.rs` | Slint 软件渲染、矢量图标、波形图、任务状态、操作预览和用户确认。 |
| 动作协议 | `core/src/lib.rs` | 中文与英文短语匹配，校验动作类型、参数长度、坐标、URL 和动作组合。 |
| 扩展 | `core/src/plugins.rs`、`plugins/` | 发现脚本、解析清单、检查权限、限制脚本资源。`src/chooser.rs` 调用系统文件选择器。 |
| 屏幕 | `core/src/vision.rs`、`src/screen.rs`、`src/portal.rs` | 主屏截图或系统授权截图、长边限制 1280 像素、请求与响应解析、点击局部图和画面变化检查。 |
| 桌面适配 | `src/desktop.rs`、`src/portal.rs` | 原生键鼠事件、Wayland 门户会话和系统浏览器调用。直接听写与指令执行使用独立入口。 |
| 语音 | `voice/src/{audio,lib,main,api}.rs` | 独立 Rust 库、流式推理、音频转换、录音及命令行。 |
| 配置 | `src/settings.rs`、`common/components.rs` | 用户配置和插件目录、动态库和模型定位。 |

## 生命周期和资源

主进程对用户配置目录的 `app.lock` 持有文件锁。托盘、快捷键和 Slint 共用一条主事件循环。关掉面板时清空文本和操作预览，保留已配置的会话密钥及授权。没有托盘宿主时关闭即退出。录音进程通过标准输出发送 `listening`、`partial`、`transcribing` 和 `final` 事件。取消时终止子进程并等待回收。

网络和推理不在 GUI 线程上等待。每个任务持有一个取消标志，迟到的结果在更新界面前再次校验。HTTP 请求超时为 40 秒，禁止重定向。停止不能撤回已经发出的数据或操作。

## 转写与目标

- `--api` 模式在内存中将采样编码为 WAV。只提交模型和音频，语音接口与视觉接口独立校验。录音过程中没有检测到人声时不会上传。API 返回值只读取单个字符串 `text`，换行、制表符转成空格，拒绝其他控制字符和超过 2048 字的结果。
- 全局听写不会进入动作匹配器。X11 记录焦点窗口 ID，Windows 记录前台窗口句柄，macOS 记录前台应用 PID。发出文字前再次核对，不匹配时保留结果。Wayland 由用户授权后输入，无法进行同等的目标检查。
- Linux 通过剪贴板和粘贴快捷键发送 Unicode，Windows 和 macOS 调用 Enigo 的文字接口。Wayland 使用独立的 GlobalShortcuts 与 RemoteDesktop 会话。只请求键盘和指针，不持久化恢复令牌，不绑定屏幕共享。屏幕答疑继续使用单独的 Screenshot 门户。

## 语音引擎

Rust 实现输入转换、能量端点检测、模型接口检查、分块推理、缓存传递、贪心 CTC 和字节级 BPE 解码。`kaldi-fbank` 提供在线 80 维特征，`ort` 动态加载原生 ONNX Runtime CPU 执行器。没有依赖 sherpa-onnx C++ 运行库。原生执行器和模型权重是外部组件。

每次送 77 帧，推进 64 帧。根据图的输入及输出名称验证并接续 74 个状态张量。解码跨块保留前一符号，暂存末尾不完整的中文字符，结束时补静音。模型使用两个算子内线程、一个算子间线程并关闭忙等。麦克风以 20 毫秒为单位检查能量，连续 4 帧过阈值后才检测连续 45 帧的安静段。背景噪声和说话音量可能影响端点判断。

独立库示例，调用方每次传入归一化后的 16 kHz 单声道浮点采样。

```rust
use std::path::Path;
use echotide_voice::Recognizer;

fn transcribe(runtime: &Path, model: &Path, samples: &[f32]) -> anyhow::Result<String> {
    let mut engine = Recognizer::open(runtime, model)?;
    for chunk in samples.chunks(1_600) {
        if let Some(text) = engine.push(chunk)? {
            eprintln!("{text}");
        }
    }
    engine.finish()
}
```

## 规划与执行

本地匹配优先，再查找唯一启用且触发词匹配的插件。屏幕模式只在用户提交后请求模型。视觉输出示例为 `[{"op":"click","x":500,"y":500}]`，坐标为相对截图的千分比。答疑可返回 `[{"op":"answer","text":"搜索框在右上角"}]`。不支持的字段和动作一律返回错误。Wayland 只接受视觉答复。

确认视觉操作后，程序会隐藏面板并在本地复核画面尺寸、稀疏采样点和点击目标邻域。变化过大时拒绝操作。这个检查无法识别全部焦点变化，不能保证应用收到输入。本地快捷键依赖前台焦点，不会为校验而截屏。应用不运行由脚本或模型提供的 Shell 命令。新增动作时，需同时更新数据校验、预览、来源权限、平台实现及测试。
