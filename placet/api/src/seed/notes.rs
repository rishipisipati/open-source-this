//! Synthetic clinical documents for the demo seed. Every sentence is templated text written for
//! this project; members are anonymous (no names). Each criterion gets a fact (documented,
//! contradicted/negated, or absent) and the templates phrase it with variation (digits vs words,
//! date formats, synonyms) so the engine produces a believable mix of findings.

use chrono::{Duration, NaiveDate};
use std::collections::BTreeMap;

use super::rng::Rng;
use crate::domain::types::DocumentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fact {
    Pos,
    Neg,
    Missing,
}

#[derive(Debug, Clone, Default)]
pub struct Facts(pub BTreeMap<&'static str, Fact>);

impl Facts {
    pub fn get(&self, k: &str) -> Fact {
        self.0.get(k).copied().unwrap_or(Fact::Missing)
    }
}

/// A sentence; `evidence_for` marks a "near miss" a reviewer may attach to that criterion.
pub struct Piece {
    pub text: String,
    pub evidence_for: Option<&'static str>,
}

pub struct DocDraft {
    pub kind: DocumentKind,
    pub title: String,
    pub date: NaiveDate,
    pub sections: Vec<(String, Vec<Piece>)>,
}

impl DocDraft {
    fn new(kind: DocumentKind, title: &str, date: NaiveDate) -> Self {
        DocDraft { kind, title: title.into(), date, sections: Vec::new() }
    }

    fn section(&mut self, label: &str, pieces: Vec<Piece>) {
        let pieces: Vec<Piece> = pieces.into_iter().filter(|p| !p.text.is_empty()).collect();
        if !pieces.is_empty() {
            self.sections.push((label.into(), pieces));
        }
    }

    /// Text plus byte ranges of near-miss pieces: (criterion key, start, end).
    pub fn render(&self) -> (String, Vec<(&'static str, usize, usize)>) {
        let mut out = String::new();
        let mut marks = Vec::new();
        for (i, (label, pieces)) in self.sections.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            if !label.is_empty() {
                out.push_str(label);
                out.push_str(": ");
            }
            for (j, p) in pieces.iter().enumerate() {
                if j > 0 {
                    out.push(' ');
                }
                let s = out.len();
                out.push_str(&p.text);
                if let Some(k) = p.evidence_for {
                    marks.push((k, s, out.len().saturating_sub(usize::from(p.text.ends_with('.')))));
                }
            }
        }
        (out, marks)
    }
}

pub struct Ctx {
    pub received: NaiveDate,
}

fn p(text: impl Into<String>) -> Piece {
    Piece { text: text.into(), evidence_for: None }
}

fn near(key: &'static str, text: impl Into<String>) -> Piece {
    Piece { text: text.into(), evidence_for: Some(key) }
}

fn none() -> Piece {
    p("")
}

fn ago(c: &Ctx, days: i64) -> NaiveDate {
    c.received - Duration::days(days)
}

fn fmt_date(r: &mut Rng, d: NaiveDate) -> String {
    match r.below(3) {
        0 => d.format("%Y-%m-%d").to_string(),
        1 => d.format("%-m/%-d/%Y").to_string(),
        _ => d.format("%B %-d, %Y").to_string(),
    }
}

/// A formatted date `lo..hi` days before receipt.
fn date_ago(r: &mut Rng, c: &Ctx, lo: i64, hi: i64) -> String {
    let d = ago(c, r.range(lo, hi));
    fmt_date(r, d)
}

const WORDS: &[&str] = &["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

/// "8" or "eight" (word form 30% of the time, up to twelve).
fn n(r: &mut Rng, v: i64) -> String {
    if v <= 12 && r.chance(0.3) {
        WORDS[v as usize].to_string()
    } else {
        v.to_string()
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ------------------------------------------------------------------ kits

pub struct Kit {
    pub slug: &'static str,
    /// Leaf keys other than the code rule.
    pub keys: &'static [&'static str],
    pub cpt: &'static [&'static str],
    pub icd_pos: &'static [&'static str],
    pub icd_neg: &'static [&'static str],
    pub age: (i64, i64),
    pub providers: &'static [&'static str],
    pub build: fn(&mut Rng, &Facts, &Ctx) -> Vec<DocDraft>,
}

