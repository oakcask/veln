use super::*;

const FIRST: &str = "begin\nlet first: First = value\nfirst\nend";
const SECOND: &str = "begin\nlet second: Second = value\nsecond\nend";

#[test]
fn cleanup_type_references_reach_annotations_through_expression_containers() {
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
        format!("{FIRST}<Opaque>()"),
        format!("decode Packet from {FIRST} at {SECOND}"),
        format!("validate Packet from {FIRST} at {SECOND}"),
        format!("encode Packet from {FIRST}"),
        format!("perform Probe::value({FIRST}, {SECOND})"),
        format!("match {FIRST}\nOpaque::Value => {SECOND}\nend"),
        format!("if {FIRST}\n{SECOND}\nelse if {FIRST}\n{SECOND}\nelse\n{FIRST}\nend"),
        format!("if true\n{FIRST}\nend"),
        format!("handle {FIRST} with probe({SECOND})"),
    ] {
        let text = format!("fn example()\n{expression}\nend\n");
        assert_cleanup_annotation_locations(&text);
    }
}

#[test]
fn cleanup_type_references_keep_block_handler_and_deferred_annotations() {
    let text = format!(
        concat!(
            "fn example()\n",
            "handle\n",
            "let body: Body = {FIRST}\n",
            "defer\n",
            "let deferred: Deferred = {SECOND}\n",
            "defer begin\nlet nested: Nested = value\nnested\nend\n",
            "end\n",
            "if true\nlet branch: Branch = value\nbranch\n",
            "else if false\nlet alternate: Alternate = value\nalternate\n",
            "else\nlet fallback: Fallback = value\nfallback\nend\n",
            "with\n",
            "outer({FIRST}),\ninner({SECOND})\nend\nend\n",
            "handler probe() for Probe\n",
            "value() => begin\nlet clause: Clause = value\n",
            "defer\nlet cleanup: Cleanup = value\nend\nclause\nend\nend\n",
        ),
        FIRST = FIRST,
        SECOND = SECOND,
    );
    assert_cleanup_annotation_locations(&text);
}

fn assert_cleanup_annotation_locations(text: &str) {
    let source = SourceFile::new("main.veln", text);
    let parsed = parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{text}\n{:?}",
        parsed.diagnostics
    );
    let tokens = lex(&source).tokens;
    let index = collect_type_reference_locations(&source, &tokens);
    let mut actual = Vec::new();
    for (name, locations) in &index {
        for (token_index, span) in locations {
            assert_eq!(
                tokens[*token_index].range,
                TextRange::new(span.start.offset, span.end.offset)
            );
            assert_eq!(&text[span.start.offset..span.end.offset], name);
            actual.push((span.start.offset, name.as_str()));
        }
    }
    actual.sort_unstable();
    let expected = text
        .match_indices(": ")
        .map(|(offset, _)| {
            let start = offset + 2;
            let end = text[start..]
                .find(|ch: char| !ch.is_ascii_alphabetic())
                .map_or(text.len(), |length| start + length);
            (start, &text[start..end])
        })
        // Record fields are expression labels, not annotations.
        .filter(|(_, name)| {
            name.chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_uppercase())
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "{text}");
    for locations in index.values() {
        assert!(
            locations
                .windows(2)
                .all(|pair| pair[0].1.start.offset < pair[1].1.start.offset)
        );
    }
}
