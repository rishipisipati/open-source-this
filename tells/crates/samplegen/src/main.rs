//! `tells-samplegen [OUT_DIR] [--only VARIANT] [--messages N]`
//!
//! Without `--messages`: writes every variant to OUT_DIR (default `fixtures/generated`).
//! With `--messages N`: writes the perf inputs (`facebook-perf-N.zip`, `WhatsApp Chat with
//! Perf Friend.zip`) to OUT_DIR (default `target/perf`), never to fixtures/.

use std::path::PathBuf;

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}

fn main() {
    let mut out: Option<PathBuf> = None;
    let mut messages: Option<u64> = None;
    let mut only: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--messages" => {
                let n = args.next().and_then(|n| n.replace('_', "").parse().ok());
                messages = Some(n.unwrap_or_else(|| fail("--messages needs a number")));
            }
            "--only" => only = Some(args.next().unwrap_or_else(|| fail("--only needs a variant"))),
            "-h" | "--help" => {
                eprintln!("usage: tells-samplegen [OUT_DIR] [--only VARIANT] [--messages N]");
                return;
            }
            _ => out = Some(PathBuf::from(a)),
        }
    }
    let default = if messages.is_some() { "target/perf" } else { "fixtures/generated" };
    let out = out.unwrap_or_else(|| PathBuf::from(default));
    if let Err(e) = std::fs::create_dir_all(&out) {
        fail(&format!("cannot create {}: {e}", out.display()));
    }
    let files = match messages {
        Some(n) => tells_samplegen::scale_files(n),
        None => tells_samplegen::VARIANTS
            .iter()
            .filter(|v| only.as_deref().is_none_or(|o| o == **v))
            .flat_map(|v| tells_samplegen::variant_files(v))
            .collect(),
    };
    for f in files {
        let path = out.join(&f.name);
        if let Err(e) = std::fs::write(&path, &f.bytes) {
            fail(&format!("cannot write {}: {e}", f.name));
        }
        eprintln!("{:>10}  {}", f.bytes.len(), path.display());
    }
}
