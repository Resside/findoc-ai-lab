use crate::index::{Evidence, Index, METRICS};
use crate::{model::Provider, Result};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Answer {
    pub mode: &'static str,
    pub status: &'static str,
    pub answer: Option<String>,
    pub reason: Option<&'static str>,
    pub citations: Vec<Evidence>,
    pub conflicting_sources: Vec<Evidence>,
    pub latency_us: u128,
}
fn words(s: &str) -> Vec<String> {
    s.to_ascii_lowercase()
        .replace("'s", "")
        .replace("’s", "")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}
fn locate(input: &[String], phrase: &str) -> Option<(usize, usize)> {
    let t = words(phrase);
    input
        .windows(t.len())
        .position(|w| w == t)
        .map(|p| (p, p + t.len()))
}
fn slots<'a>(
    q: &str,
    index: &'a Index,
) -> std::result::Result<(&'a str, i32, &'static str), &'static str> {
    if q.trim().is_empty() || q.len() > 1000 {
        return Err("invalid_question");
    }
    let tokens = words(q);
    let mut used = vec![false; tokens.len()];
    let found: Vec<_> = index
        .issuers
        .iter()
        .filter_map(|s| locate(&tokens, s).map(|r| (s, r)))
        .collect();
    if found.len() != 1 {
        return Err("one_known_issuer_required");
    }
    let (issuer, (a, b)) = found[0];
    used[a..b].fill(true);
    let years: Vec<_> = tokens
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let y = w.strip_prefix("fy").unwrap_or(w);
            if y.len() == 4 {
                y.parse::<i32>().ok().map(|n| (i, n))
            } else {
                None
            }
        })
        .collect();
    if years.len() != 1 {
        return Err("one_fiscal_year_required");
    }
    used[years[0].0] = true;
    let mut matched = Vec::new();
    for (name, aliases) in METRICS {
        if let Some((a, b)) = aliases
            .iter()
            .filter_map(|p| locate(&tokens, p))
            .max_by_key(|(a, b)| b - a)
        {
            matched.push((name, a, b))
        }
    }
    if matched.len() != 1 {
        return Err("one_known_metric_required");
    }
    let (metric, a, b) = matched[0];
    used[a..b].fill(true);
    // Anything with an unrecognised qualifier (e.g. Germany, Q1, adjusted) is out of scope.
    let fillers="what was were is are the a an for in of at did reported report according to revised filing annual fy fiscal year how much many give me please total show from";
    if tokens
        .iter()
        .enumerate()
        .any(|(i, v)| !used[i] && !fillers.split_whitespace().any(|f| f == v))
    {
        return Err("unsupported_qualifier");
    }
    Ok((issuer, years[0].1, metric))
}
pub fn ask(index: &Index, question: &str, provider: Option<&Provider>) -> Result<Answer> {
    let start = std::time::Instant::now();
    let mode = if provider.is_some() {
        "grounded-llm"
    } else {
        "extractive-baseline"
    };
    let decline = |reason| Answer {
        mode,
        status: "abstained",
        answer: None,
        reason: Some(reason),
        citations: vec![],
        conflicting_sources: vec![],
        latency_us: start.elapsed().as_micros(),
    };
    let (issuer, y, metric) = match slots(question, index) {
        Ok(v) => v,
        Err(r) => return Ok(decline(r)),
    };
    let facts = index.evidence(issuer, y, metric)?;
    let Some(first) = facts.first() else {
        return Ok(decline("no_current_evidence"));
    };
    if first.revision == 1 && words(question).iter().any(|w| w == "revised") {
        return Ok(decline("no_revised_filing"));
    }
    if facts.iter().any(|r| r.value != first.value) {
        let mut a = decline("conflicting_current_sources");
        a.conflicting_sources = facts;
        return Ok(a);
    }
    let selected = if let Some(p) = provider {
        match p.select(question, &facts)? {
            Some(i) => i,
            None => return Ok(decline("model_did_not_return_supported_evidence")),
        }
    } else {
        0
    };
    let source = facts[selected].clone();
    Ok(Answer {
        mode,
        status: "answered",
        answer: Some(source.value.clone()),
        reason: None,
        citations: vec![source],
        conflicting_sources: vec![],
        latency_us: start.elapsed().as_micros(),
    })
}
