//! Fixed-capacity PCM buffers for call audio. The backing `Vec` is allocated once at its maximum
//! length and never grows (so no reallocation leaves an unzeroed copy behind); `used` marks the
//! valid prefix. `wipe` zeroes the WHOLE allocation, not just the used part.

use zeroize::{Zeroize, Zeroizing};

pub struct FixedPcm {
    data: Zeroizing<Vec<i16>>,
    used: usize,
}

impl FixedPcm {
    pub fn new(capacity: usize) -> Self {
        FixedPcm { data: Zeroizing::new(vec![0i16; capacity]), used: 0 }
    }
    pub fn capacity(&self) -> usize {
        self.data.len()
    }
    pub fn len(&self) -> usize {
        self.used
    }
    pub fn is_empty(&self) -> bool {
        self.used == 0
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.used
    }
    /// Append as much of `samples` as fits; returns how many were copied.
    pub fn push(&mut self, samples: &[i16]) -> usize {
        let n = samples.len().min(self.remaining());
        self.data[self.used..self.used + n].copy_from_slice(&samples[..n]);
        self.used += n;
        n
    }
    pub fn samples(&self) -> &[i16] {
        &self.data[..self.used]
    }
    /// Zero every sample of the allocation and reset.
    pub fn wipe(&mut self) {
        self.data.as_mut_slice().zeroize();
        self.used = 0;
    }
    /// Test hook (G4): the full allocation, including the unused tail.
    pub fn raw(&self) -> &[i16] {
        &self.data
    }
}

/// Fixed-size ring of the most recent samples (pre-roll). Same zeroing rules as `FixedPcm`.
pub struct PcmRing {
    data: Zeroizing<Vec<i16>>,
    head: usize,
    filled: usize,
}

impl PcmRing {
    pub fn new(capacity: usize) -> Self {
        PcmRing { data: Zeroizing::new(vec![0i16; capacity.max(1)]), head: 0, filled: 0 }
    }
    pub fn len(&self) -> usize {
        self.filled
    }
    pub fn is_empty(&self) -> bool {
        self.filled == 0
    }
    pub fn push(&mut self, samples: &[i16]) {
        let cap = self.data.len();
        for &s in samples {
            self.data[self.head] = s;
            self.head = (self.head + 1) % cap;
        }
        self.filled = (self.filled + samples.len()).min(cap);
    }
    /// Copy the ring's content, oldest first, into `out`.
    pub fn drain_into(&mut self, out: &mut FixedPcm) {
        let cap = self.data.len();
        let start = (self.head + cap - self.filled) % cap;
        let first = (cap - start).min(self.filled);
        out.push(&self.data[start..start + first]);
        out.push(&self.data[..self.filled - first]);
        self.wipe();
    }
    pub fn wipe(&mut self) {
        self.data.as_mut_slice().zeroize();
        self.head = 0;
        self.filled = 0;
    }
    pub fn raw(&self) -> &[i16] {
        &self.data
    }
}

/// PCM16 LE bytes -> samples (odd trailing byte ignored).
pub fn le_bytes_to_samples(bytes: &[u8], out: &mut Vec<i16>) {
    out.extend(bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_never_grows_and_wipes_everything() {
        let mut b = FixedPcm::new(8);
        assert_eq!(b.push(&[1, 2, 3]), 3);
        assert_eq!(b.push(&[4, 5, 6, 7, 8, 9, 10]), 5);
        assert_eq!(b.len(), 8);
        assert_eq!(b.capacity(), 8);
        b.wipe();
        assert!(b.is_empty());
        assert!(b.raw().iter().all(|&s| s == 0));
    }

    #[test]
    fn ring_keeps_latest_in_order() {
        let mut r = PcmRing::new(4);
        r.push(&[1, 2, 3]);
        r.push(&[4, 5, 6]);
        let mut out = FixedPcm::new(10);
        r.drain_into(&mut out);
        assert_eq!(out.samples(), &[3, 4, 5, 6]);
        assert!(r.raw().iter().all(|&s| s == 0));
        assert!(r.is_empty());
    }

    #[test]
    fn bytes_to_samples() {
        let mut v = Vec::new();
        le_bytes_to_samples(&[0x01, 0x00, 0xff, 0xff, 0x7f], &mut v);
        assert_eq!(v, vec![1, -1]);
    }
}
