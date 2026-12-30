//! Six open SAMPLE policies written for this project (not clinical guidance, not derived from any
//! licensed criteria set). Each is a criteria tree in the exact contract JSON.

use serde_json::{json, Value};

pub struct SamplePolicy {
    pub slug: &'static str,
    pub name: &'static str,
    pub cpt_prefixes: &'static [&'static str],
    pub tree: Value,
}

fn leaf(key: &str, text: &str, matcher: Value) -> Value {
    json!({"type": "criterion", "key": key, "text": text, "matcher": matcher})
}

fn group(key: &str, rule: &str, n: Option<u32>, children: Vec<Value>) -> Value {
    json!({"type": "group", "key": key, "rule": rule, "n": n, "children": children})
}

fn phrase(phrases: &[&str], expect: &str) -> Value {
    json!({"kind": "phrase", "phrases": phrases, "expect": expect})
}

fn number(labels: &[&str], comparator: &str, value: f64, unit: Option<&str>) -> Value {
    json!({"kind": "number", "labels": labels, "comparator": comparator, "value": value, "unit": unit})
}

fn duration(phrases: &[&str], min: i64, unit: &str) -> Value {
    json!({"kind": "duration", "phrases": phrases, "min": min, "unit": unit})
}

fn recency(phrases: &[&str], within_months: i64) -> Value {
    json!({"kind": "recency", "phrases": phrases, "within_months": within_months})
}

fn code(system: &str, prefixes: &[&str]) -> Value {
    json!({"kind": "code", "system": system, "prefixes": prefixes})
}

pub fn lumbar_tree(symptom_weeks: i64, pt_weeks: i64) -> Value {
    group("root", "all_of", None, vec![
        group("indication", "any_of", None, vec![
            group("red-flags", "any_of", None, vec![
                leaf("neuro-deficit", "Progressive neurological deficit documented",
                    phrase(&["foot drop", "progressive weakness", "dermatomal numbness", "motor deficit"], "present")),
                leaf("cauda-equina", "Bowel or bladder dysfunction or saddle anesthesia",
                    phrase(&["bowel or bladder dysfunction", "saddle anesthesia", "urinary retention"], "present")),
            ]),
            group("failed-conservative", "all_of", None, vec![
                leaf("symptoms-6wk", &format!("Low back or radicular symptoms for {symptom_weeks} weeks or more"),
                    duration(&["low back pain", "radicular symptoms", "sciatica", "radiating leg pain"], symptom_weeks, "weeks")),
                leaf("pt-6wk", &format!("Physical therapy for {pt_weeks} weeks or more"),
                    duration(&["physical therapy", "PT", "home exercise program"], pt_weeks, "weeks")),
                leaf("xray-12mo", "Lumbar x-ray within the last 12 months",
                    recency(&["lumbar x-ray", "lumbar spine x-ray", "lumbar radiographs"], 12)),
            ]),
        ]),
        leaf("dx-code", "Diagnosis of lumbar radiculopathy or disc disorder", code("icd10", &["M54.1", "M51"])),
    ])
}

pub fn knee_tree(pt_weeks: i64) -> Value {
    group("root", "all_of", None, vec![
        leaf("imaging-12mo", "Knee radiographs within the last 12 months",
            recency(&["knee x-ray", "knee radiographs", "weight-bearing radiographs"], 12)),
        leaf("severe-oa", "Severe osteoarthritis on imaging",
            phrase(&["bone-on-bone", "severe joint space narrowing", "Kellgren-Lawrence grade 4", "grade 4 osteoarthritis"], "present")),
        leaf("functional-limitation", "Pain limits daily function",
            phrase(&["limits activities of daily living", "difficulty walking", "unable to climb stairs", "night pain"], "present")),
        group("conservative-care", "at_least", Some(2), vec![
            leaf("pt-12wk", &format!("Physical therapy for {pt_weeks} weeks or more"),
                duration(&["physical therapy", "PT", "home exercise program"], pt_weeks, "weeks")),
            leaf("nsaid-3mo", "Anti-inflammatory medication for 3 months or more",
                duration(&["NSAID", "naproxen", "meloxicam", "ibuprofen", "diclofenac"], 3, "months")),
            leaf("injection", "Intra-articular injection tried",
                phrase(&["corticosteroid injection", "steroid injection", "hyaluronic acid injection"], "present")),
        ]),
        leaf("bmi-under-40", "BMI under 40", number(&["BMI", "body mass index"], "lt", 40.0, None)),
        leaf("dx-oa", "Diagnosis of knee osteoarthritis", code("icd10", &["M17"])),
    ])
}

