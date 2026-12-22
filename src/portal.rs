//! Wayland desktop portals. RemoteDesktop is requested explicitly from Settings,
//! without a screen stream or a persistent restore token.
use anyhow::{Context, Result, ensure};
use futures_lite::{StreamExt, future};
use std::{collections::HashMap, path::PathBuf, time::Duration};
use zbus::{
    Connection, Proxy,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const KEYS: &str = "org.freedesktop.portal.GlobalShortcuts";
const REMOTE: &str = "org.freedesktop.portal.RemoteDesktop";
type Data = HashMap<String, OwnedValue>;
type Options<'a> = HashMap<&'a str, Value<'a>>;

pub fn capture() -> Result<image::RgbImage> {
    let mut result = async_io::block_on(async {
        let proxy = portal("org.freedesktop.portal.Screenshot").await?;
        request(&proxy, Request::Shot).await
    })
    .context("请检查系统的截屏权限和桌面门户服务")?;
    let uri = String::try_from(result.remove("uri").context("截图路径缺失")?)?;
    let path = url::Url::parse(&uri)?
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("需要本机截图文件"))?;
    ensure!(
        path.is_file() && path.metadata()?.len() < 100_000_000,
        "无效的截图文件"
    );
    Ok(image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()?
        .into_rgb8())
}

pub fn choose_plugin() -> Result<PathBuf> {
    let mut result = async_io::block_on(async {
        let proxy = portal("org.freedesktop.portal.FileChooser").await?;
        request(&proxy, Request::File).await
    })?;
    let uris = Vec::<String>::try_from(result.remove("uris").context("未选择文件")?)?;
    url::Url::parse(uris.first().context("未选择文件")?)?
        .to_file_path()
        .map_err(|_| anyhow::anyhow!("需要本机脚本文件"))
}

