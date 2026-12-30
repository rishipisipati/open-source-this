//! Session: owns the registered sources and choices, (re)builds the model and the view
//! (owner: analysis; parse calls go through `parse::scan`/`parse::parse_file` from ingest).
//! Invariant: `view()` is a pure function of (set of files, choices, tz table).
//!
//! Each file is parsed on its own into a `Fragment` (cached). The model is the merge of all
//! fragments in FileId order: people/threads/exports unioned by key, messages and actions
//! deduplicated as a multiset union by max (ADR §7), then `Model::canonicalize`.
//! A cached fragment is re-parsed only when an input it depends on changed: the owner hint
//! (Facebook/Instagram), or the timezone / "which one is you" / day-month order (WhatsApp).

use crate::config::Thresholds;
use crate::ids::{FNV_OFFSET, fnv1a, hash_parts};
use crate::model::{Action, ExportInfo, FileCategory, Model, Skip, SkipReason, SourceKind};
use crate::parse::{self, Fragment, InputFile, ParseOptions, ScanInfo};
use crate::time::TzTable;
use crate::view::{Choices, ViewModel};
use crate::zipread::RandomAccess;
use rustc_hash::FxHashMap;

pub struct SourceFile {
    pub file_id: String,
    pub name: String,
    pub sample: bool,
    pub src: Box<dyn RandomAccess>,
}

struct Entry {
    file: SourceFile,
    scan: ScanInfo,
    /// None until parsed (or for quarantined files, which are never read).
    fragment: Option<Fragment>,
    parse_key: u64,
}

pub struct Session {
    pub choices: Choices,
    pub tz: TzTable,
    pub thresholds: Thresholds,
    entries: Vec<Entry>,
    pub quarantine: Vec<String>,
    pub model: Model,
    dirty: bool,
}

impl Session {
    pub fn new(choices: Choices, quarantine: Vec<String>) -> Self {
        let mut quarantine = quarantine;
        quarantine.sort();
        quarantine.dedup();
        Session {
            choices,
            tz: TzTable::utc(),
            thresholds: Thresholds::default(),
            entries: Vec::new(),
            quarantine,
            model: Model::default(),
            dirty: true,
        }
    }

