use crate::screen::{Frame, pixel};
use anyhow::{Result, bail, ensure};
use echotide_core::{Action, Plan};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::Duration,
};

pub fn wayland() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland"))
}
#[derive(Clone, Default)]
pub struct Desktop {
    #[cfg(target_os = "linux")]
    pub remote: Option<crate::portal::Session>,
}

impl Desktop {
    pub fn available(&self) -> bool {
        #[cfg(target_os = "linux")]
        if wayland() {
            return self.remote.is_some();
        }
        true
    }

    fn device(&self) -> Result<Device> {
        #[cfg(target_os = "linux")]
        if wayland() {
            return self
                .remote
                .clone()
                .map(Device::Portal)
                .ok_or_else(|| anyhow::anyhow!("请先在设置里授权 Wayland 键鼠操作"));
        }
        Ok(Device::Native(Box::new(Enigo::new(&Settings::default())?)))
    }

    pub fn execute(
        &self,
        plan: &Plan,
        expected: Option<&Frame>,
        cancel: &AtomicBool,
    ) -> Result<()> {
        if let [Action::Open { url }] = plan.actions() {
            ensure!(!cancel.load(Ordering::Acquire), "已停止");
            open::that(url)?;
            return Ok(());
        }
        if let Some(reference) = expected {
            let target = match plan.actions()[0] {
                Action::Click { x, y } => Some((x, y)),
                _ => None,
            };
            reference.check(&Frame::take()?, target)?;
        }
        let mut io = self.device()?;
        for (i, action) in plan.actions().iter().enumerate() {
            if i > 0 {
                sleep(Duration::from_millis(160));
            }
            ensure!(!cancel.load(Ordering::Acquire), "已停止");
            match action {
                Action::Type { text } => io.text(text, None, cancel)?,
                Action::Key { key } => shortcut(&mut io, key)?,
                Action::Scroll { lines } => match &mut io {
                    Device::Native(e) => e.scroll(*lines, Axis::Vertical)?,
                    #[cfg(target_os = "linux")]
                    Device::Portal(s) => s.scroll(*lines)?,
                },
                Action::Move { dx, dy } => match &mut io {
                    Device::Native(e) => e.move_mouse(*dx, *dy, Coordinate::Rel)?,
                    #[cfg(target_os = "linux")]
                    Device::Portal(s) => s.motion(*dx, *dy)?,
                },
                Action::Pointer { button } => {
                    use echotide_core::Pointer;
                    io.click(*button == Pointer::Right)?;
                    if *button == Pointer::Double {
                        sleep(Duration::from_millis(80));
                        ensure!(!cancel.load(Ordering::Acquire), "已停止");
                        io.click(false)?;
                    }
                }
                Action::Click { x, y } => {
                    ensure!(expected.is_some(), "单击操作必须关联截图");
                    let e = match &mut io {
                        Device::Native(e) => e,
                        #[cfg(target_os = "linux")]
                        Device::Portal(_) => bail!("Wayland 只支持屏幕答疑"),
                    };
                    let (w, h) = e.main_display()?;
                    ensure!(w > 0 && h > 0, "无效的显示器");
                    let (x, y) = pixel((w as u32, h as u32), *x, *y);
                    e.move_mouse(x as i32, y as i32, Coordinate::Abs)?;
                    io.click(false)?;
                }
                _ => bail!("不支持的操作"),
            }
        }
        Ok(())
    }

    pub fn dictate(&self, text: &str, target: Target, cancel: &AtomicBool) -> Result<()> {
        ensure!(echotide_core::valid_text(text, 2048), "听写内容无效");
        self.device()?.text(text, Some(target), cancel)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Window(u64),
    #[cfg(target_os = "linux")]
    Compositor,
}
pub fn foreground() -> Result<Target> {
    #[cfg(target_os = "linux")]
    let id = {
        use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
        if wayland() {
            return Ok(Target::Compositor);
        }
        let (conn, n) = x11rb::connect(None)?;
        let focus = conn.get_input_focus()?.reply()?.focus;
        ensure!(
            focus > 1 && focus != conn.setup().roots[n].root,
            "请先将光标放在输入框内"
        );
        u64::from(focus)
    };
    #[cfg(windows)]
    // GetForegroundWindow returns a borrowed handle. Keep only its identity.
    let id = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as usize as u64
    };
    #[cfg(target_os = "macos")]
    let id = objc2_app_kit::NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
        .unwrap_or_default()
        .max(0) as u64;
    ensure!(id != 0, "无法确定前台窗口");
    Ok(Target::Window(id))
}

