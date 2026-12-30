//! Random-access ZIP reader (owner: ingest). Central directory first, ZIP64, stored +
//! deflate (miniz_oxide), per-entry decompressed-size cap enforced while inflating (sizes in
//! headers are never trusted), media never decompressed (see `parse::detect`).
//!
//! Everything reads through `RandomAccess::read_at` in bounded chunks, so a 4 GB archive
//! never has to be in memory. Nothing here panics on malformed input.

use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

/// A byte source read by offset. Native: slices/files. Wasm: `File` via FileReaderSync.
pub trait RandomAccess {
    fn len(&self) -> u64;
    /// Fill `buf` from `offset`. Errors when the file vanished or is unreadable.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ReadError>;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// The browser says the file is gone or changed (deleted from disk).
    NotReadable,
    OutOfRange,
}

impl RandomAccess for Vec<u8> {
    fn len(&self) -> u64 {
        self.as_slice().len() as u64
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ReadError> {
        read_slice(self.as_slice(), offset, buf)
    }
}

/// Borrowed byte slice as a source (tests, fuzzing, nested buffers).
pub struct SliceSource<'a>(pub &'a [u8]);

impl RandomAccess for SliceSource<'_> {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ReadError> {
        read_slice(self.0, offset, buf)
    }
}

fn read_slice(data: &[u8], offset: u64, buf: &mut [u8]) -> Result<(), ReadError> {
    let start = usize::try_from(offset).map_err(|_| ReadError::OutOfRange)?;
    let end = start.checked_add(buf.len()).ok_or(ReadError::OutOfRange)?;
    let src = data.get(start..end).ok_or(ReadError::OutOfRange)?;
    buf.copy_from_slice(src);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Stored,
    Deflate,
    Other(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub method: Method,
    pub local_header_offset: u64,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub encrypted: bool,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipError {
    NotZip,
    Truncated,
    TooManyEntries,
    TooLarge,
    Unsupported,
    Encrypted,
    Corrupt,
    Read(ReadError),
}

impl From<ReadError> for ZipError {
    fn from(e: ReadError) -> Self {
        match e {
            ReadError::OutOfRange => ZipError::Truncated,
            other => ZipError::Read(other),
        }
    }
}

const EOCD_SIG: u32 = 0x0605_4b50;
const EOCD64_LOC_SIG: u32 = 0x0706_4b50;
const EOCD64_SIG: u32 = 0x0606_4b50;
const CDH_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;
/// Largest read we ever issue (bounds worker memory per call).
pub const CHUNK: usize = 1 << 20;

fn u16le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn u64le(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// True if the first bytes look like a ZIP (local header or empty-archive EOCD).
pub fn looks_like_zip(src: &mut dyn RandomAccess) -> bool {
    let mut b = [0u8; 4];
    if src.len() < 22 || src.read_at(0, &mut b).is_err() {
        return false;
    }
    let sig = u32::from_le_bytes(b);
    sig == LFH_SIG || sig == EOCD_SIG
}

/// List entries from the central directory (never from local headers).
pub fn list(src: &mut dyn RandomAccess, max_entries: u32) -> Result<Vec<Entry>, ZipError> {
    let len = src.len();
    if len < 22 {
        return Err(ZipError::NotZip);
    }
    // EOCD is in the last 22 + 65535 bytes.
    let tail_len = len.min(22 + 65_535);
    let tail_start = len - tail_len;
    let mut tail = vec![0u8; tail_len as usize];
    src.read_at(tail_start, &mut tail)?;
    let eocd = (0..=tail.len() - 22)
        .rev()
        .find(|&i| u32le(&tail, i) == Some(EOCD_SIG))
        .ok_or(ZipError::NotZip)?;
    let mut count = u64::from(u16le(&tail, eocd + 10).ok_or(ZipError::Corrupt)?);
    let mut cd_size = u64::from(u32le(&tail, eocd + 12).ok_or(ZipError::Corrupt)?);
    let mut cd_off = u64::from(u32le(&tail, eocd + 16).ok_or(ZipError::Corrupt)?);

    // ZIP64: locator sits right before the EOCD.
    if eocd >= 20 && u32le(&tail, eocd - 20) == Some(EOCD64_LOC_SIG) {
        let rec_off = u64le(&tail, eocd - 20 + 8).ok_or(ZipError::Corrupt)?;
        let mut rec = [0u8; 56];
        src.read_at(rec_off, &mut rec)?;
        if u32le(&rec, 0) != Some(EOCD64_SIG) {
            return Err(ZipError::Corrupt);
        }
        count = u64le(&rec, 32).ok_or(ZipError::Corrupt)?;
        cd_size = u64le(&rec, 40).ok_or(ZipError::Corrupt)?;
        cd_off = u64le(&rec, 48).ok_or(ZipError::Corrupt)?;
    }
    if count > u64::from(max_entries) {
        return Err(ZipError::TooManyEntries);
    }
    if cd_off.checked_add(cd_size).is_none_or(|end| end > len) {
        return Err(ZipError::Truncated);
    }
    // A central directory header is at least 46 bytes.
    if count.saturating_mul(46) > cd_size {
        return Err(ZipError::Corrupt);
    }

    let mut entries = Vec::with_capacity(count.min(4096) as usize);
    let mut reader = ChunkReader::new(src, cd_off, cd_size);
    for _ in 0..count {
        let h = reader.take(46)?;
        if u32le(&h, 0) != Some(CDH_SIG) {
            return Err(ZipError::Corrupt);
        }
        let flags = u16le(&h, 8).unwrap_or(0);
        let method = match u16le(&h, 10).unwrap_or(0) {
            0 => Method::Stored,
            8 => Method::Deflate,
            m => Method::Other(m),
        };
        let mut csize = u64::from(u32le(&h, 20).unwrap_or(0));
        let mut usize_ = u64::from(u32le(&h, 24).unwrap_or(0));
        let name_len = usize::from(u16le(&h, 28).unwrap_or(0));
        let extra_len = usize::from(u16le(&h, 30).unwrap_or(0));
        let comment_len = usize::from(u16le(&h, 32).unwrap_or(0));
        let mut lho = u64::from(u32le(&h, 42).unwrap_or(0));
        let name_bytes = reader.take(name_len)?;
        let extra = reader.take(extra_len)?;
        reader.skip(comment_len)?;

        // ZIP64 extended info: fields appear only for values saturated at 0xFFFFFFFF.
        let mut i = 0;
        while i + 4 <= extra.len() {
            let id = u16le(&extra, i).unwrap_or(0);
            let sz = usize::from(u16le(&extra, i + 2).unwrap_or(0));
            let body = extra.get(i + 4..i + 4 + sz).unwrap_or(&[]);
            if id == 0x0001 {
                let mut p = 0;
                for field in [&mut usize_, &mut csize, &mut lho] {
                    if *field == 0xFFFF_FFFF {
                        if let Some(v) = u64le(body, p) {
                            *field = v;
                        }
                        p += 8;
                    }
                }
            }
            i += 4 + sz;
        }

        // Flag bit 11 = UTF-8; otherwise CP437, which is ASCII for every name Meta uses.
        let name = String::from_utf8(name_bytes)
            .unwrap_or_else(|e| e.into_bytes().iter().map(|&b| if b < 0x80 { b as char } else { '?' }).collect());
        entries.push(Entry {
            name,
            method,
            local_header_offset: lho,
            compressed_size: csize,
            uncompressed_size: usize_,
            encrypted: flags & 1 != 0,
        });
    }
    Ok(entries)
}

/// Sequential reader over a byte range, buffering ≤ CHUNK at a time.
struct ChunkReader<'a> {
    src: &'a mut dyn RandomAccess,
    pos: u64,
    end: u64,
    buf: Vec<u8>,
    at: usize,
}

impl<'a> ChunkReader<'a> {
    fn new(src: &'a mut dyn RandomAccess, start: u64, len: u64) -> Self {
        ChunkReader { src, pos: start, end: start.saturating_add(len), buf: Vec::new(), at: 0 }
    }
    fn fill(&mut self, need: usize) -> Result<(), ZipError> {
        let have = self.buf.len() - self.at;
        if have >= need {
            return Ok(());
        }
        let want = (CHUNK.max(need) - have) as u64;
        let n = want.min(self.end - self.pos) as usize;
        if have + n < need {
            return Err(ZipError::Truncated);
        }
        self.buf.drain(..self.at);
        self.at = 0;
        let old = self.buf.len();
        self.buf.resize(old + n, 0);
        self.src.read_at(self.pos, &mut self.buf[old..])?;
        self.pos += n as u64;
        Ok(())
    }
    fn take(&mut self, n: usize) -> Result<Vec<u8>, ZipError> {
        self.fill(n)?;
        let out = self.buf[self.at..self.at + n].to_vec();
        self.at += n;
        Ok(out)
    }
    fn skip(&mut self, n: usize) -> Result<(), ZipError> {
        self.fill(n)?;
        self.at += n;
        Ok(())
    }
}

/// Offset of the entry's data (after its local header).
fn data_offset(src: &mut dyn RandomAccess, e: &Entry) -> Result<u64, ZipError> {
    let mut h = [0u8; 30];
    src.read_at(e.local_header_offset, &mut h)?;
    if u32le(&h, 0) != Some(LFH_SIG) {
        return Err(ZipError::Corrupt);
    }
    let n = u64::from(u16le(&h, 26).unwrap_or(0)) + u64::from(u16le(&h, 28).unwrap_or(0));
    let off = e.local_header_offset + 30 + n;
    if off.checked_add(e.compressed_size).is_none_or(|end| end > src.len()) {
        return Err(ZipError::Truncated);
    }
    Ok(off)
}

/// Streaming decompressor for one entry. Yields chunks of decompressed bytes; fails with
/// `TooLarge` as soon as the running total passes `cap`.
pub struct EntryStream<'a> {
    src: &'a mut dyn RandomAccess,
    method: Method,
    pos: u64,
    end: u64,
    cap: u64,
    total: u64,
    inflater: Option<Box<InflateState>>,
    inbuf: Vec<u8>,
    in_at: usize,
    out: Vec<u8>,
    done: bool,
}

impl<'a> EntryStream<'a> {
    pub fn open(src: &'a mut dyn RandomAccess, e: &Entry, cap: u64) -> Result<Self, ZipError> {
        if e.encrypted {
            return Err(ZipError::Encrypted);
        }
        let inflater = match e.method {
            Method::Stored => None,
            Method::Deflate => Some(InflateState::new_boxed(DataFormat::Raw)),
            Method::Other(_) => return Err(ZipError::Unsupported),
        };
        let start = data_offset(src, e)?;
        Ok(EntryStream {
            src,
            method: e.method,
            pos: start,
            end: start + e.compressed_size,
            cap,
            total: 0,
            inflater,
            inbuf: Vec::new(),
            in_at: 0,
            out: vec![0u8; 64 * 1024],
            done: false,
        })
    }

    /// Bytes of compressed input consumed so far (for progress).
    pub fn consumed(&self) -> u64 {
        self.pos
    }

    /// Next chunk of decompressed data, or `None` at the end.
    pub fn next_chunk(&mut self) -> Result<Option<&[u8]>, ZipError> {
        if self.done {
            return Ok(None);
        }
        match self.method {
            Method::Stored => {
                let n = (self.end - self.pos).min(64 * 1024) as usize;
                if n == 0 {
                    self.done = true;
                    return Ok(None);
                }
                self.account(n)?;
                self.out.resize(n.max(self.out.len()), 0);
                self.src.read_at(self.pos, &mut self.out[..n])?;
                self.pos += n as u64;
                Ok(Some(&self.out[..n]))
            }
            _ => self.inflate_chunk(),
        }
    }

    fn account(&mut self, n: usize) -> Result<(), ZipError> {
        self.total += n as u64;
        if self.total > self.cap {
            self.done = true;
            return Err(ZipError::TooLarge);
        }
        Ok(())
    }

    fn inflate_chunk(&mut self) -> Result<Option<&[u8]>, ZipError> {
        loop {
            if self.in_at >= self.inbuf.len() && self.pos < self.end {
                let n = (self.end - self.pos).min(256 * 1024) as usize;
                self.inbuf.resize(n, 0);
                self.src.read_at(self.pos, &mut self.inbuf)?;
                self.pos += n as u64;
                self.in_at = 0;
            }
            let input_done = self.pos >= self.end;
            let Some(state) = self.inflater.as_mut() else {
                return Err(ZipError::Corrupt);
            };
            // Never MZFlush::Finish: it asks for all output in one call.
            let r = inflate(state, &self.inbuf[self.in_at..], &mut self.out, MZFlush::None);
            self.in_at += r.bytes_consumed;
            let produced = r.bytes_written;
            match r.status {
                Ok(MZStatus::StreamEnd) => self.done = true,
                Ok(_) => {}
                Err(MZError::Buf) => {
                    if produced == 0 && input_done && self.in_at >= self.inbuf.len() {
                        self.done = true;
                        return Err(ZipError::Truncated);
                    }
                }
                Err(_) => {
                    self.done = true;
                    return Err(ZipError::Corrupt);
                }
            }
            if produced > 0 {
                self.account(produced)?;
                return Ok(Some(&self.out[..produced]));
            }
            if self.done {
                return Ok(None);
            }
            if input_done && self.in_at >= self.inbuf.len() && r.bytes_consumed == 0 {
                self.done = true;
                return Err(ZipError::Truncated);
            }
        }
    }
}

/// Decompress one entry fully, refusing to exceed `cap` bytes.
pub fn read_entry(src: &mut dyn RandomAccess, e: &Entry, cap: u64) -> Result<Vec<u8>, ZipError> {
    if e.uncompressed_size > cap && e.method == Method::Stored {
        return Err(ZipError::TooLarge);
    }
    let mut s = EntryStream::open(src, e, cap)?;
    // Header sizes are a hint for capacity only, never trusted beyond 1 MiB.
    let mut out = Vec::with_capacity(e.uncompressed_size.min(1 << 20) as usize);
    while let Some(c) = s.next_chunk()? {
        out.extend_from_slice(c);
    }
    Ok(out)
}

/// First up to `n` decompressed bytes (for magic-number checks) without inflating the rest.
pub fn peek_entry(src: &mut dyn RandomAccess, e: &Entry, n: usize) -> Result<Vec<u8>, ZipError> {
    let mut s = EntryStream::open(src, e, u64::MAX)?;
    let mut out = Vec::new();
    while out.len() < n {
        match s.next_chunk()? {
            Some(c) => out.extend_from_slice(&c[..c.len().min(n - out.len())]),
            None => break,
        }
    }
    Ok(out)
}

/// Inflate a raw DEFLATE stream, failing instead of growing past `cap` bytes.
pub fn inflate_capped(data: &[u8], cap: usize) -> Result<Vec<u8>, ZipError> {
    miniz_oxide::inflate::decompress_to_vec_with_limit(data, cap).map_err(|e| {
        if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
            ZipError::TooLarge
        } else {
            ZipError::Corrupt
        }
    })
}

