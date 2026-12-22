use crate::host::send;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};

pub struct Hotkeys {
    _manager: GlobalHotKeyManager,
    pub dictate: bool,
    pub control: bool,
}
pub fn hotkeys() -> Option<Hotkeys> {
    if crate::desktop::wayland() {
        return None;
    }
    let manager = GlobalHotKeyManager::new().ok()?;
    let modifiers = if cfg!(target_os = "macos") {
        Modifiers::SUPER | Modifiers::SHIFT
    } else {
        Modifiers::CONTROL | Modifiers::ALT
    };
    let mut keys = vec![];
    for (code, id) in [
        (Code::Space, "dictate"),
        (Code::KeyK, "control"),
        (Code::Escape, "cancel"),
        (Code::Enter, "confirm"),
    ] {
        let key = HotKey::new(Some(modifiers), code);
        if manager.register(key).is_ok() {
            keys.push((key.id(), id));
        }
    }
    let dictate = keys.iter().any(|k| k.1 == "dictate");
    let control = keys.iter().any(|k| k.1 == "control");
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed
            && let Some((_, id)) = keys.iter().find(|k| k.0 == e.id)
        {
            send(id);
        }
    }));
    Some(Hotkeys {
        _manager: manager,
        dictate,
        control,
    })
}

const MENU: [(&str, &str); 7] = [
    ("open", "听澜 · 工作台"),
    ("dictate", "听写到光标"),
    ("control", "语音指令"),
    ("cancel", "停止任务"),
    ("plugins", "插件管理"),
    ("settings", "偏好设置"),
    ("quit", "退出听澜"),
];
#[cfg(target_os = "linux")]
pub type Handle = ksni::blocking::Handle<Indicator>;
#[cfg(not(target_os = "linux"))]
pub type Handle = tray_icon::TrayIcon;

pub fn recording(handle: &Handle, active: bool) {
    let mut data = icon();
    if active {
        for (i, p) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i % 48) as i32 - 36;
            let y = (i / 48) as i32 - 12;
            if x * x + y * y < 121 {
                *p = if x * x + y * y < 81 {
                    [255, 65, 87, 255]
                } else {
                    [255; 4]
                };
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for p in data.as_chunks_mut::<4>().0 {
            p.rotate_right(1);
        }
        handle.update(|tray| {
            tray.0 = data;
            tray.1 = active;
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Ok(icon) = tray_icon::Icon::from_rgba(data, 48, 48) {
            let _ = handle.set_icon(Some(icon));
        }
        let _ = handle.set_tooltip(Some(if active {
            "听澜 · 正在录音"
        } else {
            "听澜 · Echotide"
        }));
    }
}

pub fn icon() -> Vec<u8> {
    include_bytes!(concat!(env!("OUT_DIR"), "/mark.rgba")).to_vec()
}

#[cfg(target_os = "linux")]
pub struct Indicator(pub Vec<u8>, bool);
#[cfg(target_os = "linux")]
impl ksni::Tray for Indicator {
    fn id(&self) -> String {
        "echotide".into()
    }
    fn title(&self) -> String {
        if self.1 {
            "听澜 · 正在录音"
        } else {
            "听澜 · Echotide"
        }
        .into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![ksni::Icon {
            width: 48,
            height: 48,
            data: self.0.clone(),
        }]
    }
    fn activate(&mut self, _: i32, _: i32) {
        send("open");
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        MENU.into_iter()
            .map(|(id, label)| {
                ksni::menu::StandardItem {
                    label: if self.1 && matches!(id, "dictate" | "control") {
                        "结束录音".into()
                    } else {
                        label.to_owned()
                    },
                    activate: Box::new(move |_| send(id)),
                    ..Default::default()
                }
                .into()
            })
            .collect()
    }
}

#[cfg(target_os = "linux")]
pub fn start() -> anyhow::Result<ksni::blocking::Handle<Indicator>> {
    use ksni::blocking::TrayMethods;
    let mut data = icon();
    for p in data.as_chunks_mut::<4>().0 {
        p.rotate_right(1);
    }
    Ok(Indicator(data, false).spawn()?)
}
#[cfg(not(target_os = "linux"))]
pub fn start() -> anyhow::Result<tray_icon::TrayIcon> {
    use tray_icon::{
        Icon, TrayIconBuilder,
        menu::{Menu, MenuEvent, MenuItem},
    };
    let menu = Menu::new();
    for (id, title) in MENU {
        menu.append(&MenuItem::with_id(id, title, true, None))?;
    }
    MenuEvent::set_event_handler(Some(|e: MenuEvent| {
        if let Some((id, _)) = MENU.iter().find(|(id, _)| *id == e.id.0) {
            send(id);
        }
    }));
    let ico = Icon::from_rgba(icon(), 48, 48)?;
    Ok(TrayIconBuilder::new()
        .with_tooltip("听澜 · Echotide")
        .with_icon(ico)
        .with_menu(Box::new(menu))
        .build()?)
}
