//! Performance harness (ignored by default). Loads every file in $TELLS_PERF_DIR through the
//! same Session path the worker uses and prints timings. Run via scripts/perf.sh.

use std::time::Instant;
use tells_core::session::{Session, SourceFile};
use tells_core::time::TzTable;
use tells_core::view::Choices;

#[test]
#[ignore = "perf: run scripts/perf.sh"]
fn perf_load_and_analyse() {
    let Ok(dir) = std::env::var("TELLS_PERF_DIR") else {
        eprintln!("TELLS_PERF_DIR not set");
        return;
    };
    let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let mut s = Session::new(Choices::default(), Vec::new());
    s.set_tz(TzTable::eu_rule("Europe/Lisbon", 0, 2004, 2031));
    let t0 = Instant::now();
    let mut bytes = 0u64;
    for (i, p) in paths.iter().enumerate() {
        let data = std::fs::read(p).unwrap();
        bytes += data.len() as u64;
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let t = Instant::now();
        s.add_file(
            SourceFile { file_id: format!("f{i}"), name: name.clone(), sample: false, src: Box::new(data) },
            &mut |_| {},
        );
        eprintln!("perf: parse {name}: {:.2}s", t.elapsed().as_secs_f64());
    }
    let parse = t0.elapsed();
    let t = Instant::now();
    let v = s.view();
    let first_view = t.elapsed();
    let msgs: u32 = v.exports.iter().map(|e| e.counts.messages).sum();
    // Answer "which one is you" with the suggestions (re-parses WhatsApp), then recompute.
    let mut c = s.choices.clone();
    c.me = v
        .prompts
        .who_is_you
        .iter()
        .map(|p| tells_core::view::MeChoice { thread_key: p.thread_key.clone(), person_key: p.suggested.clone() })
        .collect();
    let t = Instant::now();
    s.set_choices(c.clone());
    let v2 = s.view();
    let me_view = t.elapsed();
    let t = Instant::now();
    c.hide_names = true;
    s.set_choices(c);
    let json = s.view().to_json();
    let hide_view = t.elapsed();
    eprintln!(
        "perf: files={} bytes={} messages={} actions={} parse={:.2}s first_view={:.2}s who_is_you_view={:.2}s hide_names_view={:.2}s view_json_bytes={} findings={}",
        paths.len(),
        bytes,
        msgs,
        s.model.actions.len(),
        parse.as_secs_f64(),
        first_view.as_secs_f64(),
        me_view.as_secs_f64(),
        hide_view.as_secs_f64(),
        json.len(),
        v2.tells.len()
    );
    if let Ok(st) = std::fs::read_to_string("/proc/self/status") {
        for l in st.lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS")) {
            eprintln!("perf: {l}");
        }
    }
}

/// Writes the demo view (UTC, no choices) to $TELLS_DUMP for comparison with the wasm build
/// (scripts/wasm-demo.mjs). Same bytes = no native/wasm drift in the maths.
#[test]
#[ignore = "used by scripts/check-wasm-native.sh"]
fn dump_demo_view() {
    let Ok(out) = std::env::var("TELLS_DUMP") else { return };
    let mut s = Session::new(Choices::default(), Vec::new());
    for v in tells_samplegen::DEMO {
        for (i, f) in tells_samplegen::variant_files(v).into_iter().enumerate() {
            let id = if i == 0 { format!("s-{v}") } else { format!("s-{v}-{i}") };
            s.add_file(SourceFile { file_id: id, name: f.name, sample: true, src: Box::new(f.bytes) }, &mut |_| {});
        }
    }
    std::fs::write(out, s.view().to_json()).unwrap();
}