async fn portal(interface: &'static str) -> Result<Proxy<'static>> {
    Ok(Proxy::new(&Connection::session().await?, SERVICE, ROOT, interface).await?)
}

enum Request<'a> {
    Shot,
    File,
    Create,
    Select(&'a OwnedObjectPath),
    Start(&'a OwnedObjectPath),
    Bind(&'a OwnedObjectPath),
}

async fn request(proxy: &Proxy<'_>, op: Request<'_>) -> Result<Data> {
    let bus = proxy.connection();
    let sender = bus
        .unique_name()
        .context("D-Bus 连接异常")?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    let nonce =
        std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), &sender);
    let token = format!("echotide_{nonce:x}");
    let handle = format!("{ROOT}/request/{sender}/{token}");
    let request = Proxy::new(
        bus,
        SERVICE,
        handle.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await?;
    let mut responses = request.receive_signal("Response").await?;
    let mut opts = Options::from([("handle_token", Value::from(token.as_str()))]);
    let actual: OwnedObjectPath = match op {
        Request::Shot => {
            opts.insert("interactive", Value::from(true));
            proxy.call("Screenshot", &("", opts)).await?
        }
        Request::File => {
            opts.insert(
                "filters",
                Value::from(vec![("听澜插件", vec![(0u32, "*.rhai")])]),
            );
            proxy.call("OpenFile", &("", "导入听澜插件", opts)).await?
        }
        Request::Create => {
            opts.insert("session_handle_token", Value::from(token.as_str()));
            proxy.call("CreateSession", &opts).await?
        }
        Request::Select(session) => {
            opts.insert("types", Value::from(3u32));
            proxy.call("SelectDevices", &(session, opts)).await?
        }
        Request::Start(session) => proxy.call("Start", &(session, "", opts)).await?,
        Request::Bind(session) => {
            let keys = [
                ("dictate", "听澜 · 听写到光标", "CTRL+ALT+space"),
                ("control", "听澜 · 语音指令", "CTRL+ALT+k"),
                ("confirm", "听澜 · 确认指令", "CTRL+ALT+Return"),
                ("cancel", "听澜 · 停止任务", "CTRL+ALT+Escape"),
            ]
            .map(|(id, desc, key)| {
                (
                    id,
                    Options::from([
                        ("description", Value::from(desc)),
                        ("preferred_trigger", Value::from(key)),
                    ]),
                )
            });
            proxy
                .call("BindShortcuts", &(session, keys.to_vec(), "", opts))
                .await?
        }
    };
    ensure!(actual.as_str() == handle, "系统返回了意外的请求标识");
    let reply = future::race(async { responses.next().await }, async {
        async_io::Timer::after(Duration::from_secs(90)).await;
        None
    })
    .await
    .context("系统未响应或授权已超时")?;
    let (code, data): (u32, Data) = reply.body().deserialize()?;
    ensure!(code == 0, "系统请求已取消或被拒绝");
    Ok(data)
}

#[derive(Clone)]
pub struct Session {
    proxy: Proxy<'static>,
    path: OwnedObjectPath,
}
impl Session {
    pub fn connect(shortcuts: bool) -> Result<Self> {
        async_io::block_on(async {
            let proxy = portal(if shortcuts { KEYS } else { REMOTE }).await?;
            let mut result = request(&proxy, Request::Create).await?;
            let handle = result.remove("session_handle").context("系统未返回会话")?;
            let path = OwnedObjectPath::try_from(String::try_from(handle)?)?;
            if shortcuts {
                let mut data = request(&proxy, Request::Bind(&path)).await?;
                let bound = Vec::<(String, Data)>::try_from(
                    data.remove("shortcuts").context("系统未返回快捷键")?,
                )?;
                ensure!(!bound.is_empty(), "系统未分配快捷键");
            } else {
                request(&proxy, Request::Select(&path)).await?;
                let mut start = request(&proxy, Request::Start(&path)).await?;
                let devices = u32::try_from(start.remove("devices").context("未获得键鼠权限")?)?;
                ensure!(devices & 3 == 3, "需要同时授权键盘和指针");
            }
            Ok(Self { proxy, path })
        })
    }

    pub fn monitor(&self, shortcuts: bool) -> Result<()> {
        async_io::block_on(async {
            let session = Proxy::new(
                self.proxy.connection(),
                SERVICE,
                self.path.as_str(),
                "org.freedesktop.portal.Session",
            )
            .await?;
            let mut closed = session.receive_signal("Closed").await?;
            let wait = async {
                closed.next().await;
                Ok(())
            };
            if !shortcuts {
                return wait.await;
            }
            let mut events = self.proxy.receive_signal("Activated").await?;
            future::race(wait, async {
                while let Some(msg) = events.next().await {
                    let (path, id, _, _): (OwnedObjectPath, String, u64, Data) =
                        msg.body().deserialize()?;
                    if path == self.path
                        && matches!(id.as_str(), "dictate" | "control" | "cancel" | "confirm")
                    {
                        crate::dispatch(move |a| a.command(&id));
                    }
                }
                Ok(())
            })
            .await
        })
    }
    pub fn same(&self, other: &Session) -> bool {
        self.path == other.path
    }
    pub fn close(&self) {
        let _: zbus::Result<()> = async_io::block_on(async {
            Proxy::new(
                self.proxy.connection(),
                SERVICE,
                self.path.as_str(),
                "org.freedesktop.portal.Session",
            )
            .await?
            .call("Close", &())
            .await
        });
        // Each session has a private bus connection. A locally initiated Close
        // need not produce a Closed signal, so also wake the signal reader.
        let _ = async_io::block_on(self.proxy.connection().clone().close());
    }

    pub fn motion(&self, x: i32, y: i32) -> Result<()> {
        Ok(async_io::block_on(self.proxy.call(
            "NotifyPointerMotion",
            &(&self.path, Options::new(), x as f64, y as f64),
        ))?)
    }
    pub fn scroll(&self, lines: i32) -> Result<()> {
        Ok(async_io::block_on(self.proxy.call(
            "NotifyPointerAxisDiscrete",
            &(&self.path, Options::new(), 0u32, lines),
        ))?)
    }
    fn notify(&self, method: &str, code: i32, down: bool) -> Result<()> {
        Ok(async_io::block_on(self.proxy.call(
            method,
            &(&self.path, Options::new(), code, down as u32),
        ))?)
    }
    pub fn click(&self, right: bool) -> Result<()> {
        let code = if right { 0x111 } else { 0x110 };
        self.notify("NotifyPointerButton", code, true)?;
        self.notify("NotifyPointerButton", code, false)
    }
    pub fn key(&self, key: enigo::Key, down: bool) -> Result<()> {
        use enigo::Key::*;
        let sym = match key {
            Unicode(c) if c.is_ascii() => c as i32,
            Control => 0xffe3,
            Shift => 0xffe1,
            Tab => 0xff09,
            Escape => 0xff1b,
            Home => 0xff50,
            End => 0xff57,
            PageUp => 0xff55,
            PageDown => 0xff56,
            LeftArrow => 0xff51,
            UpArrow => 0xff52,
            RightArrow => 0xff53,
            DownArrow => 0xff54,
            Backspace => 0xff08,
            Return => 0xff0d,
            Space => 0x20,
            _ => anyhow::bail!("不支持的按键"),
        };
        self.notify("NotifyKeyboardKeysym", sym, down)
    }
}
