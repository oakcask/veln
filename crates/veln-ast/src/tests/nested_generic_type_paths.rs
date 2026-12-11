use super::*;

#[test]
fn nested_generic_call_lowering_preserves_path_arities_and_exact_application_spans() {
    // A qualified dependency type with packed closers used to acquire arity
    // zero, preventing an otherwise checked public alias from executing.
    for (annotation, expected) in [
        (
            "channel::Item<Vec<Int>>",
            vec![
                ("channel::Item", 1, "channel::Item<Vec<Int>>"),
                ("Vec", 1, "Vec<Int>"),
                ("Int", 0, "Int"),
            ],
        ),
        (
            "channel::Item<Option<Vec<Int>>>",
            vec![
                ("channel::Item", 1, "channel::Item<Option<Vec<Int>>>"),
                ("Option", 1, "Option<Vec<Int>>"),
                ("Vec", 1, "Vec<Int>"),
                ("Int", 0, "Int"),
            ],
        ),
        (
            "channel::Item<fn(Int, Int) -> Int>",
            vec![
                ("channel::Item", 1, "channel::Item<fn(Int, Int) -> Int>"),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
            ],
        ),
        (
            "channel::Item<{ a : Int, b : Int }>",
            vec![
                ("channel::Item", 1, "channel::Item<{ a : Int, b : Int }>"),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
            ],
        ),
        (
            "channel::Pair<fn(Int, Int) -> Int effects [stdio, fs], { a : Int, b : Int }>",
            vec![
                (
                    "channel::Pair",
                    2,
                    "channel::Pair<fn(Int, Int) -> Int effects [stdio, fs], { a : Int, b : Int }>",
                ),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
                ("Int", 0, "Int"),
            ],
        ),
        (
            "channel::Item<fn(channel::Pair<Int, String>, Int) -> Vec<Int>>",
            vec![
                (
                    "channel::Item",
                    1,
                    "channel::Item<fn(channel::Pair<Int, String>, Int) -> Vec<Int>>",
                ),
                ("channel::Pair", 2, "channel::Pair<Int, String>"),
                ("Int", 0, "Int"),
                ("String", 0, "String"),
                ("Int", 0, "Int"),
                ("Vec", 1, "Vec<Int>"),
                ("Int", 0, "Int"),
            ],
        ),
    ] {
        let source =
            format!("fn main() -> ()\n channel::exported<{annotation}>(keep, value)\nend\n");
        let module = lower_source(&source);
        let BodyLineKind::Expr { expr } = &module.functions[0].body[0].kind else {
            panic!("expected call statement")
        };
        let ExprKind::Call { callee, .. } = &expr.kind else {
            panic!("expected call")
        };
        let ExprKind::TypeApply { type_arg_paths, .. } = &callee.kind else {
            panic!("expected explicit instance")
        };
        let paths = &type_arg_paths[0];
        assert_eq!(paths.len(), expected.len(), "{annotation}");
        for (path, (name, arity, written)) in paths.iter().zip(expected) {
            assert_eq!(path.segments.join("::"), name);
            assert_eq!(path.type_argument_count, arity, "{name} in {annotation}");
            // An inner application's span must not absorb its parent's closer.
            assert_eq!(
                &source[path.application_span.start.offset..path.application_span.end.offset],
                written,
                "{name} in {annotation}"
            );
            assert_eq!(path.written, written);
        }
        let encoded = encode_surface_module(&module);
        let decoded = decode_surface_module(&encoded).unwrap();
        assert_eq!(encode_surface_module(&decoded), encoded);
    }
}
