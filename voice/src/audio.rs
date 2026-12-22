use crate::RATE;
use anyhow::{Result, ensure};

/// Streaming area resampling with persistent fractional position across callbacks.
pub struct Mono {
    rate: u32,
    channels: usize,
    weight: u32,
    sum: f32,
}
impl Mono {
    pub fn new(rate: u32, channels: u16) -> Result<Self> {
        ensure!(
            (8000..=384000).contains(&rate) && (1..=32).contains(&channels),
            "不支持的音频格式"
        );
        Ok(Self {
            rate,
            channels: channels as usize,
            weight: 0,
            sum: 0.,
        })
    }
    pub fn convert(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for frame in input.chunks_exact(self.channels) {
            let mono = (frame.iter().sum::<f32>() / self.channels as f32).clamp(-1., 1.);
            let mut left = RATE;
            while left != 0 {
                let n = left.min(self.rate - self.weight);
                self.sum += mono * n as f32;
                self.weight += n;
                left -= n;
                if self.weight == self.rate {
                    out.push(self.sum / self.rate as f32);
                    self.sum = 0.;
                    self.weight = 0;
                }
            }
        }
    }
}

/// Simple endpoint detector for deliberate short commands. Feed 20 ms frames.
#[derive(Default)]
pub struct Endpoint {
    voiced: u16,
    quiet: u16,
    started: bool,
}
impl Endpoint {
    pub fn started(&self) -> bool {
        self.started
    }
    pub fn feed(&mut self, frame: &[f32]) -> bool {
        let power = frame.iter().map(|x| x * x).sum::<f32>();
        if power > frame.len() as f32 * 0.0001 {
            self.voiced += 1;
            self.quiet = 0;
            self.started |= self.voiced >= 4;
        } else {
            self.voiced = 0;
            self.quiet += 1;
        }
        self.started && self.quiet >= 45
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stereo() {
        let mut r = Mono::new(44100, 2).unwrap();
        let mut out = vec![];
        for part in vec![0.4; 88200].chunks(2048) {
            r.convert(part, &mut out);
        }
        assert_eq!(out.len(), 16000);
        assert!(out.iter().all(|x| (x - 0.4).abs() < 1e-5));
    }
    #[test]
    fn leading_quiet_does_not_finish() {
        let mut v = Endpoint::default();
        for _ in 0..100 {
            assert!(!v.feed(&[0.; 320]));
        }
        for _ in 0..4 {
            assert!(!v.feed(&[0.2; 320]));
        }
        for _ in 0..44 {
            assert!(!v.feed(&[0.; 320]));
        }
        assert!(v.feed(&[0.; 320]));
    }
}
