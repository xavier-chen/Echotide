//! One bounded in-memory WAV. No retries, redirects or fallback provider.
#[path = "../../common/endpoint.rs"]
mod service;

use anyhow::{Context, Result, bail, ensure};
use echotide_voice::RATE;
use std::{env, io::Cursor, time::Duration};

pub struct Transcription {
    url: String,
    model: String,
    token: Option<String>,
    samples: Vec<i16>,
}

impl Transcription {
    pub fn configured() -> Result<Self> {
        let base = env::var("ECHOTIDE_SPEECH_BASE").context("请指定语音 API 地址")?;
        let model = env::var("ECHOTIDE_SPEECH_MODEL").context("请指定语音模型")?;
        Self::new(&base, model, env::var("ECHOTIDE_SPEECH_KEY").ok())
    }

    fn new(base: &str, model: String, token: Option<String>) -> Result<Self> {
        let base = service::endpoint(base)?;
        ensure!(
            !model.trim().is_empty() && model.len() <= 256 && !model.chars().any(char::is_control),
            "语音模型名称无效"
        );
        let token = token.filter(|t| !t.is_empty());
        ensure!(
            base.host_str() != Some("api.openai.com") || token.is_some(),
            "请先设置语音 API 密钥"
        );
        ensure!(
            token
                .as_ref()
                .is_none_or(|s| s.bytes().all(|c| c.is_ascii_graphic())),
            "语音密钥格式无效"
        );
        let base = base.as_str().trim_end_matches('/');
        let url = if base.ends_with("/audio/transcriptions") {
            base.to_owned()
        } else {
            format!("{base}/audio/transcriptions")
        };
        Ok(Self {
            url,
            model,
            token,
            samples: vec![],
        })
    }

    pub fn push(&mut self, frame: &[f32]) -> Result<()> {
        ensure!(
            self.samples.len() + frame.len() <= RATE as usize * 60,
            "API 单次最多接受 60 秒音频"
        );
        self.samples
            .extend(frame.iter().map(|v| (*v * 32768.) as i16));
        Ok(())
    }

    fn multipart(&self, boundary: &str) -> Result<Vec<u8>> {
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
            self.model
        ).into_bytes();
        let mut wav = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(
            &mut wav,
            hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for sample in &self.samples {
            writer.write_sample(*sample)?;
        }
        writer.finalize()?;
        body.extend(wav.into_inner());
        body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
        Ok(body)
    }

    pub fn finish(self) -> Result<String> {
        if self.samples.is_empty() {
            return Ok(String::new());
        }
        let nonce = std::hash::BuildHasher::hash_one(
            &std::collections::hash_map::RandomState::new(),
            self.samples.len(),
        );
        let boundary = format!("----Echotide{nonce:x}");
        let body = self.multipart(&boundary)?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .proxy(None)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(40)))
            .build()
            .into();
        let mut req = agent.post(&self.url).header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        );
        if let Some(key) = self.token {
            req = req.header("Authorization", format!("Bearer {key}"));
        }
        let mut reply = req
            .send(&body[..])
            .map_err(|_| anyhow::anyhow!("无法连接语音 API，请检查网络和地址"))?;
        match reply.status().as_u16() {
            200..=299 => (),
            401 | 403 => bail!("语音 API 拒绝访问，请检查密钥和模型权限"),
            429 => bail!("语音 API 已限流或额度不足"),
            code => bail!("语音 API 请求失败（HTTP {code}），请检查地址和模型"),
        }
        let json: serde_json::Value = reply
            .body_mut()
            .with_config()
            .limit(65536)
            .read_json()
            .context("语音 API 返回的 JSON 无效")?;
        transcript(&json)
    }
}

// Never permit transcript data to inject an event or submit a form.
fn transcript(json: &serde_json::Value) -> Result<String> {
    let raw = json["text"].as_str().context("语音 API 未返回 text 字段")?;
    let text = raw.replace(['\r', '\n', '\t', '\u{2028}', '\u{2029}'], " ");
    ensure!(
        text.chars().count() <= 2048
            && !text
                .chars()
                .any(|c| c.is_control()
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')),
        "语音结果过长或包含控制字符"
    );
    Ok(text.trim().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn text_is_one_event() {
        assert_eq!(
            transcript(&json!({"text":"复制\nfinal\t全选。"})).unwrap(),
            "复制 final 全选。"
        );
        for data in [
            json!({}),
            json!({"text":"\u{1b}"}),
            json!({"text":"x".repeat(2049)}),
        ] {
            assert!(transcript(&data).is_err());
        }
        assert!(Transcription::new("http://example.com/v1", "speech".into(), None).is_err());
        assert!(Transcription::new("https://example.com/v1", "a\nb".into(), None).is_err());
    }

    #[test]
    fn post_wav_and_handle_errors() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
            thread,
        };
        for status in [200, 302, 401, 429, 500] {
            let service = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}/v1/", service.local_addr().unwrap());
            let mut req =
                Transcription::new(&base, "example-asr".into(), Some("test-key".into())).unwrap();
            req.push(&[0., 0.5, -1.]).unwrap();
            let server = thread::spawn(move || {
                let (mut socket, _) = service.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new(&socket);
                let mut headers = String::new();
                while reader.read_line(&mut headers).unwrap() > 0 && !headers.ends_with("\r\n\r\n")
                {
                }
                assert!(headers.starts_with("POST /v1/audio/transcriptions "));
                let lower = headers.to_ascii_lowercase();
                assert!(lower.contains("authorization: bearer test-key"));
                assert!(lower.contains("multipart/form-data; boundary="));
                let size = lower
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                let i = body.windows(4).position(|b| b == b"RIFF").unwrap();
                let header = std::str::from_utf8(&body[..i]).unwrap();
                assert!(
                    header.contains("name=\"model\"\r\n\r\nexample-asr\r\n")
                        && header.contains("name=\"file\"")
                );
                let mut audio = hound::WavReader::new(&body[i..]).unwrap();
                assert_eq!(audio.spec().sample_rate, 16000);
                assert_eq!(
                    audio
                        .samples::<i16>()
                        .collect::<Result<Vec<_>, _>>()
                        .unwrap(),
                    [0, 16384, -32768]
                );
                let out = r#"{"text":"听见潮声。"}"#;
                write!(socket,"HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{out}",out.len()).unwrap();
            });
            let result = req.finish();
            server.join().unwrap();
            if status == 200 {
                assert_eq!(result.unwrap(), "听见潮声。");
            } else {
                assert!(result.is_err());
            }
        }
    }
}
