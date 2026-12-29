use crate::{answer::ask, index::Index, model::Provider, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize)]
struct Gold {
    id: String,
    category: String,
    question: String,
    expected: Option<String>,
    doc: Option<String>,
    page: Option<u32>,
    section: Option<String>,
}
#[derive(Serialize, Default)]
struct Group {
    total: usize,
    correct: usize,
}
fn rate(a: usize, b: usize) -> Option<f64> {
    if b == 0 {
        None
    } else {
        Some(a as f64 / b as f64)
    }
}

pub fn run(index: &Index, path: &Path, provider: Option<&Provider>) -> Result<Value> {
    let source = std::fs::read_to_string(path)?;
    let (
        mut n,
        mut positives,
        mut correct,
        mut exact,
        mut citations,
        mut good_cites,
        mut right_abstain,
        mut abstained,
    ) = (0, 0, 0, 0, 0, 0, 0, 0);
    let mut rejected = 0;
    let mut groups = BTreeMap::<String, Group>::new();
    let mut times = vec![];
    let mut failures = vec![];
    for l in source.lines().filter(|l| !l.trim().is_empty()) {
        let g: Gold = serde_json::from_str(l)?;
        let a = ask(index, &g.question, provider)?;
        rejected += usize::from(a.reason == Some("model_did_not_return_supported_evidence"));
        n += 1;
        positives += usize::from(g.expected.is_some());
        abstained += usize::from(a.answer.is_none());
        let ok = a.answer == g.expected;
        correct += usize::from(ok);
        exact += usize::from(ok && g.expected.is_some());
        right_abstain += usize::from(g.expected.is_none() && a.answer.is_none());
        for c in &a.citations {
            citations += 1;
            let valid = index
                .document(&c.doc)?
                .and_then(|d| {
                    d.lines()
                        .nth(c.line as usize - 1)
                        .map(|v| v == format!("- {}", c.quote))
                })
                .unwrap_or(false);
            good_cites += usize::from(
                valid
                    && Some(&c.doc) == g.doc.as_ref()
                    && Some(c.page) == g.page
                    && Some(&c.section) == g.section.as_ref()
                    && g.expected.as_ref() == Some(&c.value),
            );
        }
        let group = groups.entry(g.category).or_default();
        group.total += 1;
        group.correct += usize::from(ok);
        if !ok {
            failures
                .push(json!({"id":g.id,"expected":g.expected,"actual":a.answer,"reason":a.reason}))
        }
        times.push(a.latency_us);
    }
    if n == 0 {
        return Err("empty benchmark".into());
    }
    times.sort_unstable();
    let pct = |p: usize| times[(n * p).div_ceil(100) - 1];
    Ok(
        json!({"mode":if provider.is_some(){"grounded-llm"}else{"extractive-baseline"},"model":provider.map(|p|&p.model),
        "questions":n,"answerable":positives,"should_abstain":n-positives,"answered":n-abstained,
        "format":provider.map(|_|std::env::var("FINDOC_FORMAT").unwrap_or_else(|_|"schema".into())),"value_match":provider.map(|p|if p.punctuation{"punctuation"}else{"strict"}),"validation_rejections":rejected,
        "model_calls":if provider.is_some(){n-abstained+rejected}else{0},"coverage":rate(n-abstained,n),
        "accuracy":rate(correct,n),"answerable_exact_match":rate(exact,positives),
        "citation_precision":rate(good_cites,citations),"citations_returned":citations,
        "abstention_recall":rate(right_abstain,n-positives),"abstention_precision":rate(right_abstain,abstained),
        "latency_us":{"p50":pct(50),"p95":pct(95),"max":times[n-1]},"cost_usd":null,
        "cost_note":"No billed cost telemetry. Not estimated.","categories":groups,"failures":failures}),
    )
}
