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
            assert_annotation_queries(joint, annotation, initializer, accepted, false);
        }
    }
}

#[test]
fn nominal_annotation_queries_agree_on_admission_and_invocation_effects() {
    for joint in [false, true] {
        assert_annotation_queries(joint, "fn() -> Int effects [Ask]", "ask", true, true);
        for (label, accepted) in [
            ("Ask", true),
            ("ghost::Absent", false),
            ("...Unbound", false),
            ("selected::Hidden", false),
            ("selected::Visible", true),
        ] {
            assert_annotation_queries(
                joint,
                &format!("fn() -> Int effects [{label}]"),
                "pure",
                accepted,
                true,
            );
        }
    }
}

fn assert_annotation_queries(
    joint: bool,
    annotation: &str,
    initializer: &str,
    accepted: bool,
    nominal: bool,
) {
    let (source, module) = annotation_query_fixture(joint, annotation, initializer, nominal);
    let environment = TypeEnvironment::from_module(&module);
    assert_inferred_annotation_effects(&environment, accepted, &source);
    let functions = environment
        .exportable_function_declarations()
        .cloned()
        .collect::<Vec<_>>();
    let index = EffectFunctionIndex::new(&functions);
    let explicit = Arc::new(crate::call_resolution::generic::ExplicitCallTypes::new(
        &module,
        &functions,
        &environment,
    ));
    let argument_types = std::cell::OnceCell::new();
    let effects = function_effect_facts(&functions);
    let values = EffectModuleValues::new(&module, &environment);
    let bindings = PrivateBindings::without_builtin(vec![]);
    let access = BTreeMap::new();
    let effect_access = BTreeMap::new();
    let context = ExprEffectContext {
        in_defer: false,
        http2_argument_calls: None,
        retry_generic_arguments: true,
        incomplete_argument: None,
        uses: &environment.uses,
        current_module: nominal.then_some("main"),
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
        user_effects: &environment.effects,
        handlers: &[],
    };
    assert_expression_annotation_queries(&module, &context, accepted, &source);
}

fn annotation_query_fixture(
    joint: bool,
    annotation: &str,
    initializer: &str,
    nominal: bool,
) -> (String, veln_ast::SurfaceModule) {
    let source = format!(
        "fn consume{}(value: Int) -> () effects [net]\n ()\nend\n\
                 fn argument() -> () effects [fs]\n ()\nend\n\
                 fn wrapper() -> ()\n consume{}(begin\n argument()\n let _: {annotation} = {initializer}\n 0\n end)\nend\n",
        if joint { "<T, effect E>" } else { "" },
        if joint { "<Int>" } else { "" },
    );
    let source = if nominal {
        format!(
            "use api as selected\nfn pure() -> Int\n 1\nend\neffect Ask\n value() -> Int\nend\neffect Other\n value() -> Int\nend\nfn ask() -> Int effects [Ask]\n 1\nend\n{source}"
        )
    } else {
        source
    };
    let source_file = SourceFile::new("main.veln", &source);
    let parsed = veln_syntax::parse(&source_file);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let mut module = if nominal {
        veln_ast::lower_surface_ast_with_module_identity(
            &parsed.tree,
            "main".into(),
            source_file.span(veln_source::TextRange::at(0)),
        )
    } else {
        lower_surface_ast(&parsed.tree)
    };
    if annotation.contains("selected::") {
        // Resolve the same written qualifier in the owner that checks the
        // local annotation, independently of initializer assignability.
        let imported = SourceFile::new(
            "api.veln",
            "effect Hidden\n value() -> Int\nend\npub effect Visible\n value() -> Int\nend\n",
        );
        let parsed = veln_syntax::parse(&imported);
        let api = veln_ast::lower_surface_ast_with_module_identity(
            &parsed.tree,
            "api".into(),
            imported.span(veln_source::TextRange::at(0)),
        );
        module.effects.extend(api.effects);
    }
    (source, module)
}

fn assert_expression_annotation_queries(
    module: &veln_ast::SurfaceModule,
    context: &ExprEffectContext<'_>,
    accepted: bool,
    source: &str,
) {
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
    assert_private_annotation_query(&args[0], context, accepted, source);
    let mut invocation_effects = Vec::new();
    collect_expr_effects(expr, None, context, &mut invocation_effects);
    // Argument block statements are visited by the lexical collector;
    // the expression collector must publish only the admitted invocation.
    assert_eq!(
        invocation_effects,
        if accepted { vec!["net"] } else { vec![] },
        "{source}"
    );
}

fn assert_private_annotation_query(
    argument: &veln_ast::Expr,
    context: &ExprEffectContext<'_>,
    accepted: bool,
    source: &str,
) {
    let queried = infer_checked_effect_argument_type(
        argument,
        &Type::int(),
        context.current_module,
        context.current_package,
        context.uses,
        context.bindings,
        context.argument_types.get_or_init(|| {
            CheckedEffectArgumentTypes::new(
                context
                    .functions
                    .iter()
                    .map(crate::types::FunctionPublication::from),
                context.explicit_calls,
            )
        }),
        context.adts,
        true,
        EffectArgumentDeclarations {
            in_defer: false,
            in_http2_join_arguments: false,
            value_environment: context.value_environment,
            functions: EffectFunctionResolver::new(context),
            effects: context.user_effects,
            handlers: &[],
            companion_access_targets: context.companion_effect_access_targets,
        },
    )
    .unwrap();
    assert_eq!(queried.ty, Type::int(), "{source}");
    assert_eq!(queried.accepted, accepted, "{source}");
}

fn assert_inferred_annotation_effects(environment: &TypeEnvironment, accepted: bool, source: &str) {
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
}

fn function_effect_facts(functions: &[crate::types::FunctionSignature]) -> EffectsByFunction {
    functions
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
        .collect()
}
