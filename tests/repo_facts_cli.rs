//! `klaar repo-facts` prints the same deterministic facts the library scan produces.

use std::process::Command;

#[test]
fn repo_facts_prints_stable_json_for_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/api.rs"), "pub fn charge() {}\n").unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "pub mod api;\n").unwrap();

    let run = || {
        Command::new(env!("CARGO_BIN_EXE_klaar"))
            .args(["repo-facts", "--path"])
            .arg(dir.path())
            .output()
            .unwrap()
    };
    let (a, b) = (run(), run());
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    assert_eq!(a.stdout, b.stdout, "output is deterministic");
    let facts: serde_json::Value = serde_json::from_slice(&a.stdout).unwrap();
    assert_eq!(facts["schema_version"], 1);
    assert_eq!(facts["files"].as_array().unwrap().len(), 2);
    assert_eq!(facts["dependencies"].as_array().unwrap().len(), 1);
}

#[test]
fn review_follows_declarations_and_mentions_and_preserves_plain_facts() {
    let dir = tempfile::tempdir().unwrap();
    for (path, body) in [
        ("start.rs", "pub fn launch_request() { allocate_slot(); }"),
        (
            "caller.rs",
            "fn invoke() { launch_request(); launch_request(); }",
        ),
        ("owner.rs", "pub fn allocate_slot() {}"),
        ("unrelated.rs", "fn allocate_slot_extra() {}"),
    ] {
        std::fs::write(dir.path().join(path), body).unwrap();
    }
    let scan = |args: &[&str], env: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_klaar"))
            .args(["repo-facts", "--path"])
            .arg(dir.path())
            .args(args)
            .env("KLAAR_REVIEW_TARGETS", env)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let mut ranked = scan(&["--review-target", "start.rs"], "[]");
    assert_eq!(ranked, scan(&[], r#"["start.rs"]"#));
    let hints = ranked
        .as_object_mut()
        .unwrap()
        .remove("review_suggestions")
        .unwrap();
    assert_eq!(
        hints["start.rs"],
        serde_json::json!(["caller.rs", "owner.rs"])
    );
    assert_eq!(ranked, scan(&[], "[]"));
}

#[test]
fn review_weights_rare_names_and_breaks_ties_by_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("seed.rs"),
        "pub fn frequent() {}\npub fn rare_name() {}\n",
    )
    .unwrap();
    for name in ["a.rs", "b.rs", "c.rs", "d.rs"] {
        std::fs::write(dir.path().join(name), "// frequent frequent frequent\n").unwrap();
    }
    std::fs::write(dir.path().join("z.rs"), "// rare_name\n").unwrap();
    let facts = klaar::repo::RepositoryFacts::scan_for_review(
        dir.path(),
        &["seed.rs".into(), "missing.rs".into()],
    )
    .unwrap();
    assert_eq!(
        facts.review_suggestions["seed.rs"],
        ["z.rs", "a.rs", "b.rs"]
    );
    assert!(!facts.review_suggestions.contains_key("missing.rs"));
}
