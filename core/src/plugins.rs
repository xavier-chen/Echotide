//! Local Rhai recipes only receive the suffix of their trigger. No shell or filesystem bindings.
use crate::{Action, Plan, valid_text};
use anyhow::{Context, Result, anyhow, ensure};
use rhai::{Array, Engine, INT, Scope};
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub name: String,
    pub trigger: String,
    pub about: String,
    pub permissions: Vec<String>,
}
#[derive(Debug, Clone)]
pub struct Plugin {
    pub meta: Meta,
    pub id: String,
    pub enabled: bool,
    code: String,
}
impl Plugin {
    pub fn source(&self) -> &str {
        &self.code
    }
    pub fn parse(id: &str, code: String, enabled: bool) -> Result<Self> {
        ensure!(code.len() <= 16384, "插件超过 16 KiB");
        let meta: Meta = serde_json::from_str(
            code.lines()
                .next()
                .and_then(|l| l.strip_prefix("//"))
                .context("缺少插件清单")?,
        )?;
        ensure!(
            valid_text(&meta.name, 24)
                && valid_text(&meta.trigger, 24)
                && valid_text(&meta.about, 84),
            "插件清单字段无效"
        );
        ensure!(
            !meta.permissions.is_empty()
                && meta.permissions.len() <= 5
                && meta
                    .permissions
                    .iter()
                    .all(|s| matches!(s.as_str(), "key" | "type" | "open" | "scroll" | "answer")),
            "不允许的插件权限"
        );
        let _ast = engine()
            .compile(&code)
            .map_err(|e| anyhow!("脚本语法错误 · {e}"))?;
        Ok(Self {
            meta,
            id: id.into(),
            enabled,
            code,
        })
    }
    pub fn plan(&self, request: &str) -> Result<Plan> {
        ensure!(self.enabled, "该插件未启用");
        let arg = request
            .strip_prefix(&self.meta.trigger)
            .context("插件触发词不匹配")?
            .trim();
        let e = engine();
        let mut scope = Scope::new();
        scope.push_constant("arg", arg.to_owned());
        let result = e
            .eval_with_scope::<Array>(&mut scope, &self.code)
            .map_err(|e| anyhow!("{} · {e}", self.meta.name))?;
        let mut actions = vec![];
        for v in result {
            let a = v.try_cast::<Action>().context("插件只能返回动作列表")?;
            ensure!(
                self.meta.permissions.iter().any(|p| p == a.permission()),
                "未声明权限 {}",
                a.permission()
            );
            actions.push(a);
        }
        Plan::new(&format!("插件 · {}", self.meta.name), actions)
    }
}

fn engine() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(12_000)
        .set_max_expr_depths(24)
        .set_max_string_size(4096)
        .set_max_array_size(32)
        .set_max_map_size(16)
        .set_max_variables(32)
        .disable_symbol("eval")
        .disable_symbol("print")
        .disable_symbol("debug")
        .register_fn("key", |key: &str| Action::Key { key: key.into() })
        .register_fn("write", |text: &str| Action::Type { text: text.into() })
        .register_fn("answer", |text: &str| Action::Answer { text: text.into() })
        .register_fn("open_url", |url: &str| Action::Open { url: url.into() })
        .register_fn("encode", |s: &str| {
            url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>()
        })
        .register_fn("scroll", |n: INT| Action::Scroll {
            lines: n.try_into().unwrap_or(0),
        });
    e
}

pub fn read(path: &Path) -> Result<Plugin> {
    use std::io::Read;
    ensure!(
        path.extension().is_some_and(|s| s == "rhai") && path.symlink_metadata()?.is_file(),
        "请选择 .rhai 普通文件"
    );
    let id = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("插件文件名无效")?;
    ensure!(valid_text(id, 128), "插件文件名过长或包含控制字符");
    let mut code = String::new();
    fs::File::open(path)?
        .take(16385)
        .read_to_string(&mut code)?;
    Plugin::parse(id, code, false)
}

pub fn load(dir: &Path) -> Result<(Vec<Plugin>, Vec<String>)> {
    let mut plugins = vec![];
    let mut warnings = vec![];
    for f in fs::read_dir(dir)? {
        let p = f?.path();
        if p.extension().is_none_or(|ext| ext != "rhai") {
            continue;
        }
        match read(&p) {
            Ok(plugin) => plugins.push(plugin),
            Err(e) => warnings.push(format!(
                "{} · {e}",
                p.file_name().unwrap().to_string_lossy()
            )),
        }
    }
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    Ok((plugins, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(body: &str) -> bool {
        let code = format!(
            "// {{\"name\":\"Test\",\"about\":\"demo\",\"trigger\":\"试\",\"permissions\":[\"answer\"]}}\n{body}"
        );
        Plugin::parse("demo", code, true)
            .and_then(|p| p.plan("试 abc"))
            .is_ok()
    }
    #[test]
    fn limits() {
        assert!(check("[answer(arg)]"));
        for body in [
            "loop {}",
            "[key(\"find\")]",
            "[click(1,1)]",
            "read_file(\"/tmp/x\")",
            "[answer(\"\")]",
        ] {
            assert!(!check(body));
        }
    }
    #[test]
    fn shipped_recipes() {
        for (code, text) in [
            (include_str!("../../plugins/01-find.rhai"), "页内查找 听澜"),
            (include_str!("../../plugins/02-search.rhai"), "搜索 Rust"),
            (include_str!("../../plugins/03-format.rhai"), "大写 hello"),
            (include_str!("../../plugins/meeting.rhai"), "会议 项目例会"),
        ] {
            let p = Plugin::parse("demo", code.into(), true).unwrap();
            assert!(!p.plan(text).unwrap().actions().is_empty());
        }
    }
}
