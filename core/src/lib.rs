//! Planning has no access to the OS input device. The host reviews every plan.
pub mod plugins;
pub mod vision;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Key { key: String },
    Scroll { lines: i32 },
    Type { text: String },
    Click { x: u16, y: u16 },
    Move { dx: i32, dy: i32 },
    Pointer { button: Pointer },
    Open { url: String },
    Answer { text: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pointer {
    Left,
    Right,
    Double,
}

impl Action {
    pub fn pointer(&self) -> bool {
        matches!(
            self,
            Self::Move { .. } | Self::Pointer { .. } | Self::Scroll { .. }
        )
    }
    pub fn permission(&self) -> &'static str {
        match self {
            Self::Key { .. } => "key",
            Self::Scroll { .. } => "scroll",
            Self::Type { .. } => "type",
            Self::Click { .. } => "click",
            Self::Move { .. } | Self::Pointer { .. } => "pointer",
            Self::Open { .. } => "open",
            Self::Answer { .. } => "answer",
        }
    }
    pub fn describe(&self) -> String {
        match self {
            Self::Key { key } => format!("快捷键  ·  {}", label(key)),
            Self::Scroll { lines } => format!(
                "向{}滚动 {} 格",
                if *lines > 0 { "下" } else { "上" },
                lines.unsigned_abs()
            ),
            Self::Click { x, y } => format!(
                "单击  ·  横向 {:.1}%  纵向 {:.1}%",
                *x as f32 / 10.,
                *y as f32 / 10.
            ),
            Self::Move { dx, dy } => format!(
                "鼠标向{}移动 {} 像素",
                match (*dx, *dy) {
                    (x, 0) if x < 0 => "左",
                    (_, 0) => "右",
                    (0, y) if y < 0 => "上",
                    _ => "下",
                },
                dx.unsigned_abs().max(dy.unsigned_abs())
            ),
            Self::Pointer { button } => format!(
                "在指针位置{}",
                match button {
                    Pointer::Left => "单击",
                    Pointer::Right => "右击",
                    Pointer::Double => "双击",
                }
            ),
            Self::Type { text } => format!("输入「{text}」"),
            Self::Open { url } => format!("打开  {url}"),
            Self::Answer { text } => text.clone(),
        }
    }
}

