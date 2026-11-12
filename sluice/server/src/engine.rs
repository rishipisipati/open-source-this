//! Single-token process engine. Mirrors `web/src/lib/engine.ts` so the
//! in-browser simulator and the server always agree.

use serde_json::{Map, Number, Value};

use crate::expr::{self, truthy};
use crate::model::{
    FieldType, FlowEdge, FormField, HistoryEntry, Instance, NodeKind, Process, Status, Task, Vars,
};

pub const MAX_STEPS: usize = 500;

pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("{0}")]
    Invalid(String),
    #[error("Instance is not waiting for a task")]
    NotWaiting,
}

fn outgoing<'a>(p: &'a Process, node_id: &str) -> Vec<&'a FlowEdge> {
    p.edges.iter().filter(|e| e.from == node_id).collect()
}

fn is_blank(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || v.and_then(Value::as_str) == Some("")
}

pub fn coerce_field(f: &FormField, raw: Option<&Value>) -> Value {
    if is_blank(raw) {
        return if f.kind == FieldType::Boolean {
            Value::Bool(false)
        } else {
            Value::Null
        };
    }
    let raw = raw.unwrap();
    match f.kind {
        FieldType::Number => {
            let n = match raw {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse::<f64>().ok(),
                _ => None,
            };
            match n {
                Some(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 => {
                    Value::Number(Number::from(n as i64))
                }
                Some(n) if n.is_finite() => Number::from_f64(n)
                    .map(Value::Number)
                    .unwrap_or(Value::Null),
                _ => Value::Null,
            }
        }
        FieldType::Boolean => Value::Bool(
            matches!(raw, Value::Bool(true)) || matches!(raw.as_str(), Some("true" | "on")),
        ),
        _ => match raw {
            Value::String(s) => Value::String(s.clone()),
            other => Value::String(other.to_string()),
        },
    }
}

pub fn validate_form(
    fields: &[FormField],
    data: &Map<String, Value>,
) -> Vec<(String, &'static str)> {
    let mut errs = Vec::new();
    for f in fields {
        let raw = data.get(&f.key);
        let v = coerce_field(f, raw);
        if f.kind == FieldType::Number && !is_blank(raw) && v.is_null() {
            errs.push((f.key.clone(), "Must be a number"));
        } else if f.required == Some(true)
            && f.kind != FieldType::Boolean
            && (v.is_null() || v.as_str() == Some(""))
        {
            errs.push((f.key.clone(), "Required"));
        } else if f.kind == FieldType::Select {
            if let (Some(s), Some(opts)) = (v.as_str(), &f.options) {
                if !opts.iter().any(|o| o == s) {
                    errs.push((f.key.clone(), "Pick one of the options"));
                }
            }
        }
    }
    errs
}

pub fn new_instance(p: &Process, vars: Vars) -> Instance {
    let start = p.nodes.iter().find(|n| n.kind == NodeKind::Start);
    let t = now();
    Instance {
        id: format!("run_{}", uuid::Uuid::new_v4().simple()),
        process_id: p.id.clone(),
        process_name: p.name.clone(),
        process_version: p.version,
        status: if start.is_some() {
            Status::Running
        } else {
            Status::Failed
        },
        current: start.map(|n| n.id.clone()),
        vars,
        history: vec![],
        error: if start.is_some() {
            None
        } else {
            Some("Process has no start node".into())
        },
        created_at: t.clone(),
        updated_at: t,
    }
}

fn fail(mut inst: Instance, msg: impl Into<String>) -> Instance {
    inst.status = Status::Failed;
    inst.error = Some(msg.into());
    inst.updated_at = now();
    inst
}

/// Executes one node. `input` is form data when waiting at a task.
pub fn step_once(p: &Process, mut inst: Instance, input: Option<&Map<String, Value>>) -> Instance {
    if matches!(inst.status, Status::Completed | Status::Failed) {
        return inst;
    }
    let Some(current) = inst.current.clone() else {
        return inst;
    };
    let Some(node) = p.nodes.iter().find(|n| n.id == current) else {
        return fail(inst, format!("Node {current} no longer exists"));
    };
    let outs = outgoing(p, &node.id);
    let mut vars = inst.vars.clone();
    let mut note: Option<String> = None;
    let mut edge: Option<&FlowEdge> = None;

    let result: Result<(), String> = (|| {
        match node.kind {
            NodeKind::End => {}
            NodeKind::Start => edge = outs.first().copied(),
            NodeKind::Task => {
                let Some(input) = input else { return Ok(()) };
                let fields = node.fields.clone().unwrap_or_default();
                let errs = validate_form(&fields, input);
                if !errs.is_empty() {
                    let list: Vec<String> =
                        errs.iter().map(|(k, m)| format!("{k} ({m})")).collect();
                    return Err(format!("Invalid input: {}", list.join(", ")));
                }
                for f in &fields {
                    vars.insert(f.key.clone(), coerce_field(f, input.get(&f.key)));
                }
                note = Some(if fields.is_empty() {
                    "Done".into()
                } else {
                    fields
                        .iter()
                        .map(|f| format!("{} = {}", f.key, vars[&f.key]))
                        .collect::<Vec<_>>()
                        .join(", ")
                });
                edge = outs.first().copied();
            }
            NodeKind::Automation => {
                let mut parts = vec![];
                for a in node.assignments.iter().flatten() {
                    let key = a.key.trim();
                    if key.is_empty() {
                        continue;
                    }
                    let v = expr::eval(&a.expr, &vars).map_err(|e| e.0)?;
                    parts.push(format!("{key} = {v}"));
                    vars.insert(key.to_string(), v);
                }
                if !parts.is_empty() {
                    note = Some(parts.join(", "));
                }
                edge = outs.first().copied();
            }
            NodeKind::Decision => {
                for e in &outs {
                    let cond = e.condition.as_deref().unwrap_or("").trim();
                    if e.is_default == Some(true) || cond.is_empty() {
                        continue;
                    }
                    if truthy(&expr::eval(cond, &vars).map_err(|e| e.0)?) {
                        edge = Some(e);
                        note = Some(format!("{cond} → true"));
                        break;
                    }
                }
                if edge.is_none() {
                    edge = outs
                        .iter()
                        .find(|e| e.is_default == Some(true))
                        .or_else(|| {
                            outs.iter()
                                .find(|e| e.condition.as_deref().unwrap_or("").trim().is_empty())
                        })
                        .copied();
                    if edge.is_some() {
                        note = Some("no condition matched → default".into());
                    }
                }
                if edge.is_none() {
                    return Err(format!(
                        "No branch of \"{}\" matched and there is no default",
                        node.label
                    ));
                }
            }
        }
        Ok(())
    })();

    if let Err(msg) = result {
        return fail(inst, msg);
    }

    if node.kind == NodeKind::End {
        inst.status = Status::Completed;
        inst.current = None;
        inst.history.push(HistoryEntry {
            node_id: node.id.clone(),
            label: node.label.clone(),
            kind: node.kind,
            at: now(),
            via: None,
            note: None,
        });
        inst.updated_at = now();
        return inst;
    }
    if node.kind == NodeKind::Task && input.is_none() {
        inst.status = Status::Waiting;
        inst.updated_at = now();
        return inst;
    }
    let Some(edge) = edge else {
        inst.vars = vars;
        return fail(
            inst,
            format!("\"{}\" has no outgoing connection", node.label),
        );
    };
    inst.history.push(HistoryEntry {
        node_id: node.id.clone(),
        label: node.label.clone(),
        kind: node.kind,
        at: now(),
        via: Some(edge.id.clone()),
        note,
    });
    inst.vars = vars;
    inst.status = Status::Running;
    inst.current = Some(edge.to.clone());
    inst.updated_at = now();
    inst
}

pub fn run_until_blocked(
    p: &Process,
    inst: Instance,
    input: Option<&Map<String, Value>>,
) -> Instance {
    let mut cur = inst;
    let mut pending = input;
    for _ in 0..MAX_STEPS {
        let next = step_once(p, cur, pending.take());
        if next.status != Status::Running {
            return next;
        }
        cur = next;
    }
    fail(
        cur,
        format!("Stopped after {MAX_STEPS} steps — is there an infinite loop?"),
    )
}

pub fn start(p: &Process, vars: Vars) -> Instance {
    run_until_blocked(p, new_instance(p, vars), None)
}

pub fn complete(
    p: &Process,
    inst: Instance,
    data: &Map<String, Value>,
) -> Result<Instance, EngineError> {
    if inst.status != Status::Waiting {
        return Err(EngineError::NotWaiting);
    }
    let node = inst
        .current
        .as_ref()
        .and_then(|c| p.nodes.iter().find(|n| &n.id == c));
    if let Some(node) = node {
        let errs = validate_form(node.fields.as_deref().unwrap_or_default(), data);
        if !errs.is_empty() {
            let list: Vec<String> = errs.iter().map(|(k, m)| format!("{k} ({m})")).collect();
            return Err(EngineError::Invalid(format!(
                "Invalid input: {}",
                list.join(", ")
            )));
        }
    }
    Ok(run_until_blocked(p, inst, Some(data)))
}

pub fn task_for(p: &Process, inst: &Instance) -> Option<Task> {
    if inst.status != Status::Waiting {
        return None;
    }
    let node = p
        .nodes
        .iter()
        .find(|n| Some(&n.id) == inst.current.as_ref())?;
    Some(Task {
        instance_id: inst.id.clone(),
        process_name: inst.process_name.clone(),
        node_id: node.id.clone(),
        label: node.label.clone(),
        assignee: node.assignee.clone(),
        fields: node.fields.clone().unwrap_or_default(),
        vars: inst.vars.clone(),
        since: inst.updated_at.clone(),
    })
}

/// Structural checks performed before a version can be published.
pub fn validate_process(p: &Process) -> Result<(), String> {
    let starts = p.nodes.iter().filter(|n| n.kind == NodeKind::Start).count();
    if starts != 1 {
        return Err("A process needs exactly one Start node".into());
    }
    if !p.nodes.iter().any(|n| n.kind == NodeKind::End) {
        return Err("A process needs at least one End node".into());
    }
    let ids: std::collections::HashSet<&str> = p.nodes.iter().map(|n| n.id.as_str()).collect();
    if ids.len() != p.nodes.len() {
        return Err("Node ids must be unique".into());
    }
    for e in &p.edges {
        if !ids.contains(e.from.as_str()) || !ids.contains(e.to.as_str()) {
            return Err(format!("Connection {} points at a missing node", e.id));
        }
        if let Some(c) = e.condition.as_deref().filter(|c| !c.trim().is_empty()) {
            expr::parse(c).map_err(|err| format!("Condition \"{c}\": {err}"))?;
        }
    }
    for n in &p.nodes {
        for a in n.assignments.iter().flatten() {
            expr::parse(&a.expr).map_err(|err| format!("\"{}\": {} — {}", n.label, a.key, err))?;
        }
        if n.kind != NodeKind::End && !p.edges.iter().any(|e| e.from == n.id) {
            return Err(format!("\"{}\" leads nowhere", n.label));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn expense() -> Process {
        serde_json::from_value(json!({
            "id": "p", "name": "Expense", "version": 1,
            "nodes": [
                {"id":"start","kind":"start","x":0,"y":0,"label":"Filed"},
                {"id":"submit","kind":"task","x":0,"y":0,"label":"Submit","fields":[
                    {"key":"amount","label":"Amount","type":"number","required":true},
                    {"key":"category","label":"Category","type":"select","options":["Travel","Meals"]}]},
                {"id":"size","kind":"decision","x":0,"y":0,"label":"Over?"},
                {"id":"review","kind":"task","x":0,"y":0,"label":"Review","fields":[{"key":"approved","label":"OK","type":"boolean"}]},
                {"id":"auto","kind":"automation","x":0,"y":0,"label":"Auto","assignments":[{"key":"approved","expr":"true"}]},
                {"id":"ok","kind":"decision","x":0,"y":0,"label":"Approved?"},
                {"id":"pay","kind":"automation","x":0,"y":0,"label":"Pay","assignments":[{"key":"payout","expr":"amount * 1"}]},
                {"id":"done","kind":"end","x":0,"y":0,"label":"Done"},
                {"id":"no","kind":"end","x":0,"y":0,"label":"Rejected"}
            ],
            "edges": [
                {"id":"e1","from":"start","to":"submit"},
                {"id":"e2","from":"submit","to":"size"},
                {"id":"e3","from":"size","to":"review","condition":"amount > 1000"},
                {"id":"e4","from":"size","to":"auto","isDefault":true},
                {"id":"e5","from":"review","to":"ok"},
                {"id":"e8","from":"auto","to":"ok"},
                {"id":"e6","from":"ok","to":"pay","condition":"approved"},
                {"id":"e7","from":"ok","to":"no","isDefault":true},
                {"id":"e9","from":"pay","to":"done"}
            ]
        }))
        .unwrap()
    }

    fn data(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn small_expense_is_auto_approved() {
        let p = expense();
        validate_process(&p).unwrap();
        let i = start(&p, Vars::new());
        assert_eq!(i.status, Status::Waiting);
        assert_eq!(i.current.as_deref(), Some("submit"));
        let i = complete(&p, i, &data(json!({"amount": "250", "category": "Meals"}))).unwrap();
        assert_eq!(i.status, Status::Completed);
        assert_eq!(i.vars["payout"], json!(250));
        assert_eq!(i.history.last().unwrap().label, "Done");
    }

    #[test]
    fn large_expense_waits_for_review_and_can_be_rejected() {
        let p = expense();
        let i = start(&p, Vars::new());
        let i = complete(&p, i, &data(json!({"amount": 1850, "category": "Travel"}))).unwrap();
        assert_eq!(i.status, Status::Waiting);
        assert_eq!(i.current.as_deref(), Some("review"));
        let i = complete(&p, i, &data(json!({"approved": false}))).unwrap();
        assert_eq!(i.status, Status::Completed);
        assert_eq!(i.history.last().unwrap().label, "Rejected");
    }

    #[test]
    fn invalid_input_is_rejected_without_advancing() {
        let p = expense();
        let i = start(&p, Vars::new());
        let e = complete(&p, i.clone(), &data(json!({"amount": "lots"}))).unwrap_err();
        assert!(e.to_string().contains("amount (Must be a number)"));
        let e = complete(&p, i, &data(json!({"amount": 5, "category": "Yachts"}))).unwrap_err();
        assert!(e.to_string().contains("category"));
    }

    #[test]
    fn infinite_loops_are_stopped() {
        let p: Process = serde_json::from_value(json!({
            "id":"l","name":"Loop","nodes":[
                {"id":"s","kind":"start","x":0,"y":0,"label":"S"},
                {"id":"a","kind":"automation","x":0,"y":0,"label":"A","assignments":[{"key":"n","expr":"n + 1"}]},
                {"id":"e","kind":"end","x":0,"y":0,"label":"E"}],
            "edges":[{"id":"1","from":"s","to":"a"},{"id":"2","from":"a","to":"a"}]
        }))
        .unwrap();
        let i = start(&p, Vars::new());
        assert_eq!(i.status, Status::Failed);
        assert!(i.error.unwrap().contains("infinite loop"));
    }
}
