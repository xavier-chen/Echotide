#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
slint::include_modules!();
mod art;
mod chooser;
mod desktop;
mod host;
#[cfg(target_os = "linux")]
mod portal;
mod screen;
mod settings;
mod tray;

use anyhow::{Context, Result, ensure};
use echotide_core::{Plan, local, vision};
use i_slint_backend_winit::WinitWindowAccessor;
use screen::Frame;
use settings::Settings;
use slint::{ComponentHandle, SharedString, VecModel};
use std::{
    cell::{OnceCell, RefCell},
    env,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

type Ticket = Arc<AtomicBool>;
thread_local! {static APP:OnceCell<App>=const{OnceCell::new()};}
fn with_app(f: impl FnOnce(&App)) {
    APP.with(|cell| {
        if let Some(app) = cell.get() {
            f(app)
        }
    })
}
fn dispatch(f: impl FnOnce(&App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with_app(f));
}
fn deliver(ticket: &Ticket, f: impl FnOnce(&App) + Send + 'static) {
    let id = ticket.clone();
    dispatch(move |app| {
        if !id.load(Ordering::Acquire) {
            f(app)
        }
    })
}

struct App {
    ui: Studio,
    tray: Option<tray::Handle>,
    _keys: Option<tray::Hotkeys>,
    desktop: RefCell<desktop::Desktop>,
    #[cfg(target_os = "linux")]
    portal_keys: RefCell<Option<portal::Session>>,
    settings: RefCell<Settings>,
    pending: RefCell<Option<(Plan, Option<Frame>)>>,
    history: RefCell<Vec<String>>,
    work: RefCell<Ticket>,
    voice: RefCell<Option<Child>>,
}

impl App {
    fn show(&self) {
        if self.ui.get_waves().size().width == 0 {
            self.ui.set_waves(art::waves());
        }
        if let Err(e) = self.ui.show() {
            eprintln!("{e}");
        }
        self.ui.window().with_winit_window(|w| {
            w.set_minimized(false);
            w.focus_window();
        });
    }
    fn sync(&self) {
        let state = self.settings.borrow();
        let ui = &self.ui;
        ui.set_base(state.base.clone().into());
        ui.set_model(state.model.clone().into());
        ui.set_destination(state.base.clone().into());
        let items = state
            .plugins
            .iter()
            .map(|p| Addon {
                name: format!("{}     /     触发词「{}」", p.meta.name, p.meta.trigger).into(),
                details: format!(
                    "权限 · {}    /    {}",
                    p.meta
                        .permissions
                        .iter()
                        .map(|permission| match permission.as_str() {
                            "type" => "输入文字",
                            "open" => "打开网页",
                            "scroll" => "滚动",
                            "key" => "按键",
                            "answer" => "答复",
                            _ => "未知",
                        })
                        .collect::<Vec<_>>()
                        .join("、"),
                    p.meta.about
                )
                .into(),
                enabled: p.enabled,
                example: format!("{} ", p.meta.trigger).into(),
            })
            .collect::<Vec<_>>();
        ui.set_addons(Rc::new(VecModel::from(items)).into());
        ui.set_api(state.speech.api);
        ui.set_remote(state.speech.api);
        ui.set_speech_base(state.speech.base.clone().into());
        ui.set_speech_destination(state.speech.base.clone().into());
        ui.set_speech_model(state.speech.model.clone().into());
        ui.set_has_key(state.speech.token().is_some());
        ui.set_speech_key("".into());
        ui.set_ready(state.speech.ready());
        ui.set_local_ready(settings::ready());
        ui.set_input_enabled(self.desktop.borrow().available());
        if ui.get_page() == 1
            && let Some(message) = state.warnings.first()
        {
            ui.set_note(message.as_str().into());
        }
        let speech = if ui.get_ready() {
            if state.speech.api {
                "已选择语音 API"
            } else {
                "本地语音就绪"
            }
        } else if state.speech.api {
            "请检查语音密钥和录音程序"
        } else {
            "缺少语音组件，文字指令仍可用"
        };
        let tray = if self.tray.is_some() {
            "关闭窗口后保留托盘"
        } else {
            "未检测到托盘，关闭即退出"
        };
        ui.set_status(format!("{speech}    ·    {tray}").into());
    }
    fn inform(&self, title: &str, details: impl ToString) {
        self.ui.set_message(title.into());
        self.ui.set_details(details.to_string().into());
    }
    fn listening(&self, active: bool) {
        if self.ui.get_listening() != active
            && let Some(tray) = &self.tray
        {
            tray::recording(tray, active);
        }
        self.ui.set_listening(active);
    }
    fn stop(&self) {
        self.work.borrow().store(true, Ordering::Release);
        if let Some(mut child) = self.voice.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.listening(false);
        self.ui.set_busy(false);
        self.ui.set_heard(SharedString::new());
    }
    fn clear(&self) {
        self.stop();
        self.pending.take();
        self.ui.set_pending(false);
        self.ui.set_target(slint::Image::default());
        self.ui.set_can_continue(false);
        self.ui.set_note("".into());
        self.inform("", "");
    }
    fn begin(&self) -> Ticket {
        self.clear();
        let ticket = Arc::new(AtomicBool::new(false));
        self.work.replace(ticket.clone());
        self.ui.set_busy(true);
        ticket
    }
    fn fail(&self, e: anyhow::Error) {
        self.clear();
        if self.ui.get_page() == 0 {
            self.inform("未执行", format!("{e:#}"));
        } else {
            self.ui.set_note(e.to_string().into());
        }
        self.show();
    }
    fn preview(&self, plan: Plan, frame: Option<Frame>) {
        self.clear();
        if plan.answer() {
            self.inform(&plan.source, plan.summary());
            return;
        }
        let hint = if plan.actions().iter().any(|a| a.pointer()) {
            "确认后有 3 秒将鼠标移至目标"
        } else {
            "确认后在前一个窗口执行"
        };
        self.inform(&format!("{}   ·   {hint}", plan.source), plan.summary());
        if !self.desktop.borrow().available()
            && !matches!(plan.actions(), [echotide_core::Action::Open { .. }])
        {
            self.inform("Wayland  ·  请先在设置里授权键鼠", plan.summary());
            return;
        }
        if let (Some(frame), [echotide_core::Action::Click { x, y }]) = (&frame, plan.actions()) {
            self.ui.set_target(frame.detail(*x, *y));
        }
        self.pending.replace(Some((plan, frame)));
        self.ui.set_pending(true);
    }
    fn plan(&self, text: &str, more: bool, speech: bool) -> Result<()> {
        self.clear();
        if !more {
            self.history.borrow_mut().clear();
        }
        ensure!(
            echotide_core::valid_text(text, 360),
            "请先输入一条指令，最多 360 个字符"
        );
        if self.ui.get_mode() == 0 {
            let plan = Plan::new(
                "听写",
                vec![echotide_core::Action::Type { text: text.into() }],
            )?;
            self.preview(plan, None);
            return Ok(());
        }
        if !self.ui.get_screen() {
            match local(text, &self.settings.borrow().plugins)? {
                Some(plan) => self.preview(plan, None),
                None if speech => self.inform("未匹配到指令   ·   可以修改后重试", text),
                None => self.inform(
                    "没有匹配的本地指令",
                    "试试「向下滚动」「全选」「输入 你好」，也可以切换到屏幕助手。",
                ),
            }
            return Ok(());
        }
        let goal = text.to_owned();
        let history = self.history.borrow().clone();
        let config = self.settings.borrow();
        let (base, model) = (config.base.clone(), config.model.clone());
        vision::endpoint(&base)?;
        let token = settings::token(&base);
        let ticket = self.begin();
        self.ui.hide()?;
        thread::spawn(move || {
            let result = (|| -> Result<_> {
                thread::sleep(Duration::from_millis(480));
                ensure!(!ticket.load(Ordering::Acquire), "已停止");
                let frame = Frame::take()?;
                let jpeg = frame.jpeg()?;
                deliver(&ticket, |app| {
                    app.inform(
                        "屏幕助手正在分析",
                        "已截取一张画面。停止后会忽略返回的结果。",
                    );
                    app.show();
                });
                ensure!(!ticket.load(Ordering::Acquire), "已停止");
                let plan = vision::next(
                    &base,
                    &model,
                    token.as_deref(),
                    &goal,
                    &history,
                    &jpeg,
                    desktop::wayland(),
                )?;
                Ok((plan, frame))
            })();
            deliver(&ticket, move |app| match result {
                Ok((plan, frame)) => app.preview(plan, Some(frame)),
                Err(e) => app.fail(e),
            });
        });
        Ok(())
    }
    fn run(&self) -> Result<()> {
        let (plan, frame) = self.pending.take().context("请先生成操作预览")?;
        let ticket = self.begin();
        self.ui.hide()?;
        let device = self.desktop.borrow().clone();
        thread::spawn(move || {
            let wait = if plan.actions().iter().any(|a| a.pointer()) {
                3000
            } else {
                600
            };
            thread::sleep(Duration::from_millis(wait));
            let result = device.execute(&plan, frame.as_ref(), &ticket);
            deliver(&ticket, move |app| {
                app.clear();
                match result {
                    Ok(()) => {
                        if frame.is_some() {
                            let mut h = app.history.borrow_mut();
                            h.push(plan.summary());
                            let more = h.len() < 8;
                            app.ui.set_can_continue(more);
                            app.inform(
                                "操作已发出",
                                if more {
                                    "点击「再看屏幕」发送新截图，检查结果或规划下一步。"
                                } else {
                                    "已达 8 轮上限。请检查应用中的结果。"
                                },
                            );
                        } else {
                            app.inform("操作已发出", plan.summary());
                            if app.tray.is_some() {
                                return;
                            }
                        }
                        app.show();
                    }
                    Err(e) => app.fail(e),
                }
            });
        });
        Ok(())
    }
    fn voice(&self, id: &str) -> Result<()> {
        if let Some(c) = self.voice.borrow_mut().as_mut() {
            if let Some(mut stdin) = c.stdin.take() {
                let _ = stdin.write_all(b"\n");
            }
            return Ok(());
        }
        if self.ui.get_busy() {
            return Ok(());
        }
        let ui = &self.ui;
        ui.set_page(0);
        if id == "dictate" {
            ui.set_mode(0);
        }
        if id == "control" {
            ui.set_mode(1);
        }
        let speech = self.settings.borrow().speech.clone();
        ensure!(speech.ready(), "请在设置检查语音组件、地址和 API 密钥");
        let focused = ui.window().is_visible()
            && ui
                .window()
                .with_winit_window(|w| w.has_focus())
                .unwrap_or(false);
        let target = if id == "dictate" && !focused && self.desktop.borrow().available() {
            desktop::foreground().ok()
        } else {
            None
        };
        if target.is_none() {
            self.show();
        }
        let ticket = self.begin();
        ui.set_prompt("".into());
        self.listening(true);
        ui.set_heard("正在打开麦克风…".into());
        let mut cmd = Command::new(settings::worker());
        cmd.env_remove("ECHOTIDE_SPEECH_KEY")
            .env_remove("ECHOTIDE_API_KEY");
        cmd.args(["--mic", "--stream"]);
        if speech.api {
            self.inform(
                "语音 API  ·  最长 20 秒",
                format!("结束录音后发送至 {}，点击停止可丢弃录音。", speech.base),
            );
            cmd.arg("--api")
                .env("ECHOTIDE_SPEECH_BASE", &speech.base)
                .env("ECHOTIDE_SPEECH_MODEL", &speech.model);
            if let Some(key) = speech.token() {
                cmd.env("ECHOTIDE_SPEECH_KEY", key);
            }
        } else {
            self.inform(
                "本地识别  ·  最长 20 秒",
                "点击麦克风结束录音，点击停止丢弃录音。",
            );
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pipe = child.stdout.take().unwrap();
        let errors = child.stderr.take().unwrap();
        self.voice.replace(Some(child));
        thread::spawn(move || {
            let stderr = thread::spawn(move || {
                BufReader::new(errors)
                    .lines()
                    .map_while(Result::ok)
                    .last()
                    .unwrap_or_default()
            });
            let mut text = String::new();
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if line == "listening" {
                    deliver(&ticket, |a| a.ui.set_heard("".into()));
                } else if line == "transcribing" {
                    deliver(&ticket, |a| {
                        a.listening(false);
                        a.inform("正在转写", "已结束录音，正在等待语音 API 返回文字。");
                    });
                } else if let Some(t) = line.strip_prefix("partial\t") {
                    let value = t.to_string();
                    deliver(&ticket, move |a| {
                        a.ui.set_heard(value.clone().into());
                        a.ui.set_prompt(value.into());
                    });
                } else if let Some(t) = line.strip_prefix("final\t") {
                    text = t.into();
                }
            }
            let error = stderr.join().unwrap_or_default();
            deliver(&ticket, move |app| {
                let ok = app
                    .voice
                    .take()
                    .and_then(|mut c| c.wait().ok())
                    .is_some_and(|s| s.success());
                app.clear();
                app.ui.set_prompt(text.clone().into());
                if !ok {
                    app.inform(
                        "转写失败",
                        if error.is_empty() {
                            "请检查麦克风、语音引擎和网络".into()
                        } else {
                            error
                        },
                    );
                } else if text.is_empty() {
                    app.inform("没有听清", "请靠近麦克风再试一次。");
                } else if let Some(target) = target {
                    app.insert(text, target);
                    return;
                } else if app.ui.get_screen() {
                    app.inform("转写完成", "检查文字后，点击「截屏并发送」继续。");
                } else if app.ui.get_mode() == 0 {
                    app.inform("听写完成   ·   可以校对、复制或预览输入", text);
                } else if let Err(e) = app.plan(&text, false, true) {
                    app.fail(e);
                }
                app.show();
            });
        });
        Ok(())
    }
    fn insert(&self, text: String, target: desktop::Target) {
        let ticket = self.begin();
        let device = self.desktop.borrow().clone();
        thread::spawn(move || {
            // Allow release of the stop hotkey before generating any keystrokes.
            thread::sleep(Duration::from_millis(260));
            let result = device.dictate(&text, target, &ticket);
            deliver(&ticket, move |app| {
                app.clear();
                if let Err(e) = result {
                    app.fail(e);
                } else {
                    app.ui.set_prompt("".into());
                    app.inform("听写完成", "已向前台应用发送文字。");
                }
            });
        });
    }
    fn guide(&self) {
        let body = if desktop::wayland() {
            "在设置中分别授权快捷键和键鼠。按系统分配的听写键开始，再按一次结束。请保持目标输入框不变，Wayland 无法核对窗口。"
        } else if cfg!(target_os = "macos") {
            "在输入框按 ⌘ Shift Space 听写，再按结束。⌘ Shift K 说指令，⌘ Shift Return 确认，⌘ Shift Esc 停止。"
        } else {
            "在输入框按 Ctrl Alt Space 听写，再按结束。Ctrl Alt K 说指令，Ctrl Alt Enter 确认，Ctrl Alt Esc 停止。"
        };
        self.inform("听写只输入文字，语音指令需要确认", body);
    }

    #[cfg(target_os = "linux")]
    fn authorize(&self, shortcuts: bool) {
        if self.ui.get_requesting() {
            return;
        }
        let existing = if shortcuts {
            self.portal_keys.take()
        } else {
            self.desktop.borrow_mut().remote.take()
        };
        if let Some(session) = existing {
            self.ui.set_bound(self.portal_keys.borrow().is_some());
            self.ui.set_input_enabled(self.desktop.borrow().available());
            self.ui.set_note("已断开授权会话".into());
            thread::spawn(move || session.close());
            return;
        }
        self.ui.set_requesting(true);
        self.ui.set_note("请在系统对话框中选择要授予的权限".into());
        thread::spawn(move || {
            let session = match portal::Session::connect(shortcuts) {
                Ok(session) => session,
                Err(e) => {
                    dispatch(move |app| {
                        app.ui.set_requesting(false);
                        app.ui.set_note(format!("授权未完成 · {e}").into());
                    });
                    return;
                }
            };
            let current = session.clone();
            dispatch(move |app| {
                app.ui.set_requesting(false);
                if shortcuts {
                    app.portal_keys.replace(Some(current));
                    app.ui.set_bound(true);
                    app.ui.set_note("快捷键已连接，组合键以系统分配为准".into());
                } else {
                    app.desktop.borrow_mut().remote = Some(current);
                    app.ui.set_input_enabled(true);
                    app.ui.set_note("键鼠已连接，听写时请保持输入框不变".into());
                }
            });
            let _ = session.monitor(shortcuts);
            dispatch(move |app| {
                if shortcuts
                    && app
                        .portal_keys
                        .borrow()
                        .as_ref()
                        .is_some_and(|s| s.same(&session))
                {
                    app.portal_keys.take();
                    app.ui.set_bound(false);
                } else if !shortcuts
                    && app
                        .desktop
                        .borrow()
                        .remote
                        .as_ref()
                        .is_some_and(|s| s.same(&session))
                {
                    app.desktop.borrow_mut().remote = None;
                    app.ui.set_input_enabled(false);
                } else {
                    return;
                }
                app.ui.set_note("系统已结束授权会话".into());
            });
        });
    }
    fn import(&self) {
        if self.ui.get_requesting() {
            return;
        }
        self.ui.set_requesting(true);
        thread::spawn(|| {
            let path = chooser::choose_plugin();
            dispatch(move |app| {
                app.ui.set_requesting(false);
                let result = path.and_then(|p| app.settings.borrow_mut().import(&p));
                match result {
                    Ok(name) => {
                        app.sync();
                        app.ui
                            .set_note(format!("已导入「{name}」，请核对权限后启用").into());
                    }
                    Err(e) => app.ui.set_note(format!("未导入 · {e}").into()),
                }
            });
        });
    }
    fn command(&self, id: &str) {
        if let Err(e) = self.handle(id) {
            self.fail(e);
        }
    }
    fn handle(&self, id: &str) -> Result<()> {
        let ui = &self.ui;
        match id {
            "copied" => ui.set_note("已请求复制文字，请在目标窗口粘贴".into()),
            "quit" => {
                self.stop();
                slint::quit_event_loop()?;
            }
            "hide" => {
                self.clear();
                ui.set_speech_key("".into());
                ui.set_prompt("".into());
                self.history.borrow_mut().clear();
                if self.tray.is_some() {
                    ui.hide()?;
                } else {
                    slint::quit_event_loop()?;
                }
            }
            "minimize" => {
                ui.window().with_winit_window(|w| w.set_minimized(true));
            }
            "open" | "plugins" | "settings" => {
                if ui.get_busy() && !ui.window().is_visible() {
                    // Opening the panel changes the destination of any pending input.
                    self.clear();
                    ui.set_prompt("".into());
                }
                if !ui.get_busy() {
                    ui.set_page(match id {
                        "plugins" => 1,
                        "settings" => 2,
                        _ => 0,
                    });
                    self.clear();
                    self.sync();
                }
                self.show();
            }
            "tab" => {
                self.clear();
                self.sync();
            }
            "cancel" => {
                let was = ui.get_busy() && self.tray.is_none() && self.voice.borrow().is_none();
                self.clear();
                ui.set_prompt("".into());
                if was {
                    self.show();
                }
            }
            "edit" | "reset" => self.clear(),
            "voice" | "dictate" | "control" => self.voice(id)?,
            "guide" => self.guide(),
            "import" => self.import(),
            #[cfg(target_os = "linux")]
            "keys" | "devices" if desktop::wayland() => self.authorize(id == "keys"),
            "confirm" if ui.get_pending() && ui.window().is_visible() => self.run()?,
            "plan" | "continue" => {
                if !ui.get_busy() {
                    self.plan(ui.get_prompt().trim(), id == "continue", false)?;
                }
            }
            "run" => self.run()?,
            "folder" => open::that(&self.settings.borrow().folder)?,
            "models" => open::that(settings::root())?,
            "save" => {
                let speech = self.settings.borrow().speech.edit(
                    ui.get_api(),
                    ui.get_speech_base().as_str(),
                    ui.get_speech_model().as_str(),
                    ui.get_speech_key().as_str(),
                )?;
                self.settings.borrow_mut().save(
                    ui.get_base().trim(),
                    ui.get_model().trim(),
                    speech,
                )?;
                self.sync();
                ui.set_note("设置已保存".into());
            }
            "new" | "reload" => {
                let mut settings = self.settings.borrow_mut();
                let message = if id == "new" {
                    let file = settings.scaffold()?;
                    format!(
                        "已创建 {}，编辑后刷新并启用",
                        file.file_name().unwrap().to_string_lossy()
                    )
                } else {
                    "插件列表已刷新".to_string()
                };
                settings.reload()?;
                if id == "new" {
                    open::that(&settings.folder)?;
                }
                drop(settings);
                self.sync();
                ui.set_note(settings_warning(self, &message).into());
            }
            _ => {}
        }
        Ok(())
    }
}

fn settings_warning(app: &App, fallback: &str) -> String {
    app.settings
        .borrow()
        .warnings
        .first()
        .cloned()
        .unwrap_or_else(|| fallback.into())
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let arg = args.next().unwrap_or_default();
    if arg == "--help" || arg == "-h" {
        println!(
            "听澜 · Echotide\nechotide [--tray]\nechotide plan <command>\nechotide plugins\nechotide new\nechotide import <file.rhai>\nechotide-voice <wav | --mic | --pcm> [--stream] [--api]"
        );
        return Ok(());
    }
    match arg.as_str() {
        "import" => {
            let path = args.next().context("请指定 .rhai 插件文件")?;
            println!(
                "已导入「{}」，请在插件页刷新并启用",
                Settings::load()?.import(std::path::Path::new(&path))?
            );
            return Ok(());
        }
        "plugins" => {
            for p in Settings::load()?.plugins {
                println!(
                    "{}  {}  {}",
                    if p.enabled { "+" } else { "-" },
                    p.id,
                    p.meta.trigger
                )
            }
            return Ok(());
        }
        "new" => {
            println!("{}", Settings::load()?.scaffold()?.display());
            return Ok(());
        }
        "plan" => {
            let p = local(
                &args.collect::<Vec<_>>().join(" "),
                &Settings::load()?.plugins,
            )?
            .context("没有匹配的本地指令")?;
            println!("{}", serde_json::to_string_pretty(&p)?);
            return Ok(());
        }
        "" | "--tray" => {}
        _ => anyhow::bail!("使用 echotide --help 查看命令"),
    }
    let dir = Settings::directory()?;
    std::fs::create_dir_all(&dir)?;
    let lock = std::fs::File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("app.lock"))?;
    lock.try_lock().context("听澜已运行，请从托盘打开")?;

    host::run(arg == "--tray")
}

