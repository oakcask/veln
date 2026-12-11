use super::*;

#[test]
fn surface_wire_preserves_local_effect_label_spans_before_text_normalization() {
    let source = SourceFile::new(
        "main.veln",
        "fn main() -> ()\n let cb: fn()->Int effects [ ghost :: Absent ] = pure\n defer\n let nested: fn()->Int effects [...Missing] = pure\n ()\n end\n ()\nend\n",
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let module = lower_surface_ast(&parsed.tree);
    let decoded = decode_surface_module(&encode_surface_module(&module)).unwrap();
    let body = &decoded.functions[0].body;
    let BodyLineKind::Let {
        annotation_structure,
        ..
    } = &body[0].kind
    else {
        panic!()
    };
    let (label, span) = &annotation_structure.effect_labels[0];
    assert_eq!(label, "ghost::Absent");
    assert_eq!(
        &source.text()[span.start.offset..span.end.offset],
        "ghost :: Absent"
    );
    let BodyLineKind::Defer { body, .. } = &body[1].kind else {
        panic!()
    };
    let BodyLineKind::Let {
        annotation_structure,
        ..
    } = &body[0].kind
    else {
        panic!()
    };
    let (label, span) = &annotation_structure.effect_labels[0];
    assert_eq!(label, "...Missing");
    assert_eq!(
        &source.text()[span.start.offset..span.end.offset],
        "...Missing"
    );
}

#[test]
fn surface_wire_preserves_explicit_type_argument_effect_entry_spans() {
    let source = "fn main() -> ()\n take<{ nested: Vec<fn() -> Int effects [api :: Label, ...R]> }, fn() -> () effects [fs]>(value)\nend\n";
    let module = lower_source(source);
    let encoded = encode_surface_module(&module);
    let decoded = decode_surface_module(&encoded).expect("effect entries should decode");
    assert_eq!(encode_surface_module(&decoded), encoded);
    let BodyLineKind::Expr { expr } = &decoded.functions[0].body[0].kind else {
        panic!()
    };
    let ExprKind::Call { callee, .. } = &expr.kind else {
        panic!()
    };
    let ExprKind::TypeApply {
        type_arg_effect_labels,
        type_arg_paths,
        ..
    } = &callee.kind
    else {
        panic!()
    };
    assert_eq!(type_arg_effect_labels.len(), 2);
    for (labels, expected) in type_arg_effect_labels.iter().zip([
        vec![("api::Label", "api :: Label"), ("...R", "...R")],
        vec![("fs", "fs")],
    ]) {
        assert_eq!(labels.len(), expected.len());
        for ((label, span), (canonical, written)) in labels.iter().zip(expected) {
            assert_eq!(label, canonical);
            assert_eq!(&source[span.start.offset..span.end.offset], written);
            assert_eq!(span.start.line, 2);
        }
    }
    // Effect labels remain separate from ordinary type name resolution.
    assert!(
        type_arg_paths
            .iter()
            .flatten()
            .all(|path| !matches!(path.segments.join("::").as_str(), "api::Label" | "fs" | "R"))
    );
}