    /// File ids currently registered, sorted.
    pub fn file_ids(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.file.file_id.clone()).collect()
    }

    /// Register and parse. `progress(bytes_done)` is passed through to the parser.
    /// The same FileId twice is ignored. Quarantined files are recorded, never read.
    pub fn add_file(&mut self, file: SourceFile, progress: &mut dyn FnMut(u64)) {
        if self.entries.iter().any(|e| e.file.file_id == file.file_id) {
            return;
        }
        let quarantined = self.quarantine.binary_search(&file.file_id).is_ok();
        let mut entry = Entry { file, scan: ScanInfo::default(), fragment: None, parse_key: 0 };
        if !quarantined {
            let mut src = std::mem::replace(&mut entry.file.src, Box::new(Vec::new()));
            {
                let mut input = InputFile {
                    file_id: &entry.file.file_id,
                    name: &entry.file.name,
                    sample: entry.file.sample,
                    src: src.as_mut(),
                };
                let opts = ParseOptions {
                    tz: &self.tz,
                    thresholds: &self.thresholds,
                    choices: &self.choices,
                    owner_hint: None,
                };
                entry.scan = parse::scan(&mut input, &opts);
            }
            entry.file.src = src;
        }
        let pos = self.entries.partition_point(|e| e.file.file_id < entry.file.file_id);
        self.entries.insert(pos, entry);
        if !quarantined {
            self.parse_stale(Some(progress));
        }
        self.dirty = true;
    }

    pub fn set_tz(&mut self, tz: TzTable) {
        self.choices.tz = tz.name.clone();
        self.tz = tz;
        self.dirty = true;
    }

    pub fn set_choices(&mut self, choices: Choices) {
        // The tz table only changes through set_tz; keep its name authoritative.
        let tz = self.tz.name.clone();
        self.choices = choices;
        self.choices.tz = tz;
        self.dirty = true;
    }

    /// Re-parse what is stale, merge if needed, and return the (canonical) model.
    pub fn model(&mut self) -> &Model {
        if self.dirty {
            self.parse_stale(None);
            self.model = merge(&self.entries, &self.quarantine);
            self.dirty = false;
        }
        &self.model
    }

    pub fn view(&mut self) -> ViewModel {
        self.model();
        crate::view_build::build(self)
    }

    /// File ids whose 1-byte probe fails.
    pub fn probe(&mut self) -> Vec<String> {
        let mut missing = Vec::new();
        for e in &mut self.entries {
            let mut b = [0u8; 1];
            if !e.file.src.is_empty() && e.file.src.read_at(0, &mut b).is_err() {
                missing.push(e.file.file_id.clone());
            }
        }
        missing
    }

    pub fn wipe(&mut self) {
        for e in &mut self.entries {
            crate::model::zero_string(&mut e.file.name);
            if let Some(f) = e.fragment.as_mut() {
                f.model.wipe();
                f.msg_hashes.clear();
            }
            if let Some(o) = e.scan.owner_name.as_mut() {
                crate::model::zero_string(o);
            }
        }
        self.entries.clear();
        self.model.wipe();
        self.choices = Choices::default();
        self.quarantine.clear();
        self.dirty = true;
    }

    /// Owner hint for a source: the first owner name found by scan, in FileId order. The
    /// encrypted-Messenger download falls back to the Facebook owner (same app).
    fn owner_hint(&self, source: Option<SourceKind>) -> Option<String> {
        owner_hint(&self.entries, source)
    }

    fn parse_key(&self, e: &Entry) -> u64 {
        let hint = self.owner_hint(e.scan.source).unwrap_or_default();
        let mut h = hash_parts(&[hint.as_bytes()]);
        let is_wa = matches!(e.scan.source, Some(SourceKind::Whatsapp) | None);
        if is_wa {
            h = fnv1a(h, self.tz.name.as_bytes());
            h = fnv1a(h, &self.tz_fingerprint().to_le_bytes());
            for m in &self.choices.me {
                h = fnv1a(h, m.thread_key.as_bytes());
                h = fnv1a(h, m.person_key.as_deref().unwrap_or("-").as_bytes());
            }
            for d in self.choices.date_order.iter().filter(|d| d.file_id == e.file.file_id) {
                h = fnv1a(h, &[d.order as u8 + 1]);
            }
        }
        h
    }

    fn tz_fingerprint(&self) -> u64 {
        // Offsets sampled monthly 2000..2032 identify the table without exposing internals.
        let mut h = FNV_OFFSET;
        let mut t: i64 = 946_684_800;
        while t < 1_956_528_000 {
            h = fnv1a(h, &self.tz.offset_at(t).to_le_bytes());
            t += 30 * 86_400;
        }
        h
    }

    fn parse_stale(&mut self, mut progress: Option<&mut dyn FnMut(u64)>) {
        let keys: Vec<u64> = self.entries.iter().map(|e| self.parse_key(e)).collect();
        let hints: Vec<Option<String>> = self.entries.iter().map(|e| self.owner_hint(e.scan.source)).collect();
        for (i, e) in self.entries.iter_mut().enumerate() {
            if self.quarantine.binary_search(&e.file.file_id).is_ok() {
                continue;
            }
            if e.fragment.is_some() && e.parse_key == keys[i] {
                continue;
            }
            let opts = ParseOptions {
                tz: &self.tz,
                thresholds: &self.thresholds,
                choices: &self.choices,
                owner_hint: hints[i].as_deref(),
            };
            let mut noop = |_: u64| {};
            let cb: &mut dyn FnMut(u64) = match progress.as_mut() {
                Some(p) => &mut **p,
                None => &mut noop,
            };
            let mut input = InputFile {
                file_id: &e.file.file_id,
                name: &e.file.name,
                sample: e.file.sample,
                src: e.file.src.as_mut(),
            };
            let frag = parse::parse_file(&mut input, &opts, cb);
            if let Some(old) = e.fragment.as_mut() {
                old.model.wipe();
            }
            e.fragment = Some(frag);
            e.parse_key = keys[i];
            self.dirty = true;
        }
    }
}

fn owner_hint(entries: &[Entry], source: Option<SourceKind>) -> Option<String> {
    let source = source?;
    let find =
        |s: SourceKind| entries.iter().filter(|e| e.scan.source == Some(s)).find_map(|e| e.scan.owner_name.clone());
    find(source).or_else(|| if source == SourceKind::MessengerE2ee { find(SourceKind::Facebook) } else { None })
}

/// (source, owner name, archive stem, member entry indices)
type Group = (Option<SourceKind>, Option<String>, String, Vec<usize>);

