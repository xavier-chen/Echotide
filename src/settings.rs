use anyhow::{Context, Result, ensure};
use directories::ProjectDirs;
use echotide_core::{
    plugins::{self, Plugin},
    vision,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

const BUILTINS: [(&str, &str); 3] = [
    ("01-find.rhai", include_str!("../plugins/01-find.rhai")),
    ("02-search.rhai", include_str!("../plugins/02-search.rhai")),
    ("03-format.rhai", include_str!("../plugins/03-format.rhai")),
];
fn fingerprint(code: &str) -> String {
    format!("{:x}", Sha256::digest(code.as_bytes()))
}

#[derive(Clone)]
pub struct Speech {
    pub api: bool,
    pub base: String,
    pub model: String,
    // An explicitly entered key is only kept for this tray session.
    key: Option<String>,
}

impl Speech {
    pub fn edit(&self, api: bool, base: &str, model: &str, key: &str) -> Result<Self> {
        let base = base.trim().trim_end_matches('/');
        let model = model.trim();
        vision::endpoint(base)?;
        ensure!(
            echotide_core::valid_text(model, 128) && model.len() <= 256,
            "请填写语音模型名称"
        );
        let key = key.trim();
        ensure!(
            key.len() <= 4096 && key.bytes().all(|c| c.is_ascii_graphic()),
            "语音密钥格式无效"
        );
        let key = if !key.is_empty() {
            Some(key.into())
        } else if base == self.base {
            self.key.clone()
        } else {
            None
        };
        Ok(Self {
            api,
            base: base.into(),
            model: model.into(),
            key,
        })
    }

    pub fn token(&self) -> Option<String> {
        self.key.clone().or_else(|| {
            let bound = env::var("ECHOTIDE_SPEECH_BASE")
                .unwrap_or_else(|_| "https://api.openai.com/v1".into());
            if vision::endpoint(self.base.trim_end_matches('/')).ok()?
                != vision::endpoint(bound.trim_end_matches('/')).ok()?
            {
                return None;
            }
            env::var("ECHOTIDE_SPEECH_KEY")
                .ok()
                .filter(|s| !s.is_empty())
        })
    }
    pub fn ready(&self) -> bool {
        if !self.api {
            return ready();
        }
        worker().is_file()
            && vision::endpoint(&self.base)
                .is_ok_and(|u| u.host_str() != Some("api.openai.com") || self.token().is_some())
    }
}

pub struct Settings {
    pub dir: PathBuf,
    pub folder: PathBuf,
    pub base: String,
    pub model: String,
    pub speech: Speech,
    enabled: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    pub plugins: Vec<Plugin>,
}

impl Settings {
    pub fn directory() -> Result<PathBuf> {
        let dir = ProjectDirs::from("app", "Echotide", "Echotide")
            .context("未找到配置目录")?
            .config_dir()
            .to_owned();
        Ok(dir)
    }
    pub fn load() -> Result<Self> {
        Self::open(Self::directory()?)
    }
    fn open(dir: PathBuf) -> Result<Self> {
        let folder = dir.join("plugins");
        if !folder.exists() {
            fs::create_dir_all(&folder)?;
            for (file, code) in BUILTINS {
                fs::File::create_new(folder.join(file))?.write_all(code.as_bytes())?;
            }
        }
        let file = dir.join("settings.json");
        let config: Value = if file.exists() {
            serde_json::from_slice(&fs::read(file)?)?
        } else {
            Value::Null
        };
        let enabled = if config["trusted"].is_object() {
            serde_json::from_value(config["trusted"].clone())?
        } else {
            BUILTINS
                .iter()
                .filter(|(id, _)| {
                    config["enabled"]
                        .as_array()
                        .is_none_or(|a| a.iter().any(|s| s == id))
                })
                .map(|(id, code)| (id.to_string(), fingerprint(code)))
                .collect()
        };
        let speech = Speech {
            api: config["speech_api"].as_bool().unwrap_or(false),
            base: config["speech_base"]
                .as_str()
                .map(String::from)
                .or_else(|| env::var("ECHOTIDE_SPEECH_BASE").ok())
                .unwrap_or_else(|| "https://api.openai.com/v1".into()),
            model: config["speech_model"]
                .as_str()
                .map(String::from)
                .or_else(|| env::var("ECHOTIDE_SPEECH_MODEL").ok())
                .unwrap_or_else(|| "gpt-transcribe".into()),
            key: None,
        };
        let base = config["base"]
            .as_str()
            .map(String::from)
            .or_else(|| std::env::var("ECHOTIDE_API_BASE").ok())
            .unwrap_or_else(|| "http://127.0.0.1:11434/v1".into());
        let model = config["model"].as_str().unwrap_or("qwen2.5vl:3b").into();
        let mut settings = Self {
            dir,
            folder,
            base,
            model,
            speech,
            enabled,
            plugins: vec![],
            warnings: vec![],
        };
        settings.reload()?;
        Ok(settings)
    }
    pub fn save(&mut self, base: &str, model: &str, speech: Speech) -> Result<()> {
        vision::endpoint(base)?;
        ensure!(echotide_core::valid_text(model, 128), "请填写视觉模型名称");
        let json = json!({"base":base,"model":model,"trusted":self.enabled,
            "speech_api":speech.api,"speech_base":speech.base,"speech_model":speech.model});
        let path = self.dir.join("settings.json.tmp");
        fs::write(&path, serde_json::to_vec_pretty(&json)?)?;
        fs::rename(path, self.dir.join("settings.json"))?;
        self.speech = speech;
        self.base = base.into();
        self.model = model.into();
        Ok(())
    }
    pub fn reload(&mut self) -> Result<()> {
        let (mut plugins, mut warnings) = plugins::load(&self.folder)?;
        for p in &mut plugins {
            if let Some(saved) = self.enabled.get(&p.id) {
                p.enabled = *saved == fingerprint(p.source());
                if !p.enabled {
                    warnings.push(format!("{} 内容已更改，请核对后重新启用", p.id));
                }
            }
        }
        self.plugins = plugins;
        self.warnings = warnings;
        Ok(())
    }
    pub fn toggle(&mut self, i: usize) -> Result<()> {
        let p = self.plugins.get(i).context("未找到插件")?;
        let before = self.enabled.clone();
        if p.enabled {
            self.enabled.remove(&p.id);
        } else {
            self.enabled.insert(p.id.clone(), fingerprint(p.source()));
        }
        if let Err(e) = self.persist() {
            self.enabled = before;
            return Err(e);
        }
        self.reload()
    }
    fn persist(&mut self) -> Result<()> {
        self.save(&self.base.clone(), &self.model.clone(), self.speech.clone())
    }
    pub fn import(&mut self, file: &Path) -> Result<String> {
        let p = plugins::read(file)?;
        let dest = self.folder.join(&p.id);
        ensure!(!dest.exists(), "已有同名插件，请先重命名文件");
        // A previously removed script must not inherit a saved approval.
        if self.enabled.remove(&p.id).is_some() {
            self.persist()?;
        }
        fs::File::create_new(dest)?.write_all(p.source().as_bytes())?;
        self.reload()?;
        Ok(p.meta.name)
    }
    pub fn scaffold(&self) -> Result<PathBuf> {
        for i in 1..1000 {
            let path = self.folder.join(format!("my-{i}.rhai"));
            if path.exists() {
                continue;
            }
            let code=r#"// {"name":"我的插件 NNN","trigger":"示例NNN","about":"编辑此文件后点击刷新","permissions":["answer"]}
// arg 为触发词之后的文字。返回待预览的动作列表。
[answer("你好，" + arg)]
"#.replace("NNN",&i.to_string());
            fs::File::create_new(&path)?.write_all(code.as_bytes())?;
            return Ok(path);
        }
        anyhow::bail!("示例文件已满")
    }
}

pub fn token(base: &str) -> Option<String> {
    let bound = std::env::var("ECHOTIDE_API_BASE").ok()?;
    if vision::endpoint(base).ok()? != vision::endpoint(&bound).ok()? {
        return None;
    }
    std::env::var("ECHOTIDE_API_KEY").ok()
}

#[path = "../common/components.rs"]
mod components;
pub use components::root;
pub fn worker() -> PathBuf {
    root().join(format!("echotide-voice{}", std::env::consts::EXE_SUFFIX))
}
pub fn ready() -> bool {
    let library = components::library();
    let model = components::model();
    worker().is_file()
        && library.is_file()
        && model.join("model.int8.onnx").is_file()
        && model.join("tokens.txt").is_file()
}

#[test]
fn plugin_preferences_persist() {
    let dir = std::env::temp_dir().join(format!(
        "echotide-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut state = Settings::open(dir.clone()).unwrap();
    state.scaffold().unwrap();
    state.toggle(1).unwrap();
    let state = Settings::open(dir.clone()).unwrap();
    assert!(state.plugins[0].enabled && !state.plugins[1].enabled && !state.plugins[3].enabled);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn imports_require_review_and_secrets_do_not_persist() {
    let dir = std::env::temp_dir().join(format!("echotide-plugins-{}", std::process::id()));
    let mut s = Settings::open(dir.clone()).unwrap();
    let speech = s
        .speech
        .edit(true, "https://example.org/v1", "model", "secret-for-test")
        .unwrap();
    assert!(
        speech
            .edit(true, "https://different.invalid/v1", "model", "")
            .unwrap()
            .key
            .is_none()
    );
    s.save("https://example.org/v1", "model", speech).unwrap();
    let path = dir.join("demo.rhai");
    fs::write(&path, format!("{}\n[", BUILTINS[0].1)).unwrap();
    assert!(s.import(&path).is_err());
    fs::write(&path, BUILTINS[0].1).unwrap();
    s.import(&path).unwrap();
    assert!(s.import(&path).is_err());
    assert!(!s.plugins[3].enabled);
    s.toggle(3).unwrap();
    assert!(s.plugins[3].enabled);
    fs::write(s.folder.join("demo.rhai"), BUILTINS[1].1).unwrap();
    let s = Settings::open(dir.clone()).unwrap();
    assert!(!s.plugins[3].enabled && !s.warnings.is_empty());
    assert!(s.speech.api && s.speech.key.is_none());
    assert!(
        !fs::read_to_string(dir.join("settings.json"))
            .unwrap()
            .contains("secret-for-test")
    );
    fs::remove_dir_all(dir).unwrap();
}
