use super::*;

const FIRST: &str = "begin # first scope\nfirst\nend";
const SECOND: &str = "begin # second scope\nsecond\nend";

#[test]
fn lossless_begin_nodes_follow_source_order_through_expression_containers() {
    for expression in [
        format!("callee({FIRST}, {SECOND})"),
        format!("{FIRST}({SECOND})"),
        format!("[{FIRST}, {SECOND}]"),
        format!("{{ one: {FIRST}, two: {SECOND} }}"),
        format!("{{{FIRST}: {SECOND}}}"),
        format!("{FIRST} + {SECOND}"),
        format!("not {FIRST}"),
        format!("{FIRST}?"),
        format!("{FIRST}.field"),
        format!("{FIRST}<Int>()"),
        format!("decode Packet from {FIRST} at {SECOND}"),
        format!("validate Packet from {FIRST} at {SECOND}"),
        format!("encode Packet from {FIRST}"),
        format!("perform Probe::value({FIRST}, {SECOND})"),
        format!("match {FIRST}\nSome(value) => {SECOND}\nNone => ()\nend"),
        format!("if {FIRST}\n{SECOND}\nelse if false\n()\nelse\n()\nend"),
        format!("handle {FIRST} with probe({SECOND})"),
    ] {
        let expected = if expression.contains(SECOND) {
            vec![FIRST, SECOND]
        } else {
            vec![FIRST]
        };
        assert_lossless_begin_nodes(&expression, &expected);
    }
}

#[test]
fn lossless_begin_nodes_keep_nested_cleanup_hierarchy() {
    let outer = format!("begin\nlet inner = {FIRST}\ndefer {SECOND}\ninner\nend");
    let expression = format!("consume({outer})");
    let parsed = assert_lossless_begin_nodes(&expression, &[&outer, FIRST, SECOND]);
    let line = parsed
        .tree
        .descendant_nodes()
        .find(|node| node.kind == SyntaxNodeKind::ExprLine)
        .expect("outer expression line");
    let direct_begins = line
        .children
        .iter()
        .filter_map(|child| match child {
            SyntaxElement::Node(node) if node.kind == SyntaxNodeKind::BeginExpr => Some(node),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(direct_begins.len(), 1, "nested begins must not be siblings");
    assert_eq!(
        direct_begins[0]
            .descendant_nodes()
            .filter(|node| node.kind == SyntaxNodeKind::BeginExpr)
            .count(),
        2
    );
}

#[test]
fn lossless_begin_search_keeps_handled_defer_bodies_as_tokens() {
    let hidden = "begin # deferred scope\nhidden\nend";
    let expression = format!(
        "handle\nlet value = {FIRST}\ndefer\n{hidden}\nend\n{SECOND}\nwith\nprobe(begin\ncontext\nend)\nend"
    );
    let parsed = assert_lossless_begin_nodes(&expression, &[FIRST, SECOND, "begin\ncontext\nend"]);
    // Handled blocks expose ordinary expression regions, but do not build
    // dedicated defer nodes. The skipped region must still be token-lossless.
    assert!(
        !parsed
            .tree
            .descendant_nodes()
            .any(|node| { node.kind == SyntaxNodeKind::DeferStatement })
    );
}

fn assert_lossless_begin_nodes(expression: &str, expected: &[&str]) -> ParseOutput {
    let text = format!("fn example()\n{expression}\nend\n");
    let source = SourceFile::new("begins.veln", text.clone());
    let parsed = parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{text}\n{:#?}",
        parsed.diagnostics
    );
    let begins = parsed
        .tree
        .descendant_nodes()
        .filter(|node| node.kind == SyntaxNodeKind::BeginExpr)
        .map(|node| &text[node.range.start..node.range.end])
        .collect::<Vec<_>>();
    assert_eq!(begins, expected, "{text}");
    assert_eq!(
        parsed.tree.lossless_tokens().cloned().collect::<Vec<_>>(),
        lex(&source).tokens,
        "{text}"
    );
    parsed
}
