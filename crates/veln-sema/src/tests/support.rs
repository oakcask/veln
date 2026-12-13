pub(super) use crate::*;
pub(super) use veln_ast::{SurfaceModule, lower_surface_ast};
pub(super) use veln_core::{
    ContractObligationStatus, CoreBlocker, CoreCallTarget, CoreExprKind, CorePatternKind,
    CoreReadiness, CoreSchemaRefinementPlanNode, CoreStmtKind, CoreType,
};
pub(super) use veln_diagnostics::{Diagnostic, DiagnosticKind};
pub(super) use veln_ir::{
    IrCallTarget, IrExprKind, IrPatternKind, IrSchemaRefinementPlanNode, IrStmtKind,
};
pub(super) use veln_source::SourceFile;
pub(super) use veln_syntax::parse;

pub(super) fn exhaustive_case_split_predicate(subject: &str, fields: &[&str]) -> String {
    let assignment_count = 1usize << fields.len();
    (0..assignment_count)
        .map(|assignment| {
            let conjuncts = fields
                .iter()
                .enumerate()
                .map(|(index, field)| {
                    let bit = 1usize << (fields.len() - index - 1);
                    if assignment & bit != 0 {
                        format!("{subject}.{field}")
                    } else {
                        format!("not {subject}.{field}")
                    }
                })
                .collect::<Vec<_>>()
                .join(" and ");
            format!("({conjuncts})")
        })
        .collect::<Vec<_>>()
        .join(" or ")
}

