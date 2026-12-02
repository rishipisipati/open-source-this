//! Outreach message templates with `{{variable}}` placeholders. Pure.

use super::money::format_percent;

pub const KNOWN_VARIABLES: [&str; 4] = ["handle", "first_name", "product", "commission"];

pub struct TemplateVars<'a> {
    pub handle: &'a str,
    pub display_name: &'a str,
    pub product: &'a str,
    pub commission_bps: i32,
}

/// Splits a template into literal and variable parts. Unclosed `{{` is literal text.
fn tokens(template: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else { break };
        if start > 0 {
            out.push((false, &rest[..start]));
        }
        out.push((true, rest[start + 2..start + 2 + len].trim()));
        rest = &rest[start + 2 + len + 2..];
    }
    if !rest.is_empty() {
        out.push((false, rest));
    }
    out
}

/// Unknown variable names in order of first appearance, deduplicated.
pub fn unknown_variables(template: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (is_var, t) in tokens(template) {
        if is_var && !KNOWN_VARIABLES.contains(&t) && !out.iter().any(|u| u == t) {
            out.push(t.to_string());
        }
    }
    out
}

pub fn first_name(display_name: &str) -> &str {
    display_name.split_whitespace().next().unwrap_or(display_name)
}

/// Renders known variables; unknown ones are left as written (`{{name}}`).
pub fn render(template: &str, v: &TemplateVars<'_>) -> String {
    let mut s = String::with_capacity(template.len() + 32);
    for (is_var, t) in tokens(template) {
        if !is_var {
            s.push_str(t);
            continue;
        }
        match t {
            "handle" => s.push_str(v.handle),
            "first_name" => s.push_str(first_name(v.display_name)),
            "product" => s.push_str(v.product),
            "commission" => s.push_str(&format_percent(v.commission_bps)),
            other => {
                s.push_str("{{");
                s.push_str(other);
                s.push_str("}}");
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> TemplateVars<'static> {
        TemplateVars { handle: "glowwithmaya", display_name: "Maya Chen", product: "Hydra-Silk Serum 30ml", commission_bps: 1500 }
    }

    #[test]
    fn renders_known_variables() {
        let t = "Hi {{first_name}} (@{{ handle }}), want to try {{product}}? {{commission}} commission.";
        assert_eq!(render(t, &vars()), "Hi Maya (@glowwithmaya), want to try Hydra-Silk Serum 30ml? 15% commission.");
        assert!(unknown_variables(t).is_empty());
    }

    #[test]
    fn reports_unknown_variables_once() {
        let t = "{{discount}} and {{discount}} {{ code }} {{handle}} {{unclosed";
        assert_eq!(unknown_variables(t), vec!["discount", "code"]);
        assert_eq!(render(t, &vars()), "{{discount}} and {{discount}} {{code}} glowwithmaya {{unclosed");
    }
}
