//! Streaming Mandarin recognizer. No GUI, IPC, microphone or network needed for PCM.
use anyhow::{Context, Result, ensure};
use kaldi_fbank::{FbankOptions, OnlineFbank};
use ort::{
    session::{Session, SessionInputValue},
    value::{DynValue, Tensor},
};
use std::path::Path;

pub mod audio;
pub const RATE: u32 = 16_000;
const WINDOW: i32 = 77;
const STRIDE: i32 = 64;
const BINS: usize = 80;

pub struct Recognizer {
    graph: Session,
    states: Vec<DynValue>,
    fbank: OnlineFbank,
    offset: i32,
    decoder: Ctc,
}

impl Recognizer {
    /// One utterance per recognizer. The runtime library is trusted native code.
    pub fn open(runtime: &Path, directory: &Path) -> Result<Self> {
        let runtime = runtime
            .canonicalize()
            .context("找不到 ONNX Runtime 动态库")?;
        let tokens =
            std::fs::read_to_string(directory.join("tokens.txt")).context("缺少 tokens.txt")?;
        let decoder = Ctc::new(&tokens)?;
        ort::init_from(runtime.to_string_lossy()).commit()?;
        let graph = Session::builder()?
            .with_intra_threads(2)?
            .with_inter_threads(1)?
            .with_intra_op_spinning(false)?
            .with_inter_op_spinning(false)?
            .commit_from_file(directory.join("model.int8.onnx"))?;
        ensure!(
            graph.inputs.len() == 75
                && graph.outputs.len() == 75
                && graph.inputs[0].name == "x"
                && graph.outputs[0].name == "log_probs"
                && graph.inputs[0]
                    .input_type
                    .tensor_shape()
                    .is_some_and(|s| s[..] == [-1, 77, 80]),
            "需要 Zipformer Small CTC 中文 2025-04-01 模型"
        );
        let mut states = Vec::new();
        for (input, output) in graph.inputs.iter().zip(&graph.outputs).skip(1) {
            ensure!(
                output.name == format!("new_{}", input.name),
                "缓存张量顺序不匹配"
            );
            let dims = input
                .input_type
                .tensor_shape()
                .context("缺少缓存维度")?
                .iter()
                .map(|n| (*n).max(1) as usize)
                .collect::<Vec<_>>();
            let size = dims
                .iter()
                .try_fold(1usize, |a, n| a.checked_mul(*n))
                .context("非法维度")?;
            ensure!(size <= 2_000_000, "缓存张量过大");
            states.push(if input.name == "processed_lens" {
                Tensor::from_array((dims, vec![0i64; size]))?.into_dyn()
            } else {
                Tensor::from_array((dims, vec![0f32; size]))?.into_dyn()
            });
        }
        let mut opts = FbankOptions::default();
        opts.frame_opts.snip_edges = false;
        opts.frame_opts.dither = 0.;
        opts.mel_opts.num_bins = BINS as i32;
        opts.mel_opts.high_freq = -400.;
        Ok(Self {
            graph,
            states,
            fbank: OnlineFbank::new(opts),
            offset: 0,
            decoder,
        })
    }

    /// Normalized 16 kHz mono PCM. Only returns a partial when decoding advanced.
    pub fn push(&mut self, pcm: &[f32]) -> Result<Option<String>> {
        let before = self.decoder.bytes.len();
        for chunk in pcm.chunks(4096) {
            self.fbank.accept_waveform(RATE as f32, chunk);
            while self.offset + WINDOW <= self.fbank.num_frames_ready() {
                self.step()?;
            }
        }
        Ok((before != self.decoder.bytes.len()).then(|| self.decoder.text()))
    }

    pub fn finish(mut self) -> Result<String> {
        self.push(&[0.; 16_000])?;
        Ok(self.decoder.text())
    }