pub(super) fn bool_record_type(fields: &[&str]) -> String {
    fields
        .iter()
        .map(|field| format!("{field}: Bool"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn assert_diagnostic_span(
    diagnostic: &Diagnostic,
    start_line: usize,
    start_column: usize,
    end_line: usize,
    end_column: usize,
) {
    let span = diagnostic
        .span
        .as_ref()
        .expect("diagnostic should have a span");
    assert_eq!(
        (
            span.start.line,
            span.start.column,
            span.end.line,
            span.end.column
        ),
        (start_line, start_column, end_line, end_column)
    );
}

pub(super) fn empty_surface_module() -> SurfaceModule {
    SurfaceModule {
        module: None,
        uses: Vec::new(),
        aliases: Vec::new(),
        effects: Vec::new(),
        handlers: Vec::new(),
        schemas: Vec::new(),
        types: Vec::new(),
        module_values: Vec::new(),
        functions: Vec::new(),
        invalid_names: Vec::new(),
    }
}

pub(super) fn package_module(
    path: &str,
    source_text: &str,
    package: &str,
    module: &str,
) -> SurfaceModule {
    let source = SourceFile::new(path, source_text);
    let parsed = parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    let mut lowered = veln_ast::lower_surface_ast_with_package_module_identity(
        &parsed.tree,
        package.to_string(),
        module.to_string(),
        source.span(veln_source::TextRange::new(0, 0)),
    );
    for use_decl in &mut lowered.uses {
        use_decl.module_name = Some(module.to_string());
    }
    for alias in &mut lowered.aliases {
        alias.module_name = Some(module.to_string());
    }
    for effect in &mut lowered.effects {
        effect.module_name = Some(module.to_string());
    }
    for handler in &mut lowered.handlers {
        handler.module_name = Some(module.to_string());
    }
    for schema in &mut lowered.schemas {
        schema.module_name = Some(module.to_string());
    }
    for type_decl in &mut lowered.types {
        type_decl.module_name = Some(module.to_string());
    }
    for value in &mut lowered.module_values {
        value.module_name = Some(module.to_string());
    }
    for function in &mut lowered.functions {
        function.module_name = Some(module.to_string());
    }
    lowered
}

pub(super) fn extend_surface_module(module: &mut SurfaceModule, other: SurfaceModule) {
    module.uses.extend(other.uses);
    module.aliases.extend(other.aliases);
    module.effects.extend(other.effects);
    module.handlers.extend(other.handlers);
    module.schemas.extend(other.schemas);
    module.types.extend(other.types);
    module.module_values.extend(other.module_values);
    module.functions.extend(other.functions);
    module.invalid_names.extend(other.invalid_names);
}

pub(super) fn lower_standard_package_callables(source: &SourceFile) -> SurfaceModule {
    let mut module = lower_surface_ast(&parse(source).tree);
    for function in &mut module.functions {
        function.package_name = Some(veln_stdlib::PACKAGE_NAME.to_string());
    }
    for handler in &mut module.handlers {
        handler.package_name = Some(veln_stdlib::PACKAGE_NAME.to_string());
    }
    module
}

pub(super) fn merged_modules(sources: Vec<SourceFile>) -> SurfaceModule {
    let mut merged = empty_surface_module();
    for source in sources {
        let module = lower_surface_ast(&parse(&source).tree);
        extend_surface_module(&mut merged, module);
    }
    merged
}

pub(super) fn merged_modules_with_identities(sources: Vec<(&str, SourceFile)>) -> SurfaceModule {
    let mut merged = empty_surface_module();
    for (module_name, source) in sources {
        let mut module = veln_ast::lower_surface_ast_with_module_identity(
            &parse(&source).tree,
            module_name.to_string(),
            source.span(veln_source::TextRange::new(0, 0)),
        );
        merged.module = module.module.take();
        extend_surface_module(&mut merged, module);
    }
    merged
}

pub(super) fn partial_case_split_chain_predicate(subject: &str, fields: &[&str]) -> String {
    let mut disjuncts = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        let mut conjuncts = fields[..index]
            .iter()
            .map(|field| format!("not {subject}.{field}"))
            .collect::<Vec<_>>();
        conjuncts.push(format!("{subject}.{field}"));
        disjuncts.push(format!("({})", conjuncts.join(" and ")));
    }
    disjuncts.push(format!(
        "({})",
        fields
            .iter()
            .map(|field| format!("not {subject}.{field}"))
            .collect::<Vec<_>>()
            .join(" and ")
    ));
    disjuncts.join(" or ")
}

/// Run every named source, even if lowering or an assertion panics.
pub(super) fn assert_source_cases<T: Copy + std::fmt::Debug + std::panic::RefUnwindSafe>(
    cases: &[(&str, &str, T)],
    check: impl Fn(&str, T) + std::panic::RefUnwindSafe,
) {
    let mut failures = Vec::new();
    for &(name, input, expected) in cases {
        let result = std::panic::catch_unwind(|| check(input, expected));
        if let Err(error) = result {
            let reason = error
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied())
                .unwrap_or("unexpected panic");
            failures.push(format!("{name}: expected {expected:?}\n{input}{reason}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Each named predicate shape must lower cleanly and prove every clause,
/// including the first requirement and the final postcondition.
pub(super) fn assert_static_contract_proofs(cases: &[(&str, &str, usize)]) {
    assert_source_cases(cases, |input, count| {
        let parsed = parse(&SourceFile::new("main.veln", input));
        assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
        let lowered = lower_checked_surface_module(&lower_surface_ast(&parsed.tree));
        assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
        let core = lowered.core.expect("valid module should lower to core");
        let contracts = &core.functions[0].contracts;
        assert_eq!(contracts.len(), count, "{contracts:#?}");
        assert!(
            contracts.iter().all(|contract| {
                contract.obligation_status == ContractObligationStatus::StaticallyProven
            }),
            "expected {count} statically proven contracts, got {contracts:#?}"
        );
    });
}

#[test]
fn static_proof_failures_identify_every_failing_row() {
    let input = "fn identity(n: Int) -> Int\nrequire n > 0\n  n\nend\n";
    let error = std::panic::catch_unwind(|| {
        assert_static_contract_proofs(&[("wrong_count", input, 2), ("not_proven", input, 1)]);
    })
    .unwrap_err();
    let report = error.downcast_ref::<String>().unwrap();
    for detail in [
        "wrong_count",
        "not_proven",
        input,
        "expected 2",
        "RuntimeRequired",
    ] {
        assert!(report.contains(detail), "missing {detail:?} in {report}");
    }
}