pub fn kits() -> Vec<Kit> {
    vec![
        Kit {
            slug: "lumbar-spine-mri",
            keys: &["neuro-deficit", "cauda-equina", "symptoms-6wk", "pt-6wk", "xray-12mo"],
            cpt: &["72148", "72148", "72149", "72158"],
            icd_pos: &["M54.16", "M54.17", "M51.26", "M51.27", "M54.12"],
            icd_neg: &["M54.50", "M54.59"],
            age: (28, 76),
            providers: &["Riverside Spine Clinic", "Northgate Family Medicine", "Valley Internal Medicine"],
            build: lumbar,
        },
        Kit {
            slug: "cpap-osa",
            keys: &["sleep-study-12mo", "ahi-15", "ahi-5", "osa-symptoms", "f2f-eval"],
            cpt: &["E0601"],
            icd_pos: &["G47.33"],
            icd_neg: &["G47.30", "R06.83"],
            age: (32, 71),
            providers: &["Lakeview Sleep Center", "Northgate Family Medicine"],
            build: cpap,
        },
        Kit {
            slug: "bariatric-surgery",
            keys: &["bmi-40", "bmi-35", "comorbidity", "supervised-diet", "psych-eval", "nutrition-consult", "no-tobacco"],
            cpt: &["43644", "43775", "43775", "43645"],
            icd_pos: &["E66.01", "Z68.41", "Z68.43", "Z68.36"],
            icd_neg: &["E66.9", "E66.3"],
            age: (24, 62),
            providers: &["Harbor Bariatric Associates", "Valley Internal Medicine"],
            build: bariatric,
        },
        Kit {
            slug: "total-knee-arthroplasty",
            keys: &["imaging-12mo", "severe-oa", "functional-limitation", "pt-12wk", "nsaid-3mo", "injection", "bmi-under-40"],
            cpt: &["27447"],
            icd_pos: &["M17.11", "M17.12", "M17.0"],
            icd_neg: &["M25.561", "M23.221"],
            age: (54, 84),
            providers: &["Cedar Hill Orthopedics", "Riverside Spine Clinic"],
            build: knee,
        },
        Kit {
            slug: "pt-extension",
            keys: &["plan-of-care", "progress-noted", "lefs-40", "not-plateau", "recent-reeval", "visits-4wk"],
            cpt: &["97110", "97140", "97530", "97112"],
            icd_pos: &["M25.561", "M54.50", "S83.511A", "M75.101", "Z96.651"],
            icd_neg: &["R26.89", "G89.29"],
            age: (22, 78),
            providers: &["Maple Street Physical Therapy", "Cedar Hill Orthopedics"],
            build: pt_extension,
        },
        Kit {
            slug: "cardiac-stress-imaging",
            keys: &["chest-pain", "abnormal-ecg", "diabetes", "hypertension", "hyperlipidemia", "smoking", "exercise-limitation"],
            cpt: &["78452", "78452", "93350", "93351"],
            icd_pos: &["R07.9", "R07.89", "I20.9", "I25.10", "R06.02"],
            icd_neg: &["Z01.810", "R00.2"],
            age: (44, 82),
            providers: &["Summit Cardiology Group", "Valley Internal Medicine", "Northgate Family Medicine"],
            build: cardiac,
        },
    ]
}

// ------------------------------------------------------------------ lumbar spine MRI