// ---------------- writer (samplegen and tests) ----------------

/// Minimal ZIP writer: deflate (or stored) entries, optional ZIP64 records. Used by samplegen
/// and tests; never by the browser path.
pub struct ZipWriter {
    buf: Vec<u8>,
    central: Vec<u8>,
    count: u64,
    force_zip64: bool,
}

impl ZipWriter {
    pub fn new() -> Self {
        ZipWriter { buf: Vec::new(), central: Vec::new(), count: 0, force_zip64: false }
    }
    /// Always write ZIP64 records (tests exercise the ZIP64 path with small files).
    pub fn zip64(mut self) -> Self {
        self.force_zip64 = true;
        self
    }

    pub fn add(&mut self, name: &str, data: &[u8], level: u8) {
        let (method, body) = if level == 0 {
            (0u16, data.to_vec())
        } else {
            (8u16, miniz_oxide::deflate::compress_to_vec(data, level))
        };
        self.add_raw(name, method, &body, crc32(data), data.len() as u64);
    }

    /// Add an entry whose body is already compressed (`method` 0 = stored, 8 = deflate).
    pub fn add_raw(&mut self, name: &str, method: u16, body: &[u8], crc: u32, uncompressed_len: u64) {
        let data_len = uncompressed_len;
        let off = self.buf.len() as u64;
        let z64 = self.force_zip64;
        let sat = |v: u64| if z64 { 0xFFFF_FFFFu32 } else { v as u32 };
        let mut extra = Vec::new();
        if z64 {
            extra.extend_from_slice(&1u16.to_le_bytes());
            extra.extend_from_slice(&24u16.to_le_bytes());
            extra.extend_from_slice(&data_len.to_le_bytes());
            extra.extend_from_slice(&(body.len() as u64).to_le_bytes());
            extra.extend_from_slice(&off.to_le_bytes());
        }
        // local header (sizes repeated plainly; the reader never trusts them)
        let b = &mut self.buf;
        b.extend_from_slice(&LFH_SIG.to_le_bytes());
        b.extend_from_slice(&(if z64 { 45u16 } else { 20u16 }).to_le_bytes());
        b.extend_from_slice(&0x0800u16.to_le_bytes());
        b.extend_from_slice(&method.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // time/date: fixed for determinism
        b.extend_from_slice(&crc.to_le_bytes());
        b.extend_from_slice(&(body.len() as u32).to_le_bytes());
        b.extend_from_slice(&(data_len as u32).to_le_bytes());
        b.extend_from_slice(&(name.len() as u16).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(name.as_bytes());
        b.extend_from_slice(body);
        // central header
        let c = &mut self.central;
        c.extend_from_slice(&CDH_SIG.to_le_bytes());
        c.extend_from_slice(&(if z64 { 45u16 } else { 20u16 }).to_le_bytes());
        c.extend_from_slice(&(if z64 { 45u16 } else { 20u16 }).to_le_bytes());
        c.extend_from_slice(&0x0800u16.to_le_bytes());
        c.extend_from_slice(&method.to_le_bytes());
        c.extend_from_slice(&0u32.to_le_bytes());
        c.extend_from_slice(&crc.to_le_bytes());
        c.extend_from_slice(&sat(body.len() as u64).to_le_bytes());
        c.extend_from_slice(&sat(data_len).to_le_bytes());
        c.extend_from_slice(&(name.len() as u16).to_le_bytes());
        c.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        c.extend_from_slice(&[0u8; 6]); // comment len, disk, internal attrs
        c.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        c.extend_from_slice(&sat(off).to_le_bytes());
        c.extend_from_slice(name.as_bytes());
        c.extend_from_slice(&extra);
        self.count += 1;
    }

    pub fn finish(mut self) -> Vec<u8> {
        let cd_off = self.buf.len() as u64;
        let cd_size = self.central.len() as u64;
        self.buf.extend_from_slice(&self.central);
        let z64 = self.force_zip64;
        if z64 {
            let rec_off = self.buf.len() as u64;
            let b = &mut self.buf;
            b.extend_from_slice(&EOCD64_SIG.to_le_bytes());
            b.extend_from_slice(&44u64.to_le_bytes());
            b.extend_from_slice(&45u16.to_le_bytes());
            b.extend_from_slice(&45u16.to_le_bytes());
            b.extend_from_slice(&[0u8; 8]);
            b.extend_from_slice(&self.count.to_le_bytes());
            b.extend_from_slice(&self.count.to_le_bytes());
            b.extend_from_slice(&cd_size.to_le_bytes());
            b.extend_from_slice(&cd_off.to_le_bytes());
            b.extend_from_slice(&EOCD64_LOC_SIG.to_le_bytes());
            b.extend_from_slice(&0u32.to_le_bytes());
            b.extend_from_slice(&rec_off.to_le_bytes());
            b.extend_from_slice(&1u32.to_le_bytes());
        }
        let b = &mut self.buf;
        b.extend_from_slice(&EOCD_SIG.to_le_bytes());
        b.extend_from_slice(&[0u8; 4]);
        let n16 = if z64 { 0xFFFF } else { self.count.min(0xFFFF) as u16 };
        b.extend_from_slice(&n16.to_le_bytes());
        b.extend_from_slice(&n16.to_le_bytes());
        b.extend_from_slice(&(if z64 { 0xFFFF_FFFF } else { cd_size as u32 }).to_le_bytes());
        b.extend_from_slice(&(if z64 { 0xFFFF_FFFF } else { cd_off as u32 }).to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        self.buf
    }
}

impl Default for ZipWriter {
    fn default() -> Self {
        Self::new()
    }
}

const CRC_TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
};

/// Streaming CRC-32 (IEEE). Start with 0; feed chunks; the result is the final CRC.
pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in data {
        c = CRC_TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

/// CRC-32 (IEEE); only the writer uses it.
pub fn crc32(data: &[u8]) -> u32 {
    crc32_update(0, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(z64: bool) -> Vec<u8> {
        let mut w = if z64 { ZipWriter::new().zip64() } else { ZipWriter::new() };
        w.add("a/hello.json", b"{\"x\":1}", 6);
        w.add("b/stored.txt", b"plain text", 0);
        w.add("c/big.txt", &vec![b'a'; 300_000], 9);
        w.finish()
    }

    #[test]
    fn round_trip_plain_and_zip64() {
        for z64 in [false, true] {
            let mut z = sample(z64);
            let es = list(&mut z, 100).unwrap();
            assert_eq!(es.len(), 3);
            assert_eq!(read_entry(&mut z, &es[0], 1000).unwrap(), b"{\"x\":1}");
            assert_eq!(read_entry(&mut z, &es[1], 1000).unwrap(), b"plain text");
            assert_eq!(read_entry(&mut z, &es[2], 400_000).unwrap().len(), 300_000);
            assert_eq!(read_entry(&mut z, &es[2], 1000), Err(ZipError::TooLarge));
            assert_eq!(peek_entry(&mut z, &es[2], 4).unwrap(), b"aaaa");
        }
    }

    #[test]
    fn cap_ignores_lying_header() {
        let mut z = sample(false);
        let mut es = list(&mut z, 100).unwrap();
        es[2].uncompressed_size = 10; // header claims tiny
        assert_eq!(read_entry(&mut z, &es[2], 1000), Err(ZipError::TooLarge));
    }

    #[test]
    fn garbage_is_not_zip() {
        let mut g = b"hello world, this is not a zip file at all".to_vec();
        assert_eq!(list(&mut g, 10), Err(ZipError::NotZip));
        let mut z = sample(false);
        z.truncate(z.len() - 30);
        assert!(list(&mut z, 10).is_err());
    }

    #[test]
    fn crc_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
