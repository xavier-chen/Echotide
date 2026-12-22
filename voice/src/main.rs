mod api;
#[path = "../../common/components.rs"]
mod components;
use anyhow::{Context, Result, ensure};
use echotide_voice::{Recognizer, audio::Mono};
use std::{env, path::Path};

fn main() -> Result<()> {
    let Some(input) = env::args_os().nth(1) else {
        println!(
            "echotide-voice <file.wav | --mic | --pcm> [--stream] [--api]\n--api uses ECHOTIDE_SPEECH_BASE, ECHOTIDE_SPEECH_MODEL, ECHOTIDE_SPEECH_KEY\nECHOTIDE_MODEL = directory with model.int8.onnx & tokens.txt\nECHOTIDE_ORT = path to ONNX Runtime library"
        );
        return Ok(());
    };
    let model = components::model();
    let library = components::library();
    // Start the microphone before loading the graph so that cold starts
    // do not discard the beginning of the command.
    let mut engine: Option<Recognizer> = None;
    let stream = env::args_os().skip(2).any(|s| s == "--stream");
    let mut remote = env::args_os()
        .skip(2)
        .any(|s| s == "--api")
        .then(api::Transcription::configured)
        .transpose()?;
    let mut accept = |pcm: &[f32]| -> Result<()> {
        if pcm.is_empty() {
            return Ok(());
        }
        if let Some(rec) = &mut remote {
            return rec.push(pcm);
        }
        let recognizer = match &mut engine {
            Some(r) => r,
            None => engine.insert(Recognizer::open(&library, &model)?),
        };
        if let Some(t) = recognizer.push(pcm)?
            && stream
        {
            println!("partial\t{t}");
        }
        Ok(())
    };
    if input == "--mic" {
        #[cfg(feature = "mic")]
        if !mic::record(&mut accept, stream)? && remote.is_some() {
            if stream {
                println!("final\t");
            }
            return Ok(());
        }
        #[cfg(not(feature = "mic"))]
        anyhow::bail!("未启用 mic 功能");
    } else if input == "--pcm" {
        use std::io::Read;
        let mut block = Vec::with_capacity(1600);
        let mut bytes = std::io::stdin().lock().bytes();
        while let Some(lo) = bytes.next() {
            let hi = bytes.next().context("截断的 PCM")??;
            block.push(i16::from_le_bytes([lo?, hi]) as f32 / 32768.);
            if block.len() == 1600 {
                accept(&block)?;
                block.clear();
            }
        }
        accept(&block)?;
    } else {
        wav(input.as_ref(), &mut accept)?;
    }
    let text = if let Some(rec) = remote {
        if stream {
            println!("transcribing");
        }
        rec.finish()?
    } else if let Some(recognizer) = engine {
        recognizer.finish()?
    } else {
        String::new()
    };
    if stream {
        println!("final\t{text}");
    } else {
        println!("{text}");
    }
    Ok(())
}

fn wav(path: &Path, mut accept: impl FnMut(&[f32]) -> Result<()>) -> Result<()> {
    let mut file = hound::WavReader::open(path)?;
    let spec = file.spec();
    let mut converter = Mono::new(spec.sample_rate, spec.channels)?;
    let channels = spec.channels as usize;
    ensure!(
        spec.bits_per_sample > 0 && spec.bits_per_sample <= 32,
        "无效位深"
    );
    let mut block = Vec::with_capacity(channels * 2048);
    let mut pcm = Vec::with_capacity(4096);
    let scale = 2f32.powi(spec.bits_per_sample as i32 - 1);
    let samples: Box<dyn Iterator<Item = hound::Result<f32>>> = match spec.sample_format {
        hound::SampleFormat::Int => {
            Box::new(file.samples::<i32>().map(|x| x.map(|v| v as f32 / scale)))
        }
        hound::SampleFormat::Float => Box::new(file.samples::<f32>()),
    };
    for value in samples {
        block.push(value?);
        if block.len() == channels * 2048 {
            converter.convert(&block, &mut pcm);
            accept(&pcm)?;
            block.clear();
            pcm.clear();
        }
    }
    converter.convert(&block, &mut pcm);
    accept(&pcm)
}