/// Merge fragments (already in FileId order) into one canonical model.
fn merge(entries: &[Entry], quarantine: &[String]) -> Model {
    let mut out = Model::default();

    // --- export groups: (source, owner, stem) ---
    let mut group_of: Vec<Option<usize>> = Vec::with_capacity(entries.len());
    let mut groups: Vec<Group> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        let Some(f) = e.fragment.as_ref() else {
            group_of.push(None);
            continue;
        };
        if f.model.exports.is_empty() && f.model.threads.is_empty() && f.model.actions.is_empty() {
            group_of.push(None);
            continue;
        }
        let scan = &e.scan;
        let source = scan.source.or_else(|| f.model.exports.first().map(|x| x.source));
        let owner = scan.owner_name.clone().or_else(|| owner_hint(entries, source));
        let k = groups.iter().position(|g| g.0 == source && g.1 == owner && g.2 == scan.stem);
        let k = match k {
            Some(k) => k,
            None => {
                groups.push((source, owner, scan.stem.clone(), Vec::new()));
                groups.len() - 1
            }
        };
        groups[k].3.push(i);
        group_of.push(Some(k));
    }
    for (source, owner, _stem, members) in &groups {
        let mut file_ids: Vec<String> = members.iter().map(|&i| entries[i].file.file_id.clone()).collect();
        file_ids.sort();
        let parts: Vec<&[u8]> = file_ids.iter().map(|s| s.as_bytes()).collect();
        let key = hash_parts(&parts);
        let mut info = ExportInfo {
            key,
            source: source.unwrap_or(SourceKind::Whatsapp),
            layout: "unknown",
            file_ids,
            sample: members.iter().all(|&i| entries[i].file.sample),
            owner_name: owner.clone(),
            first: None,
            last: None,
        };
        for &i in members {
            if let Some(f) = entries[i].fragment.as_ref() {
                for x in &f.model.exports {
                    if info.layout == "unknown" {
                        info.layout = x.layout;
                    }
                    if info.owner_name.is_none() {
                        info.owner_name.clone_from(&x.owner_name);
                    }
                    info.first = min_opt(info.first, x.first);
                    info.last = max_opt(info.last, x.last);
                }
            }
        }
        out.exports.push(info);
    }

    // --- people, threads, targets: union by key / string ---
    let mut person_ix: FxHashMap<u64, u32> = FxHashMap::default();
    let mut thread_ix: FxHashMap<u64, u32> = FxHashMap::default();
    let mut target_ix: FxHashMap<String, u32> = FxHashMap::default();

    // Multiset union by max: first pass counts per file, second emits.
    let mut max_count: FxHashMap<u64, u32> = FxHashMap::default();
    let mut act_max: FxHashMap<u64, u32> = FxHashMap::default();
    let mut frag_act_hashes: Vec<Vec<u64>> = Vec::with_capacity(entries.len());
    for e in entries {
        let Some(f) = e.fragment.as_ref() else {
            frag_act_hashes.push(Vec::new());
            continue;
        };
        let mut local: FxHashMap<u64, u32> = FxHashMap::default();
        for (j, m) in f.model.msgs.iter().enumerate() {
            let h = msg_hash(f, j, m);
            *local.entry(h).or_default() += 1;
        }
        for (h, c) in local {
            let slot = max_count.entry(h).or_default();
            *slot = (*slot).max(c);
        }
        let hashes: Vec<u64> = f.model.actions.iter().map(|a| action_hash(&f.model, a)).collect();
        let mut local: FxHashMap<u64, u32> = FxHashMap::default();
        for &h in &hashes {
            *local.entry(h).or_default() += 1;
        }
        for (h, c) in local {
            let slot = act_max.entry(h).or_default();
            *slot = (*slot).max(c);
        }
        frag_act_hashes.push(hashes);
    }
    let mut emitted: FxHashMap<u64, u32> = FxHashMap::default();
    let mut act_emitted: FxHashMap<u64, u32> = FxHashMap::default();
    let mut seen_inf: FxHashMap<(SourceKind, u8, String), ()> = FxHashMap::default();
    let mut vocab_by_group: Vec<FxHashMap<String, [u32; 4]>> = vec![FxHashMap::default(); groups.len()];

    for (i, e) in entries.iter().enumerate() {
        let Some(f) = e.fragment.as_ref() else { continue };
        let fm = &f.model;
        let export = group_of[i].map_or(0, |g| g as u32);
        let pmap: Vec<u32> = fm
            .people
            .iter()
            .map(|p| {
                *person_ix.entry(p.key).or_insert_with(|| {
                    out.people.push(p.clone());
                    (out.people.len() - 1) as u32
                })
            })
            .collect();
        // owner flag is sticky across fragments
        for (j, p) in fm.people.iter().enumerate() {
            if p.is_owner {
                out.people[pmap[j] as usize].is_owner = true;
            }
            if out.people[pmap[j] as usize].username.is_none() {
                out.people[pmap[j] as usize].username.clone_from(&p.username);
            }
        }
        let tmap: Vec<u32> = fm
            .threads
            .iter()
            .map(|t| {
                let mapped_parts: Vec<u32> =
                    t.participants.iter().filter_map(|&p| pmap.get(p as usize).copied()).collect();
                let me = t.me.and_then(|p| pmap.get(p as usize).copied());
                match thread_ix.get(&t.key) {
                    Some(&ix) => {
                        let th = &mut out.threads[ix as usize];
                        th.covered_until = th.covered_until.max(t.covered_until);
                        for p in mapped_parts {
                            if !th.participants.contains(&p) {
                                th.participants.push(p);
                            }
                        }
                        if th.me.is_none() {
                            th.me = me;
                        }
                        if t.precision > th.precision {
                            th.precision = t.precision;
                        }
                        ix
                    }
                    None => {
                        let mut th = t.clone();
                        th.participants = mapped_parts;
                        th.me = me;
                        th.export = export;
                        out.threads.push(th);
                        let ix = (out.threads.len() - 1) as u32;
                        thread_ix.insert(t.key, ix);
                        ix
                    }
                }
            })
            .collect();
        for (j, m) in fm.msgs.iter().enumerate() {
            let (Some(&thread), Some(&sender)) = (tmap.get(m.thread as usize), pmap.get(m.sender as usize)) else {
                continue;
            };
            let h = msg_hash(f, j, m);
            let done = emitted.entry(h).or_default();
            if *done < max_count.get(&h).copied().unwrap_or(1) {
                *done += 1;
                let mut m = *m;
                m.thread = thread;
                m.sender = sender;
                out.msgs.push(m);
            }
        }
        for (a, &h) in fm.actions.iter().zip(&frag_act_hashes[i]) {
            let done = act_emitted.entry(h).or_default();
            if *done >= act_max.get(&h).copied().unwrap_or(1) {
                continue;
            }
            *done += 1;
            let target = a.target.and_then(|t| fm.targets.get(t as usize)).map(|s| {
                if let Some(&ix) = target_ix.get(s) {
                    ix
                } else {
                    out.targets.push(s.clone());
                    let ix = (out.targets.len() - 1) as u32;
                    target_ix.insert(s.clone(), ix);
                    ix
                }
            });
            out.actions.push(Action { target, export, ..*a });
        }
        for inf in &fm.inferences {
            let k = (inf.source, inf.kind as u8, inf.label.clone());
            if seen_inf.insert(k, ()).is_none() {
                let mut inf = inf.clone();
                inf.export = export;
                out.inferences.push(inf);
            }
        }
        if let Some(g) = group_of[i] {
            for (tok, c) in &fm.vocabulary.counts {
                let slot = vocab_by_group[g].entry(tok.clone()).or_default();
                for k in 0..4 {
                    slot[k] = slot[k].saturating_add(c[k]);
                }
            }
        }
        out.skips.extend(fm.skips.iter().cloned());
        for n in &fm.notices {
            match out.notices.iter_mut().find(|x| x.code == n.code && x.source == n.source) {
                Some(x) => {
                    x.count = match (x.count, n.count) {
                        (Some(a), Some(b)) => Some(a.saturating_add(b)),
                        (a, b) => a.or(b),
                    }
                }
                None => out.notices.push(n.clone()),
            }
        }
        out.ambiguous.extend(fm.ambiguous.iter().cloned());
        out.files.read += fm.files.read;
        out.files.not_used += fm.files.not_used;
        out.files.media_ignored += fm.files.media_ignored;
        out.files.bytes_read += fm.files.bytes_read;
    }
    // Vocabulary: parts of one export add up; overlapping exports take the max (same rule as
    // messages, approximated per token because text is not kept).
    for g in vocab_by_group {
        for (tok, c) in g {
            let slot = out.vocabulary.counts.entry(tok).or_default();
            for k in 0..4 {
                slot[k] = slot[k].max(c[k]);
            }
        }
    }
    for q in quarantine {
        out.skips.push(Skip {
            file_id: q.clone(),
            path: None,
            category: FileCategory::Archive,
            reason: SkipReason::EngineError,
            record_index: None,
            count: 1,
        });
    }
    out.canonicalize();
    out
}

fn msg_hash(f: &Fragment, j: usize, m: &crate::model::Msg) -> u64 {
    match f.msg_hashes.get(j) {
        Some(&h) if f.msg_hashes.len() == f.model.msgs.len() => h,
        _ => {
            // Parser gave no hash: fall back to identity of the record itself.
            let tk = f.model.threads.get(m.thread as usize).map_or(0, |t| t.key);
            let pk = f.model.people.get(m.sender as usize).map_or(0, |p| p.key);
            hash_parts(&[
                &tk.to_le_bytes(),
                &pk.to_le_bytes(),
                &m.ts.to_le_bytes(),
                &m.len.to_le_bytes(),
                &m.flags.to_le_bytes(),
            ])
        }
    }
}

fn action_hash(m: &Model, a: &Action) -> u64 {
    let target = a.target.and_then(|t| m.targets.get(t as usize)).map_or("", String::as_str);
    hash_parts(&[&[a.kind as u8, a.source as u8], target.as_bytes(), &a.ts.to_le_bytes()])
}

fn min_opt(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

fn max_opt(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    }
}