fn lumbar(r: &mut Rng, f: &Facts, c: &Ctx) -> Vec<DocDraft> {
    let side = r.pick(&["left", "right"]).to_string();
    let visit = ago(c, r.range(1, 9));
    let mut note = DocDraft::new(DocumentKind::ProgressNote, "Progress note", visit);
    note.section("Chief complaint", vec![p(format!(
        "{}.",
        r.pick(&["Low back pain radiating to the {side} leg", "Back pain with {side}-sided leg symptoms", "Chronic back pain with {side} leg numbness"])
            .replace("{side}", &side)
    ))]);
    let symptoms = match f.get("symptoms-6wk") {
        Fact::Pos => {
            if r.chance(0.6) {
                let w = r.range(7, 16);
                p(format!("{} for {} weeks.", r.pick(&["Low back pain with {side} leg radicular symptoms", "Radiating leg pain", "Sciatica with burning pain below the knee"]).replace("{side}", &side), n(r, w)))
            } else {
                let m = r.range(2, 7);
                p(format!("{} months of low back pain radiating below the knee.", cap(&n(r, m))))
            }
        }
        Fact::Neg => {
            let w = r.range(2, 5);
            p(format!("Low back pain began {} weeks ago after lifting a heavy box.", n(r, w)))
        }
        Fact::Missing => p("Low back pain radiating to the leg, onset not documented."),
    };
    let pt = match f.get("pt-6wk") {
        Fact::Pos => {
            let w = r.range(6, 13);
            match r.below(3) {
                0 => p(format!("Completed {} weeks of physical therapy with minimal relief.", n(r, w))),
                1 => p(format!("Attended PT twice weekly for {} weeks without improvement.", n(r, w))),
                _ => p(format!("Home exercise program and physical therapy for {} weeks, no lasting benefit.", n(r, w))),
            }
        }
        Fact::Neg => {
            let w = r.range(2, 5);
            p(format!("Started physical therapy {} weeks ago.", n(r, w)))
        }
        Fact::Missing => p("Has been stretching at home."),
    };
    let meds = p(r.pick(&["Takes naproxen as needed.", "Ibuprofen gives partial relief.", "Tried a muscle relaxant at night."]));
    let cauda = match f.get("cauda-equina") {
        Fact::Pos => p(r.pick(&["Reports new urinary retention and saddle anesthesia.", "New saddle anesthesia noted today."])),
        Fact::Neg => p(r.pick(&["Denies bowel or bladder dysfunction.", "Denies saddle anesthesia or bowel or bladder dysfunction."])),
        Fact::Missing => none(),
    };
    note.section("History", vec![symptoms, pt, meds, cauda]);
    let neuro = match f.get("neuro-deficit") {
        Fact::Pos => p(r.pick(&["Exam shows {side} foot drop.", "Progressive weakness of {side} ankle dorsiflexion.", "New motor deficit in the {side} L5 distribution."]).replace("{side}", &side)),
        Fact::Neg => p("No foot drop or progressive weakness."),
        Fact::Missing => near("neuro-deficit", format!("Decreased {side} ankle reflex and mild great toe extensor weakness.")),
    };
    note.section("Exam", vec![
        p(format!("Straight leg raise positive on the {side} at {} degrees.", r.range(30, 61))),
        neuro,
        p(r.pick(&["Gait antalgic.", "Lumbar flexion limited by pain.", "Tender over the lower lumbar paraspinals."])),
    ]);
    let xray_date = match f.get("xray-12mo") {
        Fact::Pos => Some(ago(c, r.range(20, 280))),
        Fact::Neg => Some(ago(c, r.range(450, 900))),
        Fact::Missing => None,
    };
    let mut docs = Vec::new();
    if let Some(d) = xray_date {
        if r.chance(0.4) && f.get("xray-12mo") == Fact::Pos {
            let mut img = DocDraft::new(DocumentKind::ImagingReport, "Lumbar x-ray report", d);
            img.section("Exam", vec![p("Lumbar spine x-ray, 3 views.")]);
            img.section("Findings", vec![p(r.pick(&[
                "Mild disc space narrowing at L4-L5 and L5-S1. Alignment is normal.",
                "Multilevel degenerative change, most pronounced at L5-S1. No fracture.",
                "Facet arthropathy at L4-L5. Vertebral body heights maintained.",
            ]))]);
            img.section("Impression", vec![p("Degenerative change. No acute osseous abnormality.")]);
            docs.push(img);
        } else {
            let ds = fmt_date(r, d);
            note.section("Imaging", vec![p(r.pick(&[
                "Lumbar x-ray on {d} showed mild degenerative change.",
                "Lumbar radiographs from {d} showed disc space narrowing at L5-S1.",
            ]).replace("{d}", &ds))]);
        }
    }
    note.section("Plan", vec![p("MRI lumbar spine without contrast to evaluate for nerve root compression.")]);
    docs.insert(0, note);
    if f.get("pt-6wk") == Fact::Pos && r.chance(0.5) {
        let w = r.range(6, 11);
        let mut ptn = DocDraft::new(DocumentKind::PtNote, "PT notes", ago(c, r.range(10, 30)));
        ptn.section("", vec![
            p(format!("Visit {v} of {v}.", v = w * 2)),
            p(format!("Patient attended physical therapy twice weekly for {} weeks.", n(r, w))),
            p(format!("Pain {}/10, unchanged from last visit.", r.range(5, 9))),
            p("Discharged to home exercise program."),
        ]);
        docs.push(ptn);
    }
    docs
}