enum Device {
    Native(Box<Enigo>),
    #[cfg(target_os = "linux")]
    Portal(crate::portal::Session),
}
impl Device {
    fn key(&mut self, key: Key, d: Direction) -> Result<()> {
        match self {
            Self::Native(e) => e.key(key, d)?,
            #[cfg(target_os = "linux")]
            Self::Portal(s) => match d {
                Direction::Press => s.key(key, true)?,
                Direction::Release => s.key(key, false)?,
                Direction::Click => {
                    s.key(key, true)?;
                    s.key(key, false)?;
                }
            },
        }
        Ok(())
    }
    fn click(&mut self, right: bool) -> Result<()> {
        match self {
            Self::Native(e) => e.button(
                if right { Button::Right } else { Button::Left },
                Direction::Click,
            )?,
            #[cfg(target_os = "linux")]
            Self::Portal(s) => s.click(right)?,
        }
        Ok(())
    }
    fn text(&mut self, text: &str, target: Option<Target>, cancel: &AtomicBool) -> Result<()> {
        let check = || -> Result<()> {
            ensure!(!cancel.load(Ordering::Acquire), "已停止");
            if let Some(t) = target {
                ensure!(
                    foreground().is_ok_and(|now| now == t),
                    "前台窗口已改变，文字保留在工作台"
                );
            }
            Ok(())
        };
        check()?;
        #[cfg(not(target_os = "linux"))]
        {
            let Self::Native(e) = self;
            e.text(text)?;
            Ok(())
        }
        #[cfg(target_os = "linux")]
        {
            // Use one paste for Unicode. Restore plain text only while we still own the value.
            let mut clip = arboard::Clipboard::new()?;
            let old = clip.get_text().ok();
            check()?;
            clip.set_text(text)?;
            sleep(Duration::from_millis(100));
            let result = check().and_then(|_| {
                ensure!(
                    clip.get_text()?.as_str() == text,
                    "剪贴板已改变，已停止粘贴"
                );
                shortcut(self, "paste")
            });
            sleep(Duration::from_millis(450));
            if let Some(old) = old
                && clip.get_text().is_ok_and(|s| s == text)
            {
                let _ = clip.set_text(old);
            }
            result
        }
    }
}
fn shortcut(io: &mut Device, name: &str) -> Result<()> {
    let cmd = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    let (mods, key): (Vec<Key>, Key) = match name {
        "next_tab" => (vec![Key::Control], Key::Tab),
        "prev_tab" => (vec![Key::Control, Key::Shift], Key::Tab),
        "page_up" => (vec![], Key::PageUp),
        "page_down" => (vec![], Key::PageDown),
        "home" => (vec![], Key::Home),
        "end" => (vec![], Key::End),
        "tab" => (vec![], Key::Tab),
        "enter" => (vec![], Key::Return),
        "backspace" => (vec![], Key::Backspace),
        "space" => (vec![], Key::Space),
        "left" => (vec![], Key::LeftArrow),
        "right" => (vec![], Key::RightArrow),
        "up" => (vec![], Key::UpArrow),
        "down" => (vec![], Key::DownArrow),
        "escape" => (vec![], Key::Escape),
        other => (
            vec![cmd],
            Key::Unicode(match other {
                "copy" => 'c',
                "paste" => 'v',
                "select_all" => 'a',
                "undo" => 'z',
                "find" => 'f',
                "new_tab" => 't',
                "reload" => 'r',
                "zoom_in" => '=',
                "zoom_out" => '-',
                _ => bail!("未知快捷键"),
            }),
        ),
    };
    let mut held = vec![];
    let result = (|| -> Result<()> {
        for modifier in mods {
            io.key(modifier, Direction::Press)?;
            held.push(modifier);
        }
        io.key(key, Direction::Click)?;
        Ok(())
    })();
    for m in held.into_iter().rev() {
        let _ = io.key(m, Direction::Release);
    }
    result
}