    fn step(&mut self) -> Result<()> {
        let mut data = Vec::with_capacity(WINDOW as usize * BINS);
        for i in self.offset..self.offset + WINDOW {
            data.extend_from_slice(self.fbank.get_frame(i));
        }
        let x = Tensor::from_array(([1, WINDOW as usize, BINS], data))?;
        let mut inputs = Vec::with_capacity(1 + self.states.len());
        inputs.push(SessionInputValue::from(x));
        inputs.extend(self.states.iter().map(SessionInputValue::from));
        let outputs = self.graph.run(inputs.as_slice())?;
        let (shape, logits) = outputs[0].try_extract_tensor::<f32>()?;
        let vocabulary = self.decoder.vocab.len();
        ensure!(shape.last() == Some(&(vocabulary as i64)), "词表大小不匹配");
        for frame in logits.chunks_exact(vocabulary) {
            let (id, _) = frame
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap();
            self.decoder.accept(id);
        }
        self.states = outputs.into_iter().skip(1).map(|(_, v)| v).collect();
        self.offset += STRIDE;
        self.fbank.pop(STRIDE);
        Ok(())
    }
}

// Byte-BPE uses printable Unicode codepoints, skipping selected reserved characters.
fn byte(c: char) -> Option<u8> {
    if matches!(c, '▁' | '⁇') {
        return Some(b' ');
    }
    if c.is_ascii() {
        return Some(c as u8);
    }
    let n = c as u32;
    if (256..288).contains(&n) {
        return Some((n - 256) as u8);
    }
    if !(288..=422).contains(&n) {
        return None;
    }
    let mut b = n - 161;
    for (lo, hi) in [(306, 307), (319, 320), (329, 329), (383, 383)] {
        if (lo..=hi).contains(&n) {
            return None;
        }
        if n > hi {
            b -= hi - lo + 1;
        }
    }
    Some(b as u8)
}

struct Ctc {
    vocab: Vec<Vec<u8>>,
    previous: usize,
    bytes: Vec<u8>,
}
impl Ctc {
    fn new(tokens: &str) -> Result<Self> {
        let mut vocab = vec![];
        for line in tokens.lines() {
            let (symbol, id) = line.rsplit_once(' ').context("非法词表")?;
            ensure!(id.parse::<usize>()? == vocab.len(), "词表序号不连续");
            vocab.push(
                symbol
                    .chars()
                    .map(byte)
                    .collect::<Option<Vec<u8>>>()
                    .context("非法 BBPE 字符")?,
            );
        }
        ensure!(vocab.len() == 1000, "请使用配套中文词表");
        Ok(Self {
            vocab,
            previous: 0,
            bytes: vec![],
        })
    }
    fn accept(&mut self, id: usize) {
        if id > 2 && id != self.previous {
            self.bytes.extend_from_slice(&self.vocab[id]);
        }
        self.previous = id;
    }
    fn text(&self) -> String {
        // A BBPE token can end in the middle of a Mandarin character.
        let bytes = match std::str::from_utf8(&self.bytes) {
            Err(err) if err.error_len().is_none() => &self.bytes[..err.valid_up_to()],
            _ => self.bytes.as_slice(),
        };
        String::from_utf8_lossy(bytes).split_whitespace().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn byte_bpe() {
        assert_eq!(
            "ƎĽĥ".chars().filter_map(byte).collect::<Vec<_>>(),
            "的".as_bytes()
        );
    }
    #[test]
    fn incomplete_character_is_held_until_the_next_chunk() {
        let mut d = Ctc {
            vocab: vec![],
            previous: 0,
            bytes: "听澜".as_bytes()[..5].to_vec(),
        };
        assert_eq!(d.text(), "听");
        d.bytes.push("澜".as_bytes()[2]);
        assert_eq!(d.text(), "听澜");
    }
    #[test]
    fn blanks_separate_repeats() {
        let mut d = Ctc {
            vocab: vec![vec![], vec![], vec![], b"A".to_vec()],
            previous: 0,
            bytes: vec![],
        };
        for i in [3, 3, 0, 3, 3] {
            d.accept(i);
        }
        assert_eq!(d.text(), "AA");
    }
}