// ------------------------------------------------------------------ CPAP

fn cpap(r: &mut Rng, f: &Facts, c: &Ctx) -> Vec<DocDraft> {
    let mut docs = Vec::new();
    let mut note = DocDraft::new(DocumentKind::ConsultNote, "Sleep medicine consult", ago(c, r.range(2, 20)));
    note.section("Reason for visit", vec![p(r.pick(&["Loud snoring and witnessed apneas.", "Snoring and unrefreshing sleep.", "Bed partner reports pauses in breathing."]))]);
    let sym = match f.get("osa-symptoms") {
        Fact::Pos => p(r.pick(&["Reports excessive daytime sleepiness, Epworth 15.", "History of hypertension on two agents.", "Chronic insomnia with frequent awakenings."])),
        Fact::Neg => p("Denies excessive daytime sleepiness. Epworth 6."),
        Fact::Missing => none(),
    };
    let f2f = match f.get("f2f-eval") {
        Fact::Pos => p(r.pick(&["Face-to-face evaluation completed today in clinic.", "Sleep medicine consultation completed in person."])),
        Fact::Neg => p("No face-to-face evaluation documented before testing."),
        Fact::Missing => none(),
    };
    note.section("History", vec![sym, f2f, p(format!("Neck circumference {} cm.", r.range(38, 47)))]);
    // AHI: one value drives both AHI rules.
    let ahi: Option<i64> = match (f.get("ahi-15"), f.get("ahi-5")) {
        (Fact::Missing, _) => None,
        (Fact::Pos, _) => Some(r.range(150, 480)),
        (_, Fact::Pos) => Some(r.range(52, 149)),
        _ => Some(r.range(15, 49)),
    };
    let ahi_txt = ahi.map(|v| {
        let s = crate::domain::text::fmt_milli(v * 100);
        match r.below(2) {
            0 => format!("AHI {s} events/hr."),
            _ => format!("The apnea-hypopnea index was {s} events/hr."),
        }
    });
    match f.get("sleep-study-12mo") {
        Fact::Pos | Fact::Neg => {
            let d = if f.get("sleep-study-12mo") == Fact::Pos { ago(c, r.range(10, 200)) } else { ago(c, r.range(420, 800)) };
            let kind = r.pick(&["Attended polysomnography", "Home sleep apnea test"]).to_string();
            let mut st = DocDraft::new(DocumentKind::SleepStudy, "Sleep study", d);
            st.section("Study", vec![p(format!("{kind}, diagnostic."))]);
            st.section("Results", vec![
                ahi_txt.map(p).unwrap_or_else(|| p("Respiratory events were scored but the summary page is missing.")),
                p(format!("Lowest oxygen saturation {}%.", r.range(76, 90))),
                p(format!("Sleep efficiency {}%.", r.range(62, 91))),
            ]);
            st.section("Interpretation", vec![p("Findings consistent with sleep-disordered breathing.")]);
            docs.push(st);
        }
        Fact::Missing => {
            note.section("Testing", vec![p("No sleep study on file."), ahi_txt.map(p).unwrap_or_else(none)]);
        }
    }
    note.section("Plan", vec![p("CPAP at auto settings 5-15 cm H2O with heated humidification.")]);
    docs.insert(0, note);
    docs
}

// ------------------------------------------------------------------ bariatric

