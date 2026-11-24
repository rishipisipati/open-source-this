//! Uploaded clip checks (pure, in-memory): container sniffing from magic bytes and duration from
//! demuxing with symphonia (no decoding). The clip stays in a `Zeroizing` buffer shared by `Arc`;
//! symphonia's own read buffer is a copy we do not own (ADR section 7).

use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use symphonia::core::formats::FormatOptions;
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::TimeBase;
use zeroize::Zeroizing;

pub const MAX_CLIP_BYTES: usize = 10 * 1024 * 1024;
pub const MIN_CLIP_MS: u64 = 5_000;
pub const MAX_CLIP_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Wav,
    Mp3,
    M4a,
    Ogg,
    Webm,
}

impl ClipKind {
    fn ext(self) -> &'static str {
        match self {
            ClipKind::Wav => "wav",
            ClipKind::Mp3 => "mp3",
            ClipKind::M4a => "m4a",
            ClipKind::Ogg => "ogg",
            ClipKind::Webm => "webm",
        }
    }
}

/// Container from the first bytes (never the filename or the client's Content-Type).
pub fn sniff(b: &[u8]) -> Option<ClipKind> {
    if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        Some(ClipKind::Wav)
    } else if b.len() >= 4 && &b[0..4] == b"OggS" {
        Some(ClipKind::Ogg)
    } else if b.len() >= 4 && b[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        Some(ClipKind::Webm)
    } else if b.len() >= 12 && &b[4..8] == b"ftyp" {
        Some(ClipKind::M4a)
    } else if (b.len() >= 3 && &b[0..3] == b"ID3") || (b.len() >= 2 && b[0] == 0xFF && (b[1] & 0xE0) == 0xE0) {
        Some(ClipKind::Mp3)
    } else {
        None
    }
}

struct ClipSource {
    data: Arc<Zeroizing<Vec<u8>>>,
    pos: u64,
}

impl Read for ClipSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = (self.pos as usize).min(self.data.len());
        let n = buf.len().min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for ClipSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let len = self.data.len() as i64;
        let next = match pos {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(o) => len + o,
            SeekFrom::Current(o) => self.pos as i64 + o,
        };
        if next < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

impl MediaSource for ClipSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.data.len() as u64)
    }
}

/// Duration in ms from the container (frame count when known, else the last packet's end).
pub fn duration_ms(data: Arc<Zeroizing<Vec<u8>>>, kind: ClipKind) -> Option<u64> {
    let mss = MediaSourceStream::new(Box::new(ClipSource { data, pos: 0 }), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(kind.ext());
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?;
    let id = track.id;
    let params = track.codec_params.clone();
    if let (Some(n), Some(sr)) = (params.n_frames, params.sample_rate) {
        if n > 0 && sr > 0 {
            return Some(n * 1000 / u64::from(sr));
        }
    }
    let tb = params.time_base.or_else(|| params.sample_rate.map(|sr| TimeBase::new(1, sr)))?;
    let mut end_ts = 0u64;
    for _ in 0..2_000_000 {
        match format.next_packet() {
            Ok(p) if p.track_id() == id => end_ts = end_ts.max(p.ts().saturating_add(p.dur())),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    if end_ts == 0 {
        return None;
    }
    let t = tb.calc_time(end_ts);
    Some(t.seconds * 1000 + (t.frac * 1000.0) as u64)
}

/// A PCM16 mono WAV file (used by the preview endpoint and tests).
pub fn wav_bytes(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + samples.len() * 2);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffing() {
        assert_eq!(sniff(&wav_bytes(&[0; 10], 16000)), Some(ClipKind::Wav));
        assert_eq!(sniff(b"OggS\0\0\0\0"), Some(ClipKind::Ogg));
        assert_eq!(sniff(&[0x1A, 0x45, 0xDF, 0xA3, 0]), Some(ClipKind::Webm));
        assert_eq!(sniff(b"\0\0\0\x20ftypM4A \0"), Some(ClipKind::M4a));
        assert_eq!(sniff(b"ID3\x04"), Some(ClipKind::Mp3));
        assert_eq!(sniff(&[0xFF, 0xFB, 0x90]), Some(ClipKind::Mp3));
        assert_eq!(sniff(b"%PDF-1.7 hello"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn wav_duration() {
        let wav = wav_bytes(&vec![0i16; 16000 * 6], 16000);
        assert_eq!(duration_ms(Arc::new(Zeroizing::new(wav)), ClipKind::Wav), Some(6000));
        assert_eq!(duration_ms(Arc::new(Zeroizing::new(b"RIFF....WAVEjunk".to_vec())), ClipKind::Wav), None);
    }
}
