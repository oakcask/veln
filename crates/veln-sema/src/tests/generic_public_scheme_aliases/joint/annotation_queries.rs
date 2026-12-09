use crate::semantic_model::Type;
use crate::types::effect_call_resolution::{
    EffectFunctionIndex, EffectFunctionResolver, EffectModuleValues,
};
use crate::types::effect_inference::{EffectsByFunction, FunctionEffectFact};
use crate::types::expression_effects::{ExprEffectContext, collect_expr_effects};
use crate::types::{
    CheckedEffectArgumentTypes, EffectArgumentDeclarations, PrivateBindings, TypeEnvironment,
    infer_checked_effect_argument_type,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use veln_ast::{BodyLineKind, ExprKind, lower_surface_ast};
use veln_source::SourceFile;

// Check query acceptance itself, without using body diagnostics as evidence.
// The monomorphic control also ensures annotation facts exist when there are
// no ordinary generic declarations and hence no explicit instances to index.
#[test]
fn joint_annotation_acceptance_reaches_private_and_expression_effect_queries() {
    for joint in [false, true] {
        for (annotation, initializer, accepted) in [
            ("Int::Bogus", "0", false),
            ("Vec<Int::Bogus>", "[0]", false),
            ("Vec<UInt8>", "[]", false),
            ("Int", "0", true),
            ("Vec<Int>", "[0]", true),
            ("Option<Int>::Some", "Some(0)", true),
        ] {
            let source = format!(
                "fn consume{}(value: Int) -> () effects [net]\n ()\nend\n\
                 fn argument() -> () effects [fs]\n ()\nend\n\
                 fn wrapper() -> ()\n consume{}(begin\n argument()\n let _: {annotation} = {initializer}\n 0\n end)\nend\n",
                if joint { "<T, effect E>" } else { "" },
                if joint { "<Int>" } else { "" },
            );
            let parsed = veln_syntax::parse(&SourceFile::new("main.veln", &source));
            assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
            let module = lower_surface_ast(&parsed.tree);
            let environment = TypeEnvironment::from_module(&module);
            let mut inferred_effects = environment.function("wrapper").unwrap().effects.clone();
            inferred_effects.sort();
            assert_eq!(
                inferred_effects,
                if accepted {
                    vec!["fs", "net"]
                } else {
                    vec!["fs"]
                },
                "{source}"
            );
            let functions = environment
                .published_functions()
                .cloned()
                .collect::<Vec<_>>();
            let index = EffectFunctionIndex::new(&functions);
            let explicit = Arc::new(crate::call_resolution::generic::ExplicitCallTypes::new(
                &module,
                &functions,
                &environment,
            ));
            let argument_types = std::cell::OnceCell::new();
            let effects: EffectsByFunction = functions
                .iter()
                .map(|function| {
                    (
                        (
                            function.package_name.clone(),
                            function.module_name.clone(),
                            function.name.clone(),
                        ),
                        FunctionEffectFact {
                            effects: function.effects.clone(),
                            visibility: function.visibility,
                        },
                    )
                })
                .collect();
            let values = EffectModuleValues::new(&module, &environment);
            let bindings = PrivateBindings::without_builtin(vec![]);
            let access = BTreeMap::new();
            let effect_access = BTreeMap::new();
            let context = ExprEffectContext {
                in_defer: false,
                retry_generic_arguments: true,
                incomplete_argument: None,
                uses: &environment.uses,
                current_module: None,
                current_package: None,
                bindings: &bindings,
                adts: &environment.adts,
                value_environment: &values,
                functions: &functions,
                function_lookup: &index,
                explicit_calls: &explicit,
                argument_types: &argument_types,
                effects_by_function: &effects,
                companion_access_targets: &access,
                companion_effect_access_targets: &effect_access,
                user_effects: &[],
                handlers: &[],
            };
            let wrapper = module
                .functions
                .iter()
                .find(|function| function.name.as_deref() == Some("wrapper"))
                .unwrap();
            let BodyLineKind::Expr { expr } = &wrapper.body[0].kind else {
                panic!()
            };
            let ExprKind::Call { args, .. } = &expr.kind else {
                panic!()
            };
            let queried = infer_checked_effect_argument_type(
                &args[0],
                &Type::int(),
                None,
                None,
                &environment.uses,
                &bindings,
                argument_types
                    .get_or_init(|| CheckedEffectArgumentTypes::new(&functions, &explicit)),
                &environment.adts,
                true,
                EffectArgumentDeclarations {
                    in_defer: false,
                    value_environment: &values,
                    functions: EffectFunctionResolver::new(&context),
                    effects: &[],
                    handlers: &[],
                    companion_access_targets: &effect_access,
                },
            )
            .unwrap();
            assert_eq!(queried.ty, Type::int(), "{source}");
            assert_eq!(queried.accepted, accepted, "{source}");
            let mut invocation_effects = Vec::new();
            collect_expr_effects(expr, None, &context, &mut invocation_effects);
            // Argument block statements are visited by the lexical collector;
            // the expression collector must publish only the admitted invocation.
            assert_eq!(
                invocation_effects,
                if accepted { vec!["net"] } else { vec![] },
                "{source}"
            );
        }
    }
}