pub fn all() -> Vec<SamplePolicy> {
    vec![
        SamplePolicy {
            slug: "lumbar-spine-mri",
            name: "Lumbar spine MRI",
            cpt_prefixes: &["72148", "72149", "72158"],
            tree: lumbar_tree(6, 6),
        },
        SamplePolicy {
            slug: "cpap-osa",
            name: "CPAP for obstructive sleep apnea",
            cpt_prefixes: &["E0601"],
            tree: group("root", "all_of", None, vec![
                leaf("sleep-study-12mo", "Diagnostic sleep study within the last 12 months",
                    recency(&["polysomnography", "sleep study", "home sleep apnea test"], 12)),
                group("osa-severity", "any_of", None, vec![
                    leaf("ahi-15", "AHI of 15 events/hr or more", number(&["AHI", "apnea-hypopnea index"], "gte", 15.0, Some("events/hr"))),
                    group("mild-with-symptoms", "all_of", None, vec![
                        leaf("ahi-5", "AHI of 5 events/hr or more", number(&["AHI", "apnea-hypopnea index"], "gte", 5.0, Some("events/hr"))),
                        leaf("osa-symptoms", "Daytime sleepiness, insomnia or hypertension",
                            phrase(&["excessive daytime sleepiness", "insomnia", "hypertension"], "present")),
                    ]),
                ]),
                leaf("f2f-eval", "Face-to-face evaluation before the study",
                    phrase(&["face-to-face evaluation", "sleep medicine consultation"], "present")),
                leaf("dx-osa", "Diagnosis of obstructive sleep apnea", code("icd10", &["G47.33"])),
            ]),
        },
        SamplePolicy {
            slug: "bariatric-surgery",
            name: "Bariatric surgery",
            cpt_prefixes: &["43644", "43645", "43770", "43775"],
            tree: group("root", "all_of", None, vec![
                group("bmi-threshold", "any_of", None, vec![
                    leaf("bmi-40", "BMI of 40 or more", number(&["BMI", "body mass index"], "gte", 40.0, None)),
                    group("bmi-35-comorbidity", "all_of", None, vec![
                        leaf("bmi-35", "BMI of 35 or more", number(&["BMI", "body mass index"], "gte", 35.0, None)),
                        leaf("comorbidity", "Obesity-related comorbidity",
                            phrase(&["type 2 diabetes", "obstructive sleep apnea", "hypertension", "hyperlipidemia"], "present")),
                    ]),
                ]),
                leaf("supervised-diet", "Medically supervised weight loss for 6 months or more",
                    duration(&["supervised weight loss program", "medically supervised diet", "weight management program"], 6, "months")),
                leaf("psych-eval", "Pre-operative psychological evaluation",
                    phrase(&["psychological evaluation", "psychiatric evaluation", "behavioral health evaluation"], "present")),
                leaf("nutrition-consult", "Nutrition consultation",
                    phrase(&["nutrition consultation", "registered dietitian"], "present")),
                leaf("no-tobacco", "No current tobacco use", phrase(&["tobacco use", "current smoker", "nicotine use"], "absent")),
                leaf("dx-obesity", "Diagnosis of severe obesity", code("icd10", &["E66.01", "E66.2", "Z68.3", "Z68.4"])),
            ]),
        },
        SamplePolicy {
            slug: "total-knee-arthroplasty",
            name: "Total knee arthroplasty",
            cpt_prefixes: &["27447"],
            tree: knee_tree(12),
        },
        SamplePolicy {
            slug: "pt-extension",
            name: "Outpatient physical therapy extension",
            cpt_prefixes: &["97110", "97112", "97140", "97530", "97164"],
            tree: group("root", "all_of", None, vec![
                leaf("plan-of-care", "Updated plan of care with goals", phrase(&["plan of care", "treatment goals"], "present")),
                group("progress", "any_of", None, vec![
                    leaf("progress-noted", "Measurable functional progress",
                        phrase(&["measurable improvement", "functional gains", "improved range of motion", "improved strength"], "present")),
                    leaf("lefs-40", "LEFS score of 40 or more", number(&["LEFS", "lower extremity functional scale"], "gte", 40.0, None)),
                ]),
                leaf("not-plateau", "Progress has not plateaued", phrase(&["plateau", "plateaued", "no further progress"], "absent")),
                leaf("recent-reeval", "Re-evaluation within the last 2 months",
                    recency(&["re-evaluation", "reassessment"], 2)),
                leaf("visits-4wk", "Current episode of 4 weeks or more",
                    duration(&["physical therapy", "PT", "skilled therapy"], 4, "weeks")),
                leaf("dx-msk", "Musculoskeletal diagnosis", code("icd10", &["M25.5", "M54", "M17", "S83", "M75", "Z96.65", "Z47"])),
            ]),
        },
        SamplePolicy {
            slug: "cardiac-stress-imaging",
            name: "Cardiac stress imaging",
            cpt_prefixes: &["78451", "78452", "93350", "93351"],
            tree: group("root", "all_of", None, vec![
                group("indication", "any_of", None, vec![
                    leaf("chest-pain", "Chest pain or anginal equivalent",
                        phrase(&["chest pain", "chest pressure", "angina", "exertional dyspnea"], "present")),
                    leaf("abnormal-ecg", "Abnormal resting ECG",
                        phrase(&["ST depression", "abnormal ECG", "left bundle branch block", "T wave inversion"], "present")),
                ]),
                group("risk-factors", "at_least", Some(2), vec![
                    leaf("diabetes", "Diabetes", phrase(&["diabetes"], "present")),
                    leaf("hypertension", "Hypertension", phrase(&["hypertension"], "present")),
                    leaf("hyperlipidemia", "Hyperlipidemia", phrase(&["hyperlipidemia", "high cholesterol"], "present")),
                    leaf("smoking", "Current smoker", phrase(&["current smoker", "tobacco use"], "present")),
                ]),
                leaf("exercise-limitation", "Cannot do a plain exercise ECG",
                    phrase(&["unable to exercise", "limited exercise tolerance", "uninterpretable baseline ECG"], "present")),
                leaf("dx-cardiac", "Cardiac symptom or disease diagnosis", code("icd10", &["R07", "I20", "I25", "R06.0", "R94.31"])),
            ]),
        },
    ]
}

#[cfg(test)]
mod tests {
    use crate::domain::{tree, types::Tree};

    #[test]
    fn sample_trees_are_valid() {
        let mut trees: Vec<serde_json::Value> = super::all().into_iter().map(|p| p.tree).collect();
        trees.push(super::lumbar_tree(4, 6));
        trees.push(super::lumbar_tree(6, 8));
        trees.push(super::knee_tree(6));
        for t in trees {
            let g = serde_json::from_value::<Tree>(t).expect("parses").0;
            assert!(tree::validate(&g, "tree").is_ok(), "{:?}", tree::validate(&g, "tree"));
        }
    }
}
