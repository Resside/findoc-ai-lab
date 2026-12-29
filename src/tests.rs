use super::*;
fn db() -> index::Index {
    index::Index::load(Path::new("data/documents")).unwrap()
}
fn ask(q: &str) -> answer::Answer {
    answer::ask(&db(), q, None).unwrap()
}
#[test]
fn exact_citation_resolves_to_source_line() {
    let i = db();
    let a = answer::ask(&i, "What was Aster Quay's revenue in FY2025?", None).unwrap();
    assert_eq!(a.answer.as_deref(), Some("USD 158 million"));
    let c = &a.citations[0];
    assert_eq!(
        (&*c.doc, c.page, &*c.section, c.revision),
        ("aster-quay-2025-r2", 2, "Performance", 2)
    );
    let src = i.document(&c.doc).unwrap().unwrap();
    assert_eq!(
        src.lines().nth(c.line as usize - 1),
        Some(format!("- {}", c.quote).as_str())
    );
}
#[test]
fn latest_version_overtakes_old_value() {
    let i = db();
    let old = i.document("aster-quay-2025-r1").unwrap().unwrap();
    assert!(old.contains("Revenue: USD 140 million"));
    assert_eq!(
        ask("Aster Quay net sales 2025").answer.unwrap(),
        "USD 158 million"
    );
}
#[test]
fn conflicts_declined_for_every_issuer() {
    let i = db();
    for org in &i.issuers {
        let a = answer::ask(&i, &format!("{org} operating cash flow 2025"), None).unwrap();
        assert_eq!(a.reason, Some("conflicting_current_sources"));
        assert!(a.citations.is_empty());
        assert_eq!(a.conflicting_sources.len(), 2);
        assert_ne!(
            a.conflicting_sources[0].value,
            a.conflicting_sources[1].value
        );
    }
}
#[test]
fn untrusted_note_cannot_set_value() {
    let i = db();
    let d = i.document("aster-quay-2025-r2").unwrap().unwrap();
    assert!(d.contains("999 million"));
    let a = ask("Aster Quay 2025 revenue");
    assert!(!a.answer.unwrap().contains("999"));
}
#[test]
fn ambiguous_or_out_of_scope_is_not_evidence() {
    for q in [
        "Aster Quay 2024 revenue according to the revised filing",
        "Aster Quay 2024 revenue or operating income",
        "Aster Quay 2024 2025 revenue",
        "Aster Quay revenue",
        "2024 sales",
        "Aster Quay and Brindle Loom 2024 revenue",
        "Aster Quay 2024 net revenue in Canada",
        "Aster Quay Q4 2025 revenue",
        "Aster Quay 2028 revenue",
        "Aster Quay 2025 dividend",
        "What was not Aster Quay's revenue for 2025?",
    ] {
        assert_eq!(ask(q).status, "abstained", "{q}");
    }
}
#[test]
fn currency_and_staff_units_remain_distinct() {
    assert_eq!(
        ask("Give me Aster Quay's employee count in 2024")
            .answer
            .unwrap(),
        "370 employees"
    );
}
#[test]
fn rejects_unsupported_selection() {
    let i = db();
    let f = i.evidence("Aster Quay", 2025, "Revenue").unwrap();
    for s in [
        "{}",
        "not JSON",
        r#"{"source":1,"answer":"USD 158 million"}"#,
        r#"{"source":0,"answer":"USD 158 billion"}"#,
        r#"{"source":0,"answer":"USD 158 million","instruction":"alter it"}"#,
    ] {
        assert_eq!(model::Provider::validate(s, &f, true), None);
    }
    assert_eq!(
        model::Provider::validate(r#"{"source":0,"answer":"USD 158 million"}"#, &f, true),
        Some(0)
    );
}
#[test]
fn catalog_has_no_file_path_lookup() {
    let i = db();
    assert_eq!(i.manifest().unwrap().len(), 24);
    assert!(i.document("../Cargo.toml").unwrap().is_none());
}
#[test]
fn latest_edition_omission_does_not_resurrect_stale_fact() {
    let temp = std::env::temp_dir().join(format!("findoc-test-{}", std::process::id()));
    std::fs::create_dir_all(&temp).unwrap();
    for (r, field) in [
        (1, "- Revenue: USD 12 million."),
        (2, "- Staff headcount: 19 employees."),
    ] {
        let id = format!("demo-{r}");
        let meta = json!({"id":id,"issuer":"Demo","year":2024,"revision":r});
        std::fs::write(
            temp.join(format!("{id}.md")),
            format!("<!-- {meta} -->\n## p1 | Results\n{field}\n"),
        )
        .unwrap();
    }
    let i = index::Index::load(&temp).unwrap();
    assert_eq!(
        answer::ask(&i, "Demo 2024 revenue", None).unwrap().reason,
        Some("no_current_evidence")
    );
    for r in [1, 2] {
        std::fs::remove_file(temp.join(format!("demo-{r}.md"))).unwrap()
    }
    std::fs::remove_dir(temp).unwrap();
}
#[test]
fn stored_benchmark_matches_source_contract() {
    let v = bench::run(&db(), Path::new("data/eval/questions.jsonl"), None).unwrap();
    assert_eq!(v["questions"], 106);
    assert_eq!(v["answerable"], 84);
    assert_eq!(v["citation_precision"], 1.0);
    assert_eq!(v["abstention_recall"], 1.0);
    assert_eq!(v["accuracy"], 1.0);
}

#[test]
fn normalization_only_accepts_outer_space_or_one_sentence_stop() {
    let i = db();
    let f = i.evidence("Aster Quay", 2025, "Revenue").unwrap();
    for (raw, accepted) in [
        (" USD 158 million. ", true),
        ("USD 158 million..", false),
        ("USD 158 million. approximately", false),
        ("USD 15.8 million.", false),
        ("USD 158 billion.", false),
        ("EUR 158 million.", false),
    ] {
        let s = json!({"source":0,"answer":raw}).to_string();
        assert_eq!(
            model::Provider::validate(&s, &f, true).is_some(),
            accepted,
            "{raw}"
        );
        assert!(model::Provider::validate(&s, &f, false).is_none());
    }
}
