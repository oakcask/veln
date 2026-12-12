use super::producer_regressions::assert_producer_admission;
use super::*;

#[test]
fn joint_producers_keep_operator_only_numeric_widening() {
    for statement in [
        "let value = 1 + 1.0",
        "let value = 1.0 + 1",
        "let value: Float = 1 + 1",
        "let value: Float = -1",
        "let value = 1 < 1.0",
        "let value = 1.0 >= 1",
        "let value: Float = 1 - 1",
        "let value: Float = 1 * 1",
        "let value: Float = 1 / 1",
        "let value = 1.0 + 1.0",
        "let value = 1 + 1",
    ] {
        assert_producer_admission(statement, "()", None);
    }
}

#[test]
fn joint_producers_do_not_widen_ordinary_float_assignments() {
    for statement in [
        "let value: Float = 1",
        "let value: Vec<Float> = [1]",
        "let value: {x: Float} = {x: 1}",
    ] {
        assert_producer_admission(statement, "()", Some("type.mismatch"));
    }
    // Neither a call parameter nor a return annotation inherits operator-only
    // widening. The accepted operator control is checked independently above.
    for (body, ret) in [("take(1)", "()"), ("1", "Float")] {
        let (_, diagnostics) = analyze(&format!(
            "fn take(x: Float) -> ()\n ()\nend\nfn wrapper() -> {ret}\n {body}\nend\n"
        ));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(diagnostics[0].id, "type.mismatch");
    }
}

#[test]
fn joint_producers_keep_refined_and_inline_result_propagation() {
    for statement in [
        "let r: Result<Int, String> = Ok(1)\n let value = r?",
        "let r: Result<Int, String>::Ok = Ok(1)\n let value = r?",
        "let r: Result<Int, String>::Err = Err(\"bad\")\n let value = r?",
        "let r: Result<Int, String>::Ok | Result<Int, String>::Err = Ok(1)\n let value = r?",
        "let value: Int = Ok(1)?",
        "let value = Ok(1)?",
        "let r: Result<Int, String>::Ok = Ok(1)\n let value = match r\n Ok(x) => r?\n end",
    ] {
        assert_producer_admission(statement, "Result<(), String>", None);
    }
    // Propagation through a non-Result enclosing return remains implemented.
    assert_producer_admission(
        "let r: Result<Int, String>::Ok = Ok(1)\n let value = r?",
        "()",
        None,
    );
}

#[test]
fn joint_propagation_keeps_refined_success_payload_and_nominal_identity() {
    for callee in ["consume", "sink", "local"] {
        for operand in ["r?", "Ok(Ready)?"] {
            let setup = if callee == "local" {
                "let local = sink"
            } else {
                ""
            };
            let source = format!(
                "pub type State\n pub Ready\n pub Closed\nend\n\
                 fn consume<T, effect E>(value: T) -> T effects [net]\n value\nend\n\
                 pub fn sink = consume\n\
                 fn wrapper() -> Result<State::Ready, String>\n {setup}\n\
                 let r: Result<State::Ready, String>::Ok = Ok(Ready)\n\
                 Ok({callee}<State::Ready>({operand}))\nend\n\
                 pub fn caller() -> Result<State::Ready, String>\n wrapper()\nend\n"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
            assert_eq!(diagnostics[0].id, "effect.missing_public");
            super::argument_admission::assert_effects(&module, &["net"], &source);
            let checked = facts(&module, "wrapper");
            let instance = checked.generic.values().next().unwrap();
            let Type::VariantRefinement {
                identity, variants, ..
            } = instance.result.as_type()
            else {
                panic!("unexpected success type: {:?}", instance.result)
            };
            assert_eq!(identity, "State");
            assert_eq!(variants.as_ref(), &["Ready".to_owned()]);
            assert_eq!(
                instance.params.as_slice(),
                std::slice::from_ref(&instance.result)
            );
        }
    }
}
