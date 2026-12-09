use super::*;
use veln_ast::BodyLineKind;

// Numeric shape discovery must use the same rigid recursive-group admission as
// body checking, before a prefix can supply completion to the operand's tail.
#[test]
fn recursive_prefix_rejection_cannot_complete_numeric_operand_locals() {
    for reference in ["recursive", "published", "local", "transparent"] {
        for reversed in [false, true] {
            for accepted in [false, true] {
                let call = if accepted {
                    format!("{reference}<T>(values)")
                } else {
                    format!("{reference}<Float>(xs)")
                };
                let block = format!(
                    "(begin\n let xs = []\n {call}\n let fixed: Vec<Int> = xs\n head(xs)\n end)"
                );
                let expression = if reversed {
                    format!("noisy(argument()) + {block}")
                } else {
                    format!("{block} + noisy(argument())")
                };
                let source = format!(
                    "fn head<A>(xs: Vec<A>) -> A\n head<A>(xs)\nend\n\
                     fn noisy<A>(x: A) -> A effects [random]\n x\nend\n\
                     fn argument() -> Int effects [fs]\n 1\nend\n\
                     pub fn published = recursive\nfn recursive<T, effect E>(values: Vec<T>) -> ()\n\
                     let local = published\n let transparent = ((local))\n\
                     let value = {expression}\n ()\nend\n\
                     pub fn caller() -> () effects [fs, random]\n recursive<Int>([1])\nend\n"
                );
                let (module, diagnostics) = analyze(&source);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(!accepted),
                    "{source}\n{diagnostics:#?}"
                );
                if !accepted {
                    assert_eq!(diagnostics[0].id, "type.polymorphic_recursion");
                    let span = diagnostics[0].span.as_ref().unwrap();
                    let call_start = source.find(&format!("{reference}<Float>")).unwrap();
                    assert!(
                        span.start.offset >= call_start
                            && span.end.offset <= call_start + format!("{reference}<Float>").len()
                    );
                    assert!(source[span.start.offset..span.end.offset].contains("Float"));
                }
                let checked = facts(&module, "recursive");
                assert!(checked.row_calls.is_empty(), "{source}");
                assert!(checked.generic_values.is_empty(), "{source}");
                assert_eq!(
                    checked
                        .generic
                        .values()
                        .filter(|i| i.target_name == "recursive")
                        .count(),
                    usize::from(accepted),
                    "{source}"
                );
                let head = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "head")
                    .unwrap();
                assert_eq!(
                    head.params.as_slice(),
                    &[Type::vec(Type::int())],
                    "{source}"
                );
                assert_eq!(head.result, Type::int(), "{source}");
                let noisy = checked
                    .generic
                    .values()
                    .find(|i| i.target_name == "noisy")
                    .unwrap();
                assert_eq!(noisy.params.as_slice(), &[Type::int()], "{source}");
                assert_eq!(noisy.result, Type::int(), "{source}");
                let mut effects = TypeEnvironment::from_module(&module)
                    .function("recursive")
                    .unwrap()
                    .effects
                    .clone();
                effects.sort();
                assert_eq!(effects, ["fs", "random"], "{source}");
                let caller = facts(&module, "caller");
                let later = caller.generic.values().next().unwrap();
                assert_eq!(later.target_name, "recursive");
                assert_eq!(later.params.as_slice(), &[Type::vec(Type::int())]);
                if accepted {
                    assert!(lower_checked_surface_module(&module).diagnostics.is_empty());
                }
            }
        }
    }
}

#[test]
fn recursive_numeric_snapshots_agree_with_cold_and_reused_shape_queries() {
    let source = "fn head<A>(xs: Vec<A>) -> A\n head<A>(xs)\nend\n\
        pub fn published = recursive\nfn recursive<T, effect E>(values: Vec<T>) -> ()\n\
        let value = begin\n let local = ((published))\n let xs = []\n\
        local<Float>(xs)\n let fixed: Vec<Int> = xs\n head(xs)\n end\n ()\nend\n";
    // The Unit result is not independently Float-shaped evidence. Only an
    // incorrectly admitted argument could complete xs before the Int annotation.
    let (module, diagnostics) = analyze(&source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(diagnostics[0].id, "type.polymorphic_recursion");
    let function = module
        .functions
        .iter()
        .find(|f| f.name.as_deref() == Some("recursive"))
        .unwrap();
    let BodyLineKind::Let { expr, .. } = &function.body[0].kind else {
        panic!()
    };
    let environment = TypeEnvironment::from_module(&module);
    let parameters = crate::types::TypeParameterIdentityContext::for_function(function);
    let mut cache = None;
    for cached in [false, true, true, false, true] {
        let snapshot = crate::types::PrivateBindings::for_numeric_shape(
            function,
            vec![],
            vec![],
            &mut Default::default(),
        );
        assert_eq!(
            environment.numeric_operand_shape(
                expr,
                function,
                &parameters,
                snapshot,
                false,
                cached.then_some(&mut cache),
            ),
            Type::int(),
        );
    }
}
