use super::*;

#[test]
fn aggregate_members_require_their_block_prefix_to_publish_a_return_type() {
    let mut mismatches = Vec::new();
    for (case, before, after, clean_type) in [
        ("vector item", "[", "]", Type::vec(Type::int())),
        (
            "dictionary key",
            "{",
            ": \"value\"}",
            Type::dict(Type::int(), Type::string()),
        ),
        (
            "dictionary value",
            "{\"key\": ",
            "}",
            Type::dict(Type::string(), Type::int()),
        ),
        ("independent block tail", "", "", Type::int()),
    ] {
        for operator in ["/", "%"] {
            for divisor in [0, 1] {
                eprintln!("{case}, {operator} {divisor}");
                let source = format!(
                    "fn producer(x: Int)\n {before}begin\n x {operator} {divisor}\n 1\n end{after}\nend\n\
                     pub fn caller(x: Int) -> Bool\n producer(x)\nend\n"
                );
                let (fixture, diagnostics) = analyze(&source);
                let result = &fixture
                    .environment
                    .function("producer")
                    .unwrap()
                    .return_type;
                let ids = crate::tests::integer_divisor_recovery::diagnostic_ids(&diagnostics);
                let mut expected_ids = Vec::new();
                if divisor == 0 {
                    expected_ids.push(divisor_diagnostic_id(operator));
                }
                let expected = if divisor == 0 && !before.is_empty() {
                    expected_ids.push("type.private_inference_incomplete");
                    Type::Unknown
                } else {
                    expected_ids.push("type.mismatch");
                    clean_type.clone()
                };
                if (result, &ids) != (&expected, &expected_ids) {
                    mismatches.push(format!(
                        "{case}: expected ({expected:?}, {expected_ids:?}), got ({result:?}, {ids:?})\n{source}"
                    ));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
}
