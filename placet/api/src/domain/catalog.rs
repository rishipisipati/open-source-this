//! Service names for request codes (the New request form sends codes only).

const SERVICES: &[(&str, &str)] = &[
    ("72148", "MRI lumbar spine without contrast"),
    ("72149", "MRI lumbar spine with contrast"),
    ("72158", "MRI lumbar spine without and with contrast"),
    ("E0601", "CPAP device"),
    ("43644", "Laparoscopic gastric bypass"),
    ("43645", "Laparoscopic gastric bypass with small bowel reconstruction"),
    ("43770", "Laparoscopic adjustable gastric band"),
    ("43775", "Laparoscopic sleeve gastrectomy"),
    ("27447", "Total knee arthroplasty"),
    ("97110", "Physical therapy, therapeutic exercise"),
    ("97112", "Physical therapy, neuromuscular re-education"),
    ("97140", "Physical therapy, manual therapy"),
    ("97530", "Physical therapy, therapeutic activities"),
    ("97164", "Physical therapy re-evaluation"),
    ("78451", "Myocardial perfusion imaging, single study"),
    ("78452", "Myocardial perfusion imaging, multiple studies"),
    ("93350", "Stress echocardiography"),
    ("93351", "Stress echocardiography with ECG monitoring"),
];

/// Name of the first request code we know, else "Service <code>".
pub fn service_name(cpt_codes: &[String]) -> String {
    cpt_codes
        .iter()
        .find_map(|c| SERVICES.iter().find(|(k, _)| k == c).map(|(_, n)| (*n).to_string()))
        .unwrap_or_else(|| format!("Service {}", cpt_codes.first().map_or("", String::as_str)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::service_name(&["99999".into(), "27447".into()]), "Total knee arthroplasty");
        assert_eq!(super::service_name(&["99999".into()]), "Service 99999");
    }
}