const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("copy", "复制", "copy"),
    ("paste", "粘贴", "paste"),
    ("select_all", "全选", "select all"),
    ("undo", "撤销", "undo"),
    ("find", "查找", "find"),
    ("new_tab", "新建标签页", "new tab"),
    ("next_tab", "下一个标签页", "next tab"),
    ("prev_tab", "上一个标签页", "previous tab"),
    ("reload", "刷新", "reload"),
    ("zoom_in", "放大", "zoom in"),
    ("zoom_out", "缩小", "zoom out"),
    ("page_up", "上一页", "page up"),
    ("page_down", "下一页", "page down"),
    ("home", "回到顶部", "go to top"),
    ("end", "跳到底部", "go to bottom"),
    ("escape", "取消", "escape"),
    ("tab", "切换焦点", "tab"),
    ("left", "左方向键", "left arrow"),
    ("right", "右方向键", "right arrow"),
    ("up", "上方向键", "up arrow"),
    ("down", "下方向键", "down arrow"),
    ("space", "空格", "space"),
    ("backspace", "退格", "backspace"),
    ("enter", "回车", "enter"),
];
fn label(key: &str) -> &str {
    SHORTCUTS
        .iter()
        .find(|v| v.0 == key)
        .map(|v| v.1)
        .unwrap_or(key)
}
pub fn valid_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= max
        && !s.chars().any(|c| {
            c.is_control() || matches!(c,'\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub source: String,
    actions: Vec<Action>,
}
impl Plan {
    pub fn new(source: &str, actions: Vec<Action>) -> Result<Self> {
        ensure!(
            (1..=5).contains(&actions.len()),
            "每次只能提交 1 到 5 个动作"
        );
        for a in &actions {
            match a {
                Action::Key { key } => {
                    ensure!(SHORTCUTS.iter().any(|v| v.0 == key), "未知快捷键 {key}")
                }
                Action::Scroll { lines } => ensure!(
                    (1..=12).contains(&lines.unsigned_abs()),
                    "滚动范围应为 1 到 12 格"
                ),
                Action::Move { dx, dy } => ensure!(
                    actions.len() == 1
                        && (*dx == 0 || *dy == 0)
                        && (1..=1000).contains(&dx.unsigned_abs().max(dy.unsigned_abs())),
                    "只能沿一个方向移动 1 到 1000 像素"
                ),
                Action::Pointer { .. } => ensure!(actions.len() == 1, "鼠标点击只能单独执行"),
                Action::Click { x, y } => ensure!(
                    actions.len() == 1 && *x <= 1000 && *y <= 1000,
                    "坐标超出范围，或单击后还包含其他操作"
                ),
                Action::Type { text } => {
                    ensure!(valid_text(text, 240), "只支持 1 到 240 字的单行输入")
                }
                Action::Answer { text } => ensure!(
                    actions.len() == 1 && valid_text(text, 720),
                    "答复须为单独的纯文本"
                ),
                Action::Open { url } => {
                    let u = Url::parse(url)?;
                    ensure!(
                        actions.len() == 1
                            && valid_text(url, 512)
                            && u.scheme() == "https"
                            && u.host_str().is_some()
                            && u.username().is_empty()
                            && u.password().is_none()
                            && !url.contains('\\'),
                        "只允许单独打开 HTTPS 网页"
                    );
                }
            }
        }
        Ok(Self {
            source: source.into(),
            actions,
        })
    }
    pub fn actions(&self) -> &[Action] {
        &self.actions
    }
    pub fn summary(&self) -> String {
        self.actions
            .iter()
            .map(Action::describe)
            .collect::<Vec<_>>()
            .join("  →  ")
    }
    pub fn answer(&self) -> bool {
        matches!(self.actions[0], Action::Answer { .. })
    }
}

// Restrict movement to a single axis and an explicit distance or a short step.
fn movement(phrase: &str) -> Option<Action> {
    let words = phrase.replace(' ', "").replace("往", "向");
    let words = words.strip_prefix("鼠标").unwrap_or(&words);
    for (direction, x, y) in [
        ("向左", -1, 0),
        ("向右", 1, 0),
        ("向上", 0, -1),
        ("向下", 0, 1),
    ] {
        let Some(rest) = words
            .strip_prefix(direction)
            .and_then(|s| s.strip_prefix("移动"))
        else {
            continue;
        };
        let n = rest.strip_suffix("像素").unwrap_or(rest);
        let step = match n {
            "" => 80,
            "一点" | "十" => 10,
            "二十" => 20,
            "五十" => 50,
            "一百" | "百" => 100,
            "两百" | "二百" => 200,
            _ if n.bytes().all(|b| b.is_ascii_digit()) => n.parse::<i32>().ok()?,
            _ => return None,
        };
        return Some(Action::Move {
            dx: x * step,
            dy: y * step,
        });
    }
    None
}

pub fn local(input: &str, plugins: &[plugins::Plugin]) -> Result<Option<Plan>> {
    let input = input.trim();
    ensure!(valid_text(input, 360), "请输入 1 到 360 个字符的单行指令");
    let phrase = input
        .trim_end_matches(['。', '！', '!', '.'])
        .to_ascii_lowercase();
    let action = match phrase.as_str() {
        "向下滚动" | "下滑" | "往下滚" | "向下滚" | "scroll down" => {
            Some(Action::Scroll { lines: 4 })
        }
        "向上滚动" | "上滑" | "往上滚" | "向上滚" | "scroll up" => {
            Some(Action::Scroll { lines: -4 })
        }
        "新建标签" | "打开新标签页" => Some(Action::Key {
            key: "new_tab".into(),
        }),
        "点击" | "单击" | "鼠标左键" | "左键单击" | "click" => Some(Action::Pointer {
            button: Pointer::Left,
        }),
        "右击" | "右键" | "鼠标右键" | "右键单击" | "right click" => {
            Some(Action::Pointer {
                button: Pointer::Right,
            })
        }
        "双击" | "鼠标双击" | "double click" => Some(Action::Pointer {
            button: Pointer::Double,
        }),
        _ => SHORTCUTS
            .iter()
            .find(|v| v.1 == phrase || v.2 == phrase)
            .map(|v| Action::Key {
                key: v.0.to_owned(),
            })
            .or_else(|| movement(&phrase)),
    };
    if let Some(action) = action {
        return Plan::new("本地指令", vec![action]).map(Some);
    }
    if let Some(text) = input
        .strip_prefix("输入")
        .or_else(|| input.strip_prefix("type "))
    {
        return Plan::new(
            "本地指令",
            vec![Action::Type {
                text: text.trim_start().into(),
            }],
        )
        .map(Some);
    }
    let mut matched = plugins
        .iter()
        .filter(|p| p.enabled && input.starts_with(&p.meta.trigger));
    if let Some(p) = matched.next() {
        ensure!(
            matched.next().is_none(),
            "有多个插件匹配此指令，请关闭重叠的插件"
        );
        return p.plan(input).map(Some);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes() {
        for text in ["向下滚动。", "Scroll down!", "全选", "type hello"] {
            assert!(local(text, &[]).unwrap().is_some());
        }
        assert!(local("撤销然后发送邮件", &[]).unwrap().is_none());
    }
    #[test]
    fn pointers() {
        for phrase in ["鼠标向左移动一百像素。", "往左移动 100 像素", "向左移动100"]
        {
            assert_eq!(
                local(phrase, &[]).unwrap().unwrap().actions(),
                &[Action::Move { dx: -100, dy: 0 }]
            );
        }
        for phrase in [
            "双击",
            "右击",
            "鼠标左键",
            "左方向键",
            "空格",
            "回车",
            "退格",
        ] {
            assert!(local(phrase, &[]).unwrap().is_some());
        }
        assert!(local("鼠标向右移动1001", &[]).is_err());
        assert!(local("鼠标向右移动然后点击", &[]).unwrap().is_none());
    }
    #[test]
    fn unsafe_actions() {
        for a in [
            Action::Scroll { lines: i32::MIN },
            Action::Key {
                key: "cmd+q".into(),
            },
            Action::Type {
                text: "a\nb".into(),
            },
            Action::Click { x: 1001, y: 0 },
            Action::Open {
                url: "file:///test".into(),
            },
        ] {
            assert!(Plan::new("", vec![a]).is_err());
        }
    }
}
