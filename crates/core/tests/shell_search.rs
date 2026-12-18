mod support;

use sessions_chronicle_core::database::shell_search::{
    RESULT_LIMIT, ShellSearchFields, search_session_ids,
};
use support::TempDatabase;

#[test]
fn search_deduplicates_ranked_messages_and_excludes_subagents() {
    let database = TempDatabase::new();
    database.seed_session(
        "parent",
        100,
        false,
        &["needle appears once", "needle needle appears twice"],
    );
    database.seed_session("subagent", 200, true, &["needle appears here"]);
    database.seed_session("other", 300, false, &["unrelated text"]);

    let (connection, _interrupt) = database.search_connection();
    let results = search_session_ids(&connection, "needle").unwrap();

    assert_eq!(results, ["parent"]);
}

#[test]
fn search_orders_by_rank_then_recency_then_id() {
    let database = TempDatabase::new();
    database.seed_session("weak-match", 300, false, &["needle"]);
    database.seed_session("strong-match", 100, false, &["needle needle needle"]);
    database.seed_session("tie-newer-z", 200, false, &["same phrase"]);
    database.seed_session("tie-newer-a", 200, false, &["same phrase"]);
    database.seed_session("tie-older", 100, false, &["same phrase"]);

    let (connection, _interrupt) = database.search_connection();
    let results = search_session_ids(&connection, "needle OR same").unwrap();

    assert_eq!(
        results,
        [
            "strong-match",
            "weak-match",
            "tie-newer-a",
            "tie-newer-z",
            "tie-older"
        ]
    );
}

#[test]
fn initial_search_is_deduplicated_and_capped_at_twenty_top_level_ids() {
    let database = TempDatabase::new();
    for index in 0..=RESULT_LIMIT {
        database.seed_session(
            &format!("session-{index:02}"),
            index as i64,
            false,
            &["bounded needle"],
        );
    }

    let (connection, _interrupt) = database.search_connection();
    let results = search_session_ids(&connection, "needle").unwrap();

    assert_eq!(results.len(), RESULT_LIMIT);
    assert!(results.iter().all(|id| id.starts_with("session-")));
    assert_eq!(
        results
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        RESULT_LIMIT
    );
}

#[test]
fn metadata_excerpt_off_preserves_requested_order_duplicates_and_missing_slots() {
    let database = TempDatabase::new();
    database.seed_session("first", 100, false, &["first prompt"]);
    database.seed_session("second", 200, false, &["second prompt"]);

    let (connection, _interrupt) = database.search_connection();
    let ids = [
        "second".into(),
        "missing".into(),
        "second".into(),
        "first".into(),
    ];
    let metadata = connection.load_metadata(&ids, false, None).unwrap();

    assert_eq!(metadata.len(), ids.len());
    assert_eq!(
        metadata[0].as_ref().map(|row| row.id.as_str()),
        Some("second")
    );
    assert!(metadata[1].is_none());
    assert_eq!(
        metadata[2].as_ref().map(|row| row.id.as_str()),
        Some("second")
    );
    assert_eq!(
        metadata[3].as_ref().map(|row| row.id.as_str()),
        Some("first")
    );
}

#[test]
fn metadata_excerpt_off_does_not_require_messages_fts() {
    let database = TempDatabase::new();
    database.seed_session("session", 100, false, &["prompt"]);
    database.drop_messages_fts();

    let (connection, _interrupt) = database.search_connection();
    let metadata = connection
        .load_metadata(&["session".into()], false, None)
        .unwrap();

    assert_eq!(metadata.len(), 1);
    assert!(metadata[0].as_ref().unwrap().matched_snippet.is_none());
}

#[test]
fn metadata_excerpt_on_selects_the_best_matching_message_snippet() {
    let database = TempDatabase::new();
    database.seed_session(
        "session",
        100,
        false,
        &[
            "needle ordinary match",
            "needle needle needle strongest match",
        ],
    );

    let (connection, _interrupt) = database.search_connection();
    let metadata = connection
        .load_metadata(&["session".into()], true, Some("needle"))
        .unwrap();
    let snippet = metadata[0]
        .as_ref()
        .unwrap()
        .matched_snippet
        .as_deref()
        .unwrap();

    assert!(
        snippet.contains("strongest match"),
        "snippet was {snippet:?}"
    );
}

#[test]
fn metadata_excerpt_finds_a_late_match_after_literal_markers() {
    let database = TempDatabase::new();
    let content = format!("\u{2}{}pagination \u{3}ma\u{2}tch", "ébc ".repeat(25));
    database.seed_session("session", 100, false, &[&content]);

    let (connection, _interrupt) = database.search_connection();
    let metadata = connection
        .load_metadata(&["session".into()], true, Some("pagination"))
        .unwrap()
        .remove(0)
        .unwrap();
    let excerpt = metadata
        .render(
            metadata.last_updated,
            ShellSearchFields {
                project: false,
                assistant: false,
                date: false,
                excerpts: true,
            },
        )
        .description;

    let (before_match, _) = excerpt
        .split_once("pagination")
        .unwrap_or_else(|| panic!("matching term missing from {excerpt:?}"));
    assert!(before_match.chars().count() < 15, "excerpt was {excerpt:?}");
    assert!(
        excerpt.ends_with("pagination match"),
        "excerpt was {excerpt:?}"
    );
    assert!(!excerpt.contains(['\u{2}', '\u{3}']));
}

#[test]
fn metadata_excerpt_on_uses_transcript_order_for_equal_ranked_messages() {
    let database = TempDatabase::new();
    database.seed_session_with_indexed_messages(
        "session",
        100,
        false,
        &[(1, "needle alpha"), (0, "needle bravo")],
    );

    let (connection, _interrupt) = database.search_connection();
    let snippet = connection
        .load_metadata(&["session".into()], true, Some("needle"))
        .unwrap()[0]
        .as_ref()
        .unwrap()
        .matched_snippet
        .as_deref()
        .unwrap()
        .to_owned();

    assert!(snippet.contains("bravo"), "snippet was {snippet:?}");
}

#[test]
fn metadata_excludes_subagent_rows() {
    let database = TempDatabase::new();
    database.seed_session("parent", 100, false, &["parent prompt"]);
    database.seed_session("subagent", 200, true, &["subagent prompt"]);

    let (connection, _interrupt) = database.search_connection();
    let metadata = connection
        .load_metadata(&["parent".into(), "subagent".into()], false, None)
        .unwrap();

    assert!(metadata[0].is_some());
    assert!(metadata[1].is_none());
}

#[test]
fn metadata_rejects_malformed_timestamp_rows() {
    let database = TempDatabase::new();
    database.seed_session("session", i64::MAX, false, &["prompt"]);

    let (connection, _interrupt) = database.search_connection();
    assert!(
        connection
            .load_metadata(&["session".into()], false, None)
            .is_err()
    );
}

#[test]
fn metadata_excerpt_on_without_expression_falls_back_to_no_snippet() {
    let database = TempDatabase::new();
    database.seed_session("session", 100, false, &["needle prompt"]);

    let (connection, _interrupt) = database.search_connection();
    let metadata = connection
        .load_metadata(&["session".into()], true, None)
        .unwrap();

    assert_eq!(metadata[0].as_ref().unwrap().matched_snippet, None);
}