fn bariatric(r: &mut Rng, f: &Facts, c: &Ctx) -> Vec<DocDraft> {
    let mut note = DocDraft::new(DocumentKind::ProgressNote, "Surgical consult", ago(c, r.range(3, 25)));
    let bmi: Option<i64> = match (f.get("bmi-40"), f.get("bmi-35")) {
        (Fact::Missing, _) => None,
        (Fact::Pos, _) => Some(r.range(401, 528)),
        (_, Fact::Pos) => Some(r.range(351, 399)),
        _ => Some(r.range(312, 349)),
    };
    let weight = p(format!("Weight {} kg.", r.range(98, 162)));
    let bmi_p = match bmi {
        Some(v) => p(format!("{} {}.{}.", r.pick(&["BMI", "BMI today", "Body mass index of"]), v / 10, v % 10)),
        None => p("Height not recorded at this visit."),
    };
    note.section("Vitals", vec![weight, bmi_p]);
    let com = match f.get("comorbidity") {
        Fact::Pos => p(r.pick(&["Comorbidities include type 2 diabetes and obstructive sleep apnea.", "Hypertension on lisinopril; hyperlipidemia on a statin."])),
        Fact::Neg => p("Denies type 2 diabetes or hypertension."),
        Fact::Missing => none(),
    };
    let diet = match f.get("supervised-diet") {
        Fact::Pos => {
            let m = r.range(6, 13);
            match r.below(2) {
                0 => p(format!("Completed a {m}-month medically supervised diet with {} lb weight loss.", r.range(5, 19))),
                _ => p(format!("Participated in a supervised weight loss program for {} months.", n(r, m))),
            }
        }
        Fact::Neg => {
            let m = r.range(2, 5);
            p(format!("Medically supervised diet for {} months so far.", n(r, m)))
        }
        Fact::Missing => near("supervised-diet", format!("Enrolled in the clinic weight management program since {}, attending monthly visits.", ago(c, r.range(200, 320)).format("%B %Y"))),
    };
    note.section("History", vec![com, diet]);
    let psych = match f.get("psych-eval") {
        Fact::Pos => p(format!("Psychological evaluation completed {}: cleared for surgery.", date_ago(r, c, 15, 90))),
        Fact::Neg => p("No psychological evaluation on file."),
        Fact::Missing => none(),
    };
    let nutr = match f.get("nutrition-consult") {
        Fact::Pos => p(r.pick(&["Nutrition consultation completed with a registered dietitian.", "Seen by a registered dietitian for pre-operative education."])),
        Fact::Neg => p("Has not had a nutrition consultation."),
        Fact::Missing => none(),
    };
    let tob = match f.get("no-tobacco") {
        Fact::Pos => p(r.pick(&["Denies tobacco use.", "Former smoker, quit 2019; denies nicotine use."])),
        Fact::Neg => p("Reports current tobacco use, half a pack per day."),
        Fact::Missing => none(),
    };
    note.section("Pre-operative workup", vec![psych, nutr, tob]);
    note.section("Plan", vec![p(r.pick(&["Laparoscopic sleeve gastrectomy.", "Laparoscopic Roux-en-Y gastric bypass."]))]);
    vec![note]
}

// ------------------------------------------------------------------ total knee arthroplasty

