//! Thin wasm-bindgen layer for the Tells worker (owner: analysis). All logic is in
//! tells-core. JS side: web/src/worker/ (protocol in web/src/lib/protocol.ts).
//!
//! The worker defines `globalThis.__tellsReadRange(handle, offset, len, dst) -> bool`
//! (FileReaderSync over the File registered under `handle`). Every byte the engine
//! reads comes through that function.

use tells_core::session::{Session, SourceFile};
use tells_core::time::TzTable;
use tells_core::view::Choices;
use tells_core::zipread::{RandomAccess, ReadError};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = globalThis, js_name = __tellsReadRange)]
    fn read_range(handle: u32, offset: f64, len: u32, dst: &mut [u8]) -> bool;
}

struct JsFile {
    handle: u32,
    size: u64,
}

impl RandomAccess for JsFile {
    fn len(&self) -> u64 {
        self.size
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ReadError> {
        if offset.saturating_add(buf.len() as u64) > self.size {
            return Err(ReadError::OutOfRange);
        }
        let len = u32::try_from(buf.len()).map_err(|_| ReadError::OutOfRange)?;
        if read_range(self.handle, offset as f64, len, buf) { Ok(()) } else { Err(ReadError::NotReadable) }
    }
}

#[wasm_bindgen]
pub struct Engine {
    session: Session,
}

#[wasm_bindgen]
impl Engine {
    /// `choices_json`: protocol `Choices`; `quarantine`: FileIds to record as skipped.
    #[wasm_bindgen(constructor)]
    pub fn new(choices_json: &str, quarantine: Vec<String>) -> Engine {
        let choices: Choices = serde_json::from_str(choices_json).unwrap_or_default();
        Engine { session: Session::new(choices, quarantine) }
    }

    /// Flat `[utcStart, offset, ...]` seconds from Intl, for zone `name`.
    pub fn set_timezone(&mut self, name: &str, flat: &[f64]) {
        self.session.set_tz(TzTable::from_flat(name, flat));
    }

    /// Parse a registered File. `progress(bytesDone)` is called periodically.
    pub fn add_file(
        &mut self,
        handle: u32,
        file_id: String,
        name: String,
        size: f64,
        sample: bool,
        progress: &js_sys::Function,
    ) {
        let src = Box::new(JsFile { handle, size: size as u64 });
        let mut cb = |done: u64| {
            let _ = progress.call1(&JsValue::NULL, &JsValue::from_f64(done as f64));
        };
        self.session.add_file(SourceFile { file_id, name, sample, src }, &mut cb);
    }

    /// Hide names on/off: only the view changes (fake names applied in Rust).
    pub fn set_hide_names(&mut self, on: bool) {
        let mut c = self.session.choices.clone();
        c.hide_names = on;
        self.session.set_choices(c);
    }

    /// Replace all choices (protocol `Choices` JSON: tz, hideNames, me, dateOrder, matches).
    /// Invalid JSON is ignored. Changes to `me`/`dateOrder` re-parse the affected files.
    pub fn set_choices(&mut self, choices_json: &str) {
        if let Ok(c) = serde_json::from_str::<Choices>(choices_json) {
            self.session.set_choices(c);
        }
    }

    /// The ViewModel as JSON (worker JSON.parses it and posts the object).
    pub fn view_json(&mut self) -> String {
        self.session.view().to_json()
    }

    pub fn probe(&mut self) -> Vec<String> {
        self.session.probe()
    }

    pub fn wipe(&mut self) {
        self.session.wipe();
    }
}

/// Generated sample files for one variant as `[name0, bytes0, name1, bytes1, ...]`.
/// The worker wraps each in a `File` and registers it like a dropped file.
#[cfg(feature = "sample")]
#[wasm_bindgen]
pub fn sample_files(variant: &str) -> js_sys::Array {
    let out = js_sys::Array::new();
    for f in tells_samplegen::variant_files(variant) {
        out.push(&JsValue::from_str(&f.name));
        out.push(&js_sys::Uint8Array::from(f.bytes.as_slice()));
    }
    out
}

#[wasm_bindgen]
pub fn engine_version() -> String {
    tells_core::ENGINE_VERSION.to_owned()
}
