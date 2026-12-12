use super::*;

#[test]
fn dict_lookup_retains_nested_payload_types_for_match_bindings() {
    let source = SourceFile::new(
        "main.veln",
        concat!(
            "pub fn main(aliases: Dict<String, Result<String, Option<Int>>>) -> String\n",
            " match dict_get(aliases, \"primary\")\n",
            "  Some(result) => match result\n",
            "   Ok(value) => value\n",
            "   Err(maybe_code) => match maybe_code\n",
            "    Some(code) => int_to_string(code)\n",
            "    None => \"empty\"\n",
            "   end\n",
            "  end\n",
            "  None => \"missing\"\n",
            " end\n",
            "end\n",
        ),
    );
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let expected = CoreType::option(CoreType::result(
        CoreType::string(),
        CoreType::option(CoreType::int()),
    ));
    let core = lowered.core.unwrap();
    let CoreStmtKind::Return { expr } = &core.functions[0].body[0].kind else {
        panic!()
    };
    let CoreExprKind::Match { scrutinee, .. } = &expr.kind else {
        panic!()
    };
    assert_eq!(scrutinee.ty, expected);
    let ir = lowered.ir.unwrap();
    let IrStmtKind::Return { value } = &ir.functions[0].body[0].kind else {
        panic!()
    };
    let IrExprKind::Match { scrutinee, .. } = &value.kind else {
        panic!()
    };
    assert_eq!(scrutinee.ty, expected);
}