#[cfg(feature = "mic")]
mod mic {
    use super::*;
    use cpal::{
        Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
        traits::{DeviceTrait, HostTrait, StreamTrait},
    };
    use echotide_voice::audio::Endpoint;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::{self, SyncSender},
        },
        time::{Duration, Instant},
    };
    fn start<T: SizedSample>(
        d: &Device,
        c: &StreamConfig,
        s: SyncSender<Result<Vec<f32>>>,
        overrun: Arc<AtomicBool>,
    ) -> Result<Stream>
    where
        f32: FromSample<T>,
    {
        let err = s.clone();
        Ok(d.build_input_stream(
            c,
            move |b: &[T], _| {
                let samples = b.iter().map(|x| x.to_sample::<f32>()).collect();
                if s.try_send(Ok(samples)).is_err() {
                    overrun.store(true, Ordering::Release);
                }
            },
            move |e| {
                let _ = err.try_send(Err(e.into()));
            },
            None,
        )?)
    }

    pub fn record(mut accept: impl FnMut(&[f32]) -> Result<()>, events: bool) -> Result<bool> {
        let device = cpal::default_host()
            .default_input_device()
            .context("找不到麦克风")?;
        let default = device.default_input_config()?;
        // Request mono 16 kHz on ALSA when advertised, avoiding two resampling passes.
        #[cfg(target_os = "linux")]
        let default = device
            .supported_input_configs()
            .ok()
            .and_then(|mut ranges| {
                ranges.find(|r| {
                    r.channels() == 1
                        && r.sample_format() == SampleFormat::I16
                        && r.min_sample_rate().0 <= echotide_voice::RATE
                        && r.max_sample_rate().0 >= echotide_voice::RATE
                })
            })
            .map(|r| r.with_sample_rate(cpal::SampleRate(echotide_voice::RATE)))
            .unwrap_or(default);
        let config = default.config();
        let mut resample = Mono::new(config.sample_rate.0, config.channels)?;
        let (tx, rx) = mpsc::sync_channel(384);
        let overrun = Arc::new(AtomicBool::new(false));
        let stream = match default.sample_format() {
            SampleFormat::I16 => start::<i16>(&device, &config, tx, overrun.clone())?,
            SampleFormat::U16 => start::<u16>(&device, &config, tx, overrun.clone())?,
            SampleFormat::F32 => start::<f32>(&device, &config, tx, overrun.clone())?,
            SampleFormat::I32 => start::<i32>(&device, &config, tx, overrun.clone())?,
            _ => anyhow::bail!("不支持的麦克风格式"),
        };
        let (stop, stopped) = mpsc::channel();
        std::thread::spawn(move || {
            if std::io::stdin()
                .read_line(&mut String::new())
                .is_ok_and(|n| n > 0)
            {
                let _ = stop.send(());
            }
        });
        stream.play()?;
        if events {
            println!("listening");
        }
        let started = Instant::now();
        let mut vad = Endpoint::default();
        let mut pcm = Vec::with_capacity(4096);
        while started.elapsed() < Duration::from_secs(20) && stopped.try_recv().is_err() {
            let data = rx
                .recv_timeout(Duration::from_secs(2))
                .context("麦克风未返回音频")??;
            ensure!(
                !overrun.load(Ordering::Acquire),
                "录音缓冲已满，请关闭其他高负载应用后重试"
            );
            resample.convert(&data, &mut pcm);
            let n = pcm.len() / 320 * 320;
            for block in pcm[..n].as_chunks::<320>().0 {
                accept(block)?;
                if vad.feed(block) {
                    return Ok(true);
                }
            }
            pcm.drain(..n);
        }
        accept(&pcm)?;
        Ok(vad.started())
    }
}
