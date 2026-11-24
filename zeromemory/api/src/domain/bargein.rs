//! Barge-in detector used while the agent is thinking or speaking: speech louder than the noise
//! floor + 16 dB (stricter than the VAD's 10 dB, to ignore residual echo) for >= 200 ms (10 frames).

/// Absolute loudness a barge-in needs (dBFS).
pub const MIN_BARGE_DBFS: f32 = -38.0;

#[derive(Debug, Clone)]
pub struct BargeIn {
    margin_db: f32,
    frames_needed: u32,
    run: u32,
}

impl Default for BargeIn {
    fn default() -> Self {
        // 400 ms of clearly-voiced sound (16 dB over the floor and louder than -38 dBFS, i.e. someone
        // talking into the mic, not speaker echo or room noise) interrupts the agent.
        BargeIn { margin_db: 16.0, frames_needed: 20, run: 0 }
    }
}

impl BargeIn {
    /// Feed one frame's level; true when the user has talked over the agent long enough.
    pub fn feed(&mut self, db: f32, floor_db: f32) -> bool {
        if db > floor_db + self.margin_db && db > MIN_BARGE_DBFS {
            self.run += 1;
        } else {
            self.run = 0;
        }
        if self.run >= self.frames_needed {
            self.run = 0;
            return true;
        }
        false
    }
    pub fn frames_needed(&self) -> u32 {
        self.frames_needed
    }
    pub fn reset(&mut self) {
        self.run = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_400ms_of_loud_voice_above_floor_plus_16() {
        let mut b = BargeIn::default();
        for _ in 0..19 {
            assert!(!b.feed(-20.0, -60.0));
        }
        assert!(b.feed(-20.0, -60.0));
        // 12 dB over the floor is speech for the VAD but not loud enough to interrupt.
        for _ in 0..60 {
            assert!(!b.feed(-48.0, -60.0));
        }
        // Speaker echo / room noise: 20 dB over a quiet floor but quieter than -38 dBFS.
        for _ in 0..60 {
            assert!(!b.feed(-42.0, -62.0));
        }
        // A gap resets the run.
        for _ in 0..19 {
            b.feed(-20.0, -60.0);
        }
        assert!(!b.feed(-70.0, -60.0));
        assert!(!b.feed(-20.0, -60.0));
    }
}