fn init_panel(hidden: bool) -> Result<()> {
    let state = Settings::load()?;
    let tray = tray::start()
        .map_err(|e| eprintln!("托盘不可用，使用窗口模式 · {e}"))
        .ok();
    let hidden = hidden && tray.is_some();
    let keys = tray::hotkeys();
    let ui = Studio::new()?;
    ui.set_read_only(desktop::wayland());
    let tips = |command: bool| {
        if desktop::wayland() {
            "Wayland  ·  可在设置中授权快捷键和键鼠"
        } else if !keys
            .as_ref()
            .is_some_and(|k| if command { k.control } else { k.dictate })
        {
            "快捷键不可用，请使用麦克风或托盘"
        } else if cfg!(target_os = "macos") {
            if command {
                "⌘ + Shift + K  进入语音指令"
            } else {
                "在其他应用按 ⌘ + Shift + Space 直接输入"
            }
        } else if command {
            "Ctrl + Alt + K  进入语音指令"
        } else {
            "在其他应用按 Ctrl + Alt + Space 直接输入"
        }
    };
    ui.set_shortcut(tips(false).into());
    ui.set_control_shortcut(tips(true).into());
    ui.on_command(|id| with_app(|app| app.command(id.as_str())));
    ui.on_toggle(|i| {
        with_app(|app| {
            let result = app.settings.borrow_mut().toggle(i as usize);
            if let Err(e) = result {
                app.fail(e);
            } else {
                app.sync();
                app.ui
                    .set_note(settings_warning(app, "插件偏好已保存").into());
            }
        })
    });
    ui.window().on_close_requested(|| {
        with_app(|app| app.command("hide"));
        slint::CloseRequestResponse::KeepWindowShown
    });
    let app = App {
        ui,
        tray,
        _keys: keys,
        desktop: RefCell::default(),
        #[cfg(target_os = "linux")]
        portal_keys: RefCell::default(),
        settings: RefCell::new(state),
        pending: RefCell::default(),
        history: RefCell::default(),
        voice: RefCell::default(),
        work: RefCell::default(),
    };
    app.sync();
    APP.with(|cell| {
        let _ = cell.set(app);
    });
    if !hidden {
        with_app(App::show);
    }
    Ok(())
}
