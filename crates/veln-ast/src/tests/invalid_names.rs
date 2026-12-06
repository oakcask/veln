use super::*;

#[test]
fn invalid_names_visit_nested_containers_and_conditional_branches_in_order() {
    let source = concat!(
        "fn example()\n",
        "  {list: [refs::List, -refs::Negated?, refs::Record.field], ",
        "dict: {refs::Key: refs::Value}, sum: refs::Left + refs::Right}\n",
        "  decode Packet from refs::Input at refs::DecodeBase\n",
        "  encode Packet from refs::Encoded\n",
        "  validate Packet from refs::Validated at refs::ValidateBase\n",
        "  perform Ask::value(refs::Argument)\n",
        "  handle refs::Handled with handler(refs::HandlerArg)\n",
        "  if refs::Condition\n",
        "    refs::Then\n",
        "  else if refs::NextCondition\n",
        "    refs::NextBranch\n",
        "  else\n",
        "    refs::Fallback\n",
        "  end\n",
        "  if refs::UnitCondition\n",
        "    refs::UnitBranch\n",
        "  end\n",
        "end\n",
    );
    let module = lower_source(source);
    let expected = [
        "List",
        "Negated",
        "Record",
        "Key",
        "Value",
        "Left",
        "Right",
        "Input",
        "DecodeBase",
        "Encoded",
        "Validated",
        "ValidateBase",
        "Argument",
        "Handled",
        "HandlerArg",
        "Condition",
        "Then",
        "NextCondition",
        "NextBranch",
        "Fallback",
        "UnitCondition",
        "UnitBranch",
    ];
    let actual = module
        .invalid_names
        .iter()
        .map(|name| {
            assert_eq!(name.class, NameClass::ValueBinding);
            assert_eq!(name.occurrence, NameOccurrence::PathSegment);
            assert_eq!(name.segment_index, Some(1));
            name.name.as_str()
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    assert_name_provenance(source, &module);
}

#[test]
fn invalid_names_keep_body_metadata_and_match_patterns_interleaved() {
    let source = concat!(
        "fn example()\n",
        "  if true\n",
        "    let BranchLocal: refs::branch_type = refs::BranchValue\n",
        "    begin\n",
        "      let InnerLocal: refs::inner_type = refs::InnerValue\n",
        "      defer\n",
        "        let DeferredLocal: refs::deferred_type = refs::DeferredValue\n",
        "        _ satisfy Candidate => refs::OpaquePredicate\n",
        "      end\n",
        "      ()\n",
        "    end\n",
        "  end\n",
        "  handle\n",
        "    let HandledLocal: refs::handled_type = refs::HandledValue\n",
        "    ()\n",
        "  with\n",
        "    handler(refs::HandlerArg)\n",
        "  end\n",
        "  match refs::Scrutinee\n",
        "    refs::kind::bad(Payload) => refs::FirstArm\n",
        "    Other => refs::SecondArm\n",
        "  end\n",
        "end\n",
    );
    let module = lower_source(source);
    use NameClass::{Constructor, Type, ValueBinding};
    use NameOccurrence::{Binding, PathSegment, PatternHead};
    let actual = module
        .invalid_names
        .iter()
        .map(|name| {
            (
                name.name.as_str(),
                name.class,
                name.occurrence,
                name.segment_index,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            ("BranchLocal", ValueBinding, PatternHead, None),
            ("branch_type", Type, PathSegment, Some(1)),
            ("BranchValue", ValueBinding, PathSegment, Some(1)),
            ("InnerLocal", ValueBinding, PatternHead, None),
            ("inner_type", Type, PathSegment, Some(1)),
            ("InnerValue", ValueBinding, PathSegment, Some(1)),
            ("DeferredLocal", ValueBinding, PatternHead, None),
            ("deferred_type", Type, PathSegment, Some(1)),
            ("DeferredValue", ValueBinding, PathSegment, Some(1)),
            ("Candidate", ValueBinding, Binding, None),
            ("HandledLocal", ValueBinding, PatternHead, None),
            ("handled_type", Type, PathSegment, Some(1)),
            ("HandledValue", ValueBinding, PathSegment, Some(1)),
            ("HandlerArg", ValueBinding, PathSegment, Some(1)),
            ("Scrutinee", ValueBinding, PathSegment, Some(1)),
            ("kind", Type, PathSegment, Some(1)),
            ("bad", Constructor, PathSegment, Some(2)),
            ("Payload", ValueBinding, PatternHead, None),
            ("FirstArm", ValueBinding, PathSegment, Some(1)),
            ("Other", ValueBinding, PatternHead, None),
            ("SecondArm", ValueBinding, PathSegment, Some(1)),
        ]
    );
    assert_name_provenance(source, &module);
}

#[test]
fn invalid_names_distinguish_direct_callees_from_wrapped_callees_and_values() {
    let source = concat!(
        "fn example()\n",
        "  refs::Called(refs::Argument)\n",
        "  refs::kind::bad(refs::Payload)\n",
        "  refs::Wrapped<Int>(refs::GenericArgument)\n",
        "  refs::Record.field(refs::FieldArgument)\n",
        "end\n",
        "let outside: Int = refs::Outside\n",
    );
    let module = lower_source(source);
    use NameClass::{Constructor, Function, Type, ValueBinding};
    let actual = module
        .invalid_names
        .iter()
        .map(|name| {
            assert_eq!(name.occurrence, NameOccurrence::PathSegment);
            (name.name.as_str(), name.class, name.segment_index)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            ("Called", Function, Some(1)),
            ("Argument", ValueBinding, Some(1)),
            ("kind", Type, Some(1)),
            ("bad", Constructor, Some(2)),
            ("Payload", ValueBinding, Some(1)),
            ("Wrapped", ValueBinding, Some(1)),
            ("GenericArgument", ValueBinding, Some(1)),
            ("Record", ValueBinding, Some(1)),
            ("FieldArgument", ValueBinding, Some(1)),
            ("Outside", ValueBinding, Some(1)),
        ]
    );
    assert_name_provenance(source, &module);
}

fn assert_name_provenance(source: &str, module: &SurfaceModule) {
    let function = &module.functions[0];
    for name in &module.invalid_names {
        assert_eq!(
            &source[name.span.start.offset..name.span.end.offset],
            name.name,
        );
        let enclosing =
            (name.span.start.offset < function.span.end.offset).then_some(function.span.clone());
        assert_eq!(name.enclosing_function_span, enclosing, "{}", name.name);
    }
}
