//! Energy VAD + endpointing over 20 ms frames (ws-protocol section 5): RMS dBFS against an
//! adaptive noise floor (EMA over non-speech frames). Speech when above floor + 10 dB and above
//! -50 dBFS; onset after 3 speech frames; end after 600 ms of silence; forced end at 30 s.

/// Samples per 20 ms frame at 16 kHz.
pub const FRAME_SAMPLES: usize = 320;
pub const SAMPLE_RATE_IN: usize = 16_000;

#[derive(Debug, Clone)]
pub struct VadConfig {
    pub speech_margin_db: f32,
    pub min_dbfs: f32,
    pub onset_frames: u32,
    pub end_silence_frames: u32,
    pub max_utterance_frames: u32,
    pub floor_alpha: f32,
    pub initial_floor_db: f32,
}

impl Default for VadConfig {
    fn default() -> Self {
        VadConfig {
            speech_margin_db: 10.0,
            min_dbfs: -50.0,
            onset_frames: 3,
            end_silence_frames: 30,
            max_utterance_frames: 1500,
            floor_alpha: 0.05,
            initial_floor_db: -60.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    Onset,
    End { forced: bool },
}

#[derive(Debug, Clone)]
pub struct Vad {
    cfg: VadConfig,
    floor_db: f32,
    speech_run: u32,
    silence_run: u32,
    in_speech: bool,
    utter_frames: u32,
}

/// RMS level of a frame in dBFS (digital silence = -100).
pub fn frame_dbfs(frame: &[i16]) -> f32 {
    if frame.is_empty() {
        return -100.0;
    }
    let sum: f64 = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum / frame.len() as f64).sqrt() / 32768.0;
    if rms <= 1e-5 {
        -100.0
    } else {
        (20.0 * rms.log10()) as f32
    }
}

impl Vad {
    pub fn new(cfg: VadConfig) -> Self {
        let floor = cfg.initial_floor_db;
        Vad { cfg, floor_db: floor, speech_run: 0, silence_run: 0, in_speech: false, utter_frames: 0 }
    }
    pub fn floor_db(&self) -> f32 {
        self.floor_db
    }
    pub fn in_speech(&self) -> bool {
        self.in_speech
    }

    /// Level of the frame; adapts the floor when the frame is not speech. Returns (dBFS, is_speech).
    pub fn level(&mut self, frame: &[i16]) -> (f32, bool) {
        let db = frame_dbfs(frame);
        let speech = db > self.floor_db + self.cfg.speech_margin_db && db > self.cfg.min_dbfs;
        // Noise floor: falls fast to quieter frames, follows non-speech at floor_alpha, and creeps
        // up slowly (~10 s) even under steady sound, so a constant fan or AGC-boosted room hiss
        // stops counting as speech instead of pinning the floor at its initial value forever.
        let alpha = if db < self.floor_db {
            0.3
        } else if !speech {
            self.cfg.floor_alpha
        } else {
            0.002
        };
        self.floor_db = (self.floor_db + alpha * (db - self.floor_db)).clamp(-90.0, -20.0);
        (db, speech)
    }

    /// Feed one 20 ms frame; returns an onset or end-of-speech event.
    pub fn process(&mut self, frame: &[i16]) -> Option<VadEvent> {
        let (_, speech) = self.level(frame);
        if !self.in_speech {
            if speech {
                self.speech_run += 1;
                if self.speech_run >= self.cfg.onset_frames {
                    self.in_speech = true;
                    self.utter_frames = self.speech_run;
                    self.silence_run = 0;
                    return Some(VadEvent::Onset);
                }
            } else {
                self.speech_run = 0;
            }
            return None;
        }
        self.utter_frames += 1;
        if speech {
            self.silence_run = 0;
        } else {
            self.silence_run += 1;
        }
        if self.silence_run >= self.cfg.end_silence_frames {
            self.end();
            return Some(VadEvent::End { forced: false });
        }
        if self.utter_frames >= self.cfg.max_utterance_frames {
            self.end();
            return Some(VadEvent::End { forced: true });
        }
        None
    }

