//! Same input -> byte-identical view JSON; file order never matters; "load A+B, remove B"
//! (= rebuild from A with the same choices) equals "load only A".

use tells_core::session::{Session, SourceFile};
use tells_core::view::Choices;

fn files(variants: &[&str]) -> Vec<SourceFile> {
    let mut out = Vec::new();
    for v in variants {
        for (i, f) in tells_samplegen::variant_files(v).into_iter().enumerate() {
            let id = if i == 0 { format!("s-{v}") } else { format!("s-{v}-{i}") };
            out.push(SourceFile { file_id: id, name: f.name, sample: true, src: Box::new(f.bytes) });
        }
    }
    out
}

fn view_json(fs: Vec<SourceFile>, choices: Choices) -> String {
    let mut s = Session::new(choices, Vec::new());
    s.set_tz(tells_samplegen::ines_tz());
    for f in fs {
        s.add_file(f, &mut |_| {});
    }
    s.view().to_json()
}

#[test]
fn generator_is_deterministic() {
    for v in tells_samplegen::DEMO {
        let a: Vec<_> = tells_samplegen::variant_files(v).into_iter().map(|f| (f.name, f.bytes)).collect();
        let b: Vec<_> = tells_samplegen::variant_files(v).into_iter().map(|f| (f.name, f.bytes)).collect();
        assert!(!a.is_empty(), "{v} produced no files");
        assert!(a == b, "{v} differs between runs");
    }
}

#[test]
fn same_input_same_json_three_times() {
    let a = view_json(files(tells_samplegen::DEMO), Choices::default());
    for _ in 0..2 {
        assert_eq!(a, view_json(files(tells_samplegen::DEMO), Choices::default()));
    }
}

#[test]
fn file_order_does_not_matter() {
    let mut rev = files(tells_samplegen::DEMO);
    rev.reverse();
    assert_eq!(view_json(files(tells_samplegen::DEMO), Choices::default()), view_json(rev, Choices::default()));
}

#[test]
fn remove_b_equals_only_a() {
    let a = ["fb-current", "wa-iphone"];
    let b = ["ig-2026", "wa-group"];
    let all: Vec<&str> = a.iter().chain(&b).copied().collect();
    let with_b = view_json(files(&all), Choices::default());
    let only_a = view_json(files(&a), Choices::default());
    assert_ne!(with_b, only_a, "B must change the view");
    // Removal = rebuild without B's files (ADR §4).
    let removed = view_json(files(&a), Choices::default());
    assert_eq!(removed, only_a);
}

#[test]
fn overlapping_split_and_full_export_do_not_double_count() {
    // fb-split is the same account split into two ZIPs; alone it must count like fb-current.
    let split = view_json(files(&["fb-split"]), Choices::default());
    let v: serde_json::Value = serde_json::from_str(&split).unwrap();
    let exports = v["exports"].as_array().unwrap();
    assert_eq!(exports.len(), 1, "split parts form one export");
    assert_eq!(exports[0]["fileIds"].as_array().unwrap().len(), 2);
}
