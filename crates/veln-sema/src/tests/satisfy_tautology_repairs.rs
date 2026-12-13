use super::*;

#[test]
fn marks_negated_satisfy_tautology_candidates_as_safe_repair() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn main(limit: Int) -> Int\n",
            "  let fallback = 1\n",
            "  _value satisfy candidate => not (candidate != candidate)\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].id, "hole.unfilled");
    let details = diagnostics[0].details.to_json();
    assert!(details.contains(concat!(
        "{\"candidate_id\":\"symbol-1\",\"name\":\"fallback\",",
        "\"type\":\"Int\",\"rank\":1,\"reason\":\"satisfy_tautology\",",
        "\"application_policy\":\"safe_repair_candidate\","
    )));
    assert!(details.contains(concat!(
        "{\"candidate_id\":\"symbol-2\",\"name\":\"limit\",",
        "\"type\":\"Int\",\"rank\":2,\"reason\":\"satisfy_tautology\",",
        "\"application_policy\":\"safe_repair_candidate\","
    )));
}

#[test]
fn marks_parenthesized_satisfy_tautology_candidates_as_safe_repair() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "fn main(limit: Int) -> Int\n",
            "  let fallback = 1\n",
            "  _value satisfy candidate => (candidate <= candidate)\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    let module = lower_surface_ast(&parsed.tree);

    let diagnostics = analyze_surface_module(&module);

    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].id, "hole.unfilled");
    let details = diagnostics[0].details.to_json();
    assert!(details.contains(concat!(
        "{\"candidate_id\":\"symbol-1\",\"name\":\"fallback\",",
        "\"type\":\"Int\",\"rank\":1,\"reason\":\"satisfy_tautology\",",
        "\"application_policy\":\"safe_repair_candidate\","
    )));
    assert!(details.contains(concat!(
        "{\"candidate_id\":\"symbol-2\",\"name\":\"limit\",",
        "\"type\":\"Int\",\"rank\":2,\"reason\":\"satisfy_tautology\",",
        "\"application_policy\":\"safe_repair_candidate\","
    )));
}

#[test]
fn tautologies_make_both_ranked_candidates_statically_safe() {
    let cases = [
        (
            "marks_field_access_satisfy_tautology_candidates_as_safe_repair",
            concat!(
                "fn main(limit: {count: Int}, fallback: {count: Int}) -> {count: Int}\n",
                "  _value satisfy candidate => candidate.count == candidate.count\n",
                "end\n",
            ),
            "{count: Int}",
        ),
        (
            "marks_negated_complementary_satisfy_conjunction_as_tautology_repair",
            concat!(
                "fn main(limit: {ready: Bool}, fallback: {ready: Bool}) -> {ready: Bool}\n",
                "  _value satisfy candidate => not (candidate.ready and limit.ready and not candidate.ready)\n",
                "end\n",
            ),
            "{ready: Bool}",
        ),
        (
            "marks_nested_negated_complementary_satisfy_conjunction_as_tautology_repair",
            concat!(
                "fn main(limit: {ready: Bool}, fallback: {ready: Bool}, extra: Bool) -> {ready: Bool}\n",
                "  _value satisfy candidate => not (candidate.ready and (extra and not candidate.ready))\n",
                "end\n",
            ),
            "{ready: Bool}",
        ),
        (
            "marks_same_shape_expression_satisfy_tautology_candidates_as_safe_repair",
            concat!(
                "fn main(limit: Int) -> Int\n",
                "  let fallback = 1\n",
                "  _value satisfy candidate => candidate + 1 == candidate + 1\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "ignores_false_disjuncts_in_satisfy_tautology_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate == candidate or false\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_true_satisfy_disjunct_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => true or candidate == fallback\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_negated_false_satisfy_disjunct_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => not false or candidate == fallback\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_tautological_satisfy_disjunct_as_safe_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate == candidate or candidate == fallback\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_complementary_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: {ready: Bool}, fallback: {ready: Bool}) -> {ready: Bool}\n",
                "  _value satisfy candidate => candidate.ready or not candidate.ready\n",
                "end\n",
            ),
            "{ready: Bool}",
        ),
        (
            "marks_boolean_literal_alias_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: {ready: Bool}, fallback: {ready: Bool}) -> {ready: Bool}\n",
                "  _value satisfy candidate => candidate.ready == true or not candidate.ready\n",
                "end\n",
            ),
            "{ready: Bool}",
        ),
        (
            "marks_complementary_comparison_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate == limit or candidate != limit\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_commuted_ordering_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate < limit or limit <= candidate\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_reversed_inclusive_ordering_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate <= limit or candidate > limit\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_order_trichotomy_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate < limit or candidate == limit or candidate > limit\n",
                "end\n",
            ),
            "Int",
        ),
        (
            "marks_inclusive_total_order_satisfy_disjuncts_as_tautological_repair",
            concat!(
                "fn main(limit: Int, fallback: Int) -> Int\n",
                "  _value satisfy candidate => candidate <= limit or limit <= candidate\n",
                "end\n",
            ),
            "Int",
        ),
    ];
    assert_source_cases(&cases, |input, expected_type| {
        let parsed = parse(&SourceFile::new("main.veln", input));
        let diagnostics = analyze_surface_module(&lower_surface_ast(&parsed.tree));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "hole.unfilled");
        let details = diagnostics[0].details.to_json();
        for (id, name, rank) in [("symbol-1", "fallback", 1), ("symbol-2", "limit", 2)] {
            let expected = format!(
                r#"{{"candidate_id":"{id}","name":"{name}","type":"{expected_type}","rank":{rank},"reason":"satisfy_tautology","application_policy":"safe_repair_candidate","#
            );
            assert!(
                details.contains(&expected),
                "expected {expected} in {details}"
            );
        }
        assert_eq!(
            details
                .matches("\"satisfy_status\":\"statically_satisfied\"")
                .count(),
            2,
            "{details}"
        );
    });
}