    /// Enter the in-speech state directly (barge-in: the interrupting speech is the next utterance).
    pub fn force_onset(&mut self, frames_so_far: u32) {
        self.in_speech = true;
        self.utter_frames = frames_so_far;
        self.silence_run = 0;
        self.speech_run = frames_so_far;
    }

    fn end(&mut self) {
        self.in_speech = false;
        self.speech_run = 0;
        self.silence_run = 0;
        self.utter_frames = 0;
    }

    /// Mute or PTT gate change: forget the current utterance state (keeps the floor).
    pub fn reset(&mut self) {
        self.end();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn tone(amp: f32) -> Vec<i16> {
        (0..FRAME_SAMPLES)
            .map(|i| (amp * 32767.0 * (i as f32 * 2.0 * std::f32::consts::PI * 220.0 / 16000.0).sin()) as i16)
            .collect()
    }

    #[test]
    fn dbfs_levels() {
        assert_eq!(frame_dbfs(&[0; 320]), -100.0);
        let db = frame_dbfs(&tone(0.5));
        assert!((-10.0..-8.0).contains(&db), "{db}");
    }

    #[test]
    fn onset_after_three_frames_and_end_after_600ms() {
        let mut v = Vad::new(VadConfig::default());
        let quiet = tone(0.0005);
        let loud = tone(0.3);
        for _ in 0..20 {
            assert_eq!(v.process(&quiet), None);
        }
        assert_eq!(v.process(&loud), None);
        assert_eq!(v.process(&loud), None);
        assert_eq!(v.process(&loud), Some(VadEvent::Onset));
        for _ in 0..29 {
            assert_eq!(v.process(&quiet), None);
        }
        assert_eq!(v.process(&quiet), Some(VadEvent::End { forced: false }));
        assert!(!v.in_speech());
    }

    #[test]
    fn short_blip_is_not_speech_and_quiet_floor_adapts() {
        let mut v = Vad::new(VadConfig::default());
        let loud = tone(0.3);
        let quiet = tone(0.0005);
        assert_eq!(v.process(&loud), None);
        assert_eq!(v.process(&quiet), None);
        assert_eq!(v.process(&loud), None);
        assert_eq!(v.process(&loud), None);
        assert!(!v.in_speech());
        // Below -50 dBFS is never speech, even over a very low floor.
        let soft = tone(0.002);
        for _ in 0..50 {
            assert_eq!(v.process(&soft), None);
        }
    }

    #[test]
    fn forced_end_at_max_length() {
        let mut v = Vad::new(VadConfig { max_utterance_frames: 10, ..VadConfig::default() });
        let loud = tone(0.3);
        let mut events = Vec::new();
        for _ in 0..12 {
            if let Some(e) = v.process(&loud) {
                events.push(e);
            }
        }
        assert_eq!(events, vec![VadEvent::Onset, VadEvent::End { forced: true }]);
    }
}

#[cfg(test)]
mod floor_tests {
    use super::*;

    #[test]
    fn steady_room_noise_becomes_the_floor() {
        // AGC-boosted hiss at -45 dBFS: above the initial floor + margin, so it starts as "speech".
        let mut v = Vad::new(VadConfig::default());
        let hiss: Vec<i16> = (0..FRAME_SAMPLES).map(|i| if i % 2 == 0 { 184 } else { -184 }).collect();
        let db = frame_dbfs(&hiss);
        assert!(db > -47.0 && db < -43.0, "{db}");
        assert!(v.level(&hiss).1, "starts above floor + margin");
        for _ in 0..1500 {
            v.level(&hiss); // 30 s
        }
        assert!(!v.level(&hiss).1, "after a while the hiss is the floor, not speech");
    }
}