fn knee(r: &mut Rng, f: &Facts, c: &Ctx) -> Vec<DocDraft> {
    let side = r.pick(&["left", "right"]).to_string();
    let mut docs = Vec::new();
    let mut note = DocDraft::new(DocumentKind::ProgressNote, "Orthopedic visit", ago(c, r.range(2, 20)));
    note.section("Chief complaint", vec![p(format!("{} knee pain for {} years.", cap(&side), r.range(2, 9)))]);
    let func = match f.get("functional-limitation") {
        Fact::Pos => p(r.pick(&["Knee pain limits activities of daily living and causes night pain.", "Difficulty walking more than one block.", "Unable to climb stairs without a rail."])),
        Fact::Neg => p("Denies difficulty walking; plays doubles tennis weekly."),
        Fact::Missing => near("functional-limitation", "Uses a cane for community distances."),
    };
    let pt = match f.get("pt-12wk") {
        Fact::Pos => {
            let w = r.range(12, 17);
            p(format!("Completed {} weeks of physical therapy.", n(r, w)))
        }
        Fact::Neg => {
            let w = r.range(4, 9);
            p(format!("Physical therapy for {} weeks, stopped due to pain.", n(r, w)))
        }
        Fact::Missing => none(),
    };
    let nsaid = match f.get("nsaid-3mo") {
        Fact::Pos => {
            let m = r.range(4, 10);
            p(format!("{} daily for {} months with partial relief.", r.pick(&["Meloxicam", "Naproxen", "Diclofenac"]), n(r, m)))
        }
        Fact::Neg => {
            let w = r.range(3, 7);
            p(format!("Naproxen for {} weeks, stopped due to stomach upset.", n(r, w)))
        }
        Fact::Missing => none(),
    };
    let inj = match f.get("injection") {
        Fact::Pos => p(format!("Corticosteroid injection on {} gave brief relief.", date_ago(r, c, 60, 200))),
        Fact::Neg => p("No corticosteroid injection to date."),
        Fact::Missing => none(),
    };
    note.section("History", vec![func, pt, nsaid, inj]);
    let bmi = match f.get("bmi-under-40") {
        Fact::Pos => p(format!("BMI {}.{}.", r.range(24, 40), r.range(0, 10))),
        Fact::Neg => p(format!("BMI {}.{}.", r.range(41, 47), r.range(0, 10))),
        Fact::Missing => none(),
    };
    note.section("Exam", vec![bmi, p(format!("Varus deformity, flexion to {} degrees, crepitus.", r.range(95, 121)))]);
    let severe = match f.get("severe-oa") {
        Fact::Pos => p(r.pick(&["Bone-on-bone medial compartment with large osteophytes.", "Kellgren-Lawrence grade 4 osteoarthritis.", "Severe joint space narrowing medially with subchondral cysts."])),
        Fact::Neg => p("No severe joint space narrowing; moderate osteoarthritis."),
        Fact::Missing => near("severe-oa", "Marked medial joint space loss with subchondral sclerosis."),
    };
    match f.get("imaging-12mo") {
        Fact::Pos => {
            let mut img = DocDraft::new(DocumentKind::ImagingReport, "Knee x-ray report", ago(c, r.range(20, 250)));
            img.section("Exam", vec![p(format!("Weight-bearing radiographs of the {side} knee, 3 views."))]);
            img.section("Findings", vec![severe]);
            img.section("Impression", vec![p("Tricompartmental degenerative change.")]);
            docs.push(img);
        }
        Fact::Neg => {
            let d = date_ago(r, c, 420, 900);
            note.section("Imaging", vec![p(format!("Last knee x-ray on {d}.")), severe]);
        }
        Fact::Missing => note.section("Imaging", vec![severe]),
    }
    note.section("Plan", vec![p(format!("{} total knee arthroplasty.", cap(&side)))]);
    docs.insert(0, note);
    docs
}

// ------------------------------------------------------------------ PT extension

fn pt_extension(r: &mut Rng, f: &Facts, c: &Ctx) -> Vec<DocDraft> {
    let mut docs = Vec::new();
    let mut note = DocDraft::new(DocumentKind::PtNote, "PT progress report", ago(c, r.range(1, 6)));
    let area = r.pick(&["knee", "shoulder", "lumbar", "hip"]).to_string();
    note.section("Diagnosis", vec![p(format!("Outpatient rehabilitation for {area} pain and weakness."))]);
    let visits = match f.get("visits-4wk") {
        Fact::Pos => {
            let w = r.range(6, 11);
            p(format!("Patient has attended physical therapy for {} weeks, {} visits.", n(r, w), w * 2))
        }
        Fact::Neg => {
            let w = r.range(2, 4);
            p(format!("Physical therapy started {} weeks ago.", n(r, w)))
        }
        Fact::Missing => none(),
    };
    let prog = match f.get("progress-noted") {
        Fact::Pos => p(r.pick(&["Measurable improvement in gait speed and stair climbing.", "Functional gains in lifting and carrying.", "Improved range of motion, now 0-125 degrees."])),
        Fact::Neg => p("No measurable improvement over the last month."),
        Fact::Missing => none(),
    };
    let lefs = match f.get("lefs-40") {
        Fact::Pos => p(format!("LEFS {}/80, up from {}.", r.range(41, 66), r.range(22, 36))),
        Fact::Neg => p(format!("LEFS {}/80.", r.range(18, 39))),
        Fact::Missing => none(),
    };
    let plateau = match f.get("not-plateau") {
        Fact::Pos => p("Not yet at a plateau; steady gains each week."),
        Fact::Neg => p("Progress has plateaued over the last three visits."),
        Fact::Missing => none(),
    };
    note.section("Progress", vec![visits, prog, lefs, plateau]);
    let reeval = match f.get("recent-reeval") {
        Fact::Pos => p(format!("Re-evaluation completed {}.", date_ago(r, c, 1, 30))),
        Fact::Neg => p(format!("Last re-evaluation on {}.", date_ago(r, c, 100, 200))),
        Fact::Missing => none(),
    };
    let poc = match f.get("plan-of-care") {
        Fact::Pos => p(format!("Updated plan of care: continue {} visits per week for {} more weeks.", r.range(2, 4), r.range(4, 9))),
        Fact::Neg => p("No updated plan of care submitted with this request."),
        Fact::Missing => none(),
    };
    note.section("Assessment", vec![reeval, poc]);
    docs.push(note);
    if r.chance(0.35) {
        let mut ref_note = DocDraft::new(DocumentKind::ProgressNote, "Referral note", ago(c, r.range(30, 70)));
        ref_note.section("", vec![
            p(format!("Referred for outpatient rehabilitation of the {area}.")),
            p("Home exercises reviewed."),
            p("Return to clinic as needed."),
        ]);
        docs.push(ref_note);
    }
    docs
}

// ------------------------------------------------------------------ cardiac stress imaging

fn cardiac(r: &mut Rng, f: &Facts, c: &Ctx) -> Vec<DocDraft> {
    let mut note = DocDraft::new(DocumentKind::ProgressNote, "Cardiology consult", ago(c, r.range(1, 15)));
    let cp = match f.get("chest-pain") {
        Fact::Pos => {
            let w = r.range(2, 8);
            p(r.pick(&["Exertional chest pressure for {w} weeks, relieved by rest.", "Intermittent chest pain walking uphill for {w} weeks.", "New exertional dyspnea and angina over {w} weeks."]).replace("{w}", &n(r, w)))
        }
        Fact::Neg => p("Denies chest pain or pressure."),
        Fact::Missing => p("Referred for further cardiac evaluation."),
    };
    note.section("History of present illness", vec![cp]);
    let mut rf = Vec::new();
    rf.push(match f.get("diabetes") {
        Fact::Pos => p("Type 2 diabetes on metformin."),
        Fact::Neg => p("No history of diabetes."),
        Fact::Missing => none(),
    });
    rf.push(match f.get("hypertension") {
        Fact::Pos => p("Hypertension on lisinopril."),
        Fact::Neg => p("Denies hypertension."),
        Fact::Missing => none(),
    });
    rf.push(match f.get("hyperlipidemia") {
        Fact::Pos => p(format!("Hyperlipidemia, LDL {}.", r.range(140, 201))),
        Fact::Neg => p("No hyperlipidemia on recent labs."),
        Fact::Missing => none(),
    });
    rf.push(match f.get("smoking") {
        Fact::Pos => p(format!("Current smoker, {} pack-years.", r.range(10, 41))),
        Fact::Neg => p("Denies tobacco use."),
        Fact::Missing => none(),
    });
    note.section("Risk factors", rf);
    let ex = match f.get("exercise-limitation") {
        Fact::Pos => p(r.pick(&["Unable to exercise on a treadmill due to knee arthritis.", "Limited exercise tolerance after a recent hip fracture.", "Paced rhythm with an uninterpretable baseline ECG."])),
        Fact::Neg => p("Walks two miles daily; denies limited exercise tolerance."),
        Fact::Missing => near("exercise-limitation", "Uses a walker at home after a fall."),
    };
    let ecg = match f.get("abnormal-ecg") {
        Fact::Pos => p(r.pick(&["Resting ECG shows T wave inversion in V4-V6.", "Resting ECG with 1 mm ST depression in the lateral leads."])),
        Fact::Neg => p("Resting ECG negative for ST depression."),
        Fact::Missing => none(),
    };
    note.section("Exam", vec![p(format!("BP {}/{}, HR {}.", r.range(118, 162), r.range(70, 96), r.range(58, 92))), ex, ecg]);
    note.section("Plan", vec![p(r.pick(&["Pharmacologic nuclear stress test.", "Stress echocardiogram."]))]);
    vec![note]
}
