use super::*;

const SIZES: [usize; 4] = [16, 32, 64, 128];
const CATEGORIES: [&str; 5] = [
    "aggregate",
    "references",
    "captures",
    "facts",
    "private_visits",
];

fn sum_of(leaf: &str, terms: usize) -> String {
    vec![leaf; terms].join(" + ")
}

fn parsed_module(source: &str) -> SurfaceModule {
    let parsed = parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    lower_surface_ast(&parsed.tree)
}

fn module_value_source(spelling: &str, terms: usize) -> SurfaceModule {
    let (imports, leaf) = match spelling {
        "module" | "lexical" => ("", "one"),
        "imported" => ("use values\n", "one"),
        "qualified" => ("use values\n", "values::one"),
        "alias" => ("use values as config\n", "config::one"),
        _ => unreachable!("{spelling}"),
    };
    let expression = sum_of(leaf, terms);
    if spelling == "module" || spelling == "lexical" {
        let declaration = "let one: Int = 1\n";
        let source = if spelling == "module" {
            format!("{declaration}fn caller() -> Int\n {expression}\nend\n")
        } else {
            format!("fn caller() -> Int\n {declaration} {expression}\nend\n")
        };
        parsed_module(&source)
    } else {
        let consumer = format!("{imports}fn caller() -> Int\n {expression}\nend\n");
        let provider = "pub let one: Int = 1\n";
        // The shared identity helper does not check parser diagnostics itself.
        for source in [provider, consumer.as_str()] {
            assert!(
                parse(&SourceFile::new("fixture.veln", source))
                    .diagnostics
                    .is_empty()
            );
        }
        merged_modules_with_identities(vec![
            ("values", SourceFile::new("values.veln", provider)),
            ("app", SourceFile::new("app.veln", consumer)),
        ])
    }
}

// vec_len is only a fixture for the compiler's existing monomorphic local
// completion and numeric-context contracts, not an assertion of stdlib values.
fn local_source(pending: bool, deferred: bool, terms: usize, completion: &str) -> String {
    let initializer = if pending { "[]" } else { "[1]" };
    let expression = sum_of("(if true\n vec_len(x)\nelse\n vec_len(x)\nend)", terms);
    let sum = format!(" let sum = {expression}\n ()\n");
    let body = if deferred {
        format!(" defer\n{sum}end\n")
    } else {
        sum
    };
    format!("fn caller() -> ()\n let x = {initializer}\n{body}{completion} ()\nend\n")
}

fn unknown_source(terms: usize) -> String {
    let expression = sum_of("(if true\n missing_left\nelse\n missing_right\nend)", terms);
    format!("fn caller() -> ()\n let sum = {expression}\n let good: Int = 1 + 2\n ()\nend\n")
}

fn assert_unknown_diagnostics(diagnostics: &[Diagnostic], terms: usize) {
    // Each branch has its own unresolved source occurrence. No recovery shape
    // may turn either into an accepted numeric value or suppress its diagnostic.
    assert_eq!(diagnostics.len(), terms * 2, "{diagnostics:#?}");
    for name in ["missing_left", "missing_right"] {
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| {
                    d.id == "name.unresolved" && d.message == format!("unresolved value `{name}`")
                })
                .count(),
            terms,
            "{diagnostics:#?}"
        );
    }
    let mut spans = diagnostics
        .iter()
        .map(|d| {
            let span = d.span.as_ref().expect("unresolved occurrence has a span");
            (
                span.start.line,
                span.start.column,
                span.end.line,
                span.end.column,
            )
        })
        .collect::<Vec<_>>();
    spans.sort_unstable();
    spans.dedup();
    assert_eq!(spans.len(), terms * 2, "each occurrence must be reported");
}

fn measure(label: &str, terms: usize, module: &SurfaceModule, unknown: bool) -> [usize; 5] {
    crate::operator_rules::take_numeric_shape_work();
    crate::operator_rules::take_numeric_shape_work_details();
    let started = std::time::Instant::now();
    let diagnostics = analyze_surface_module(module);
    let total = crate::operator_rules::take_numeric_shape_work();
    let work = crate::operator_rules::take_numeric_shape_work_details();
    eprintln!(
        "fallback {label} terms={terms}: analyze={:?}, aggregate={total}, references={}, captures={}, facts={}, private_visits={}, diagnostics={}",
        started.elapsed(),
        work.references,
        work.captures,
        work.facts,
        work.private_visits,
        diagnostics.len()
    );
    if unknown {
        assert_unknown_diagnostics(&diagnostics, terms);
    } else {
        assert!(diagnostics.is_empty(), "{label}: {diagnostics:#?}");
    }
    assert!(total >= terms, "counter must cover actual analysis");
    assert!(total >= work.references + work.captures + work.facts + work.private_visits);
    [
        total,
        work.references,
        work.captures,
        work.facts,
        work.private_visits,
    ]
}

fn assert_growth(label: &str, measurements: &[[usize; 5]; 4], factor: usize) {
    for pair in measurements.windows(2) {
        for category in 0..CATEGORIES.len() {
            // An input-checked query per prefix still prepares referenced
            // subsets of triangular total length. Allow quadratic growth for
            // fallback, not the old cubic repeated private walks. Controls
            // retain the neighboring fixed-input tests' linear 2x+64 cap.
            assert!(
                pair[1][category] <= pair[0][category] * factor + 64,
                "{label}, category={}: {measurements:?}",
                CATEGORIES[category]
            );
        }
    }
}

#[test]
fn module_value_fallback_work_is_at_most_quadratic() {
    // Measure every spelling before asserting growth so the failing baseline
    // still records qualified/imported/aliased entry paths and its control.
    let measurements = ["module", "imported", "qualified", "alias", "lexical"].map(|label| {
        (
            label,
            SIZES.map(|terms| measure(label, terms, &module_value_source(label, terms), false)),
        )
    });
    for (label, work) in measurements {
        assert_growth(label, &work, if label == "lexical" { 2 } else { 4 });
    }
}

macro_rules! local_fallback_test {
    ($name:ident, $pending:expr, $deferred:expr) => {
        #[test]
        fn $name() {
            let pending = $pending;
            let deferred = $deferred;
            let label = format!("pending={pending}/deferred={deferred}");
            let work = SIZES.map(|terms| {
                let module = parsed_module(&local_source(
                    pending,
                    deferred,
                    terms,
                    " let fixed: Vec<Int> = x\n",
                ));
                measure(&label, terms, &module, false)
            });
            assert_growth(&label, &work, if pending { 4 } else { 2 });
        }
    };
}
local_fallback_test!(
    pending_local_fallback_work_is_at_most_quadratic,
    true,
    false
);
local_fallback_test!(
    pending_deferred_local_fallback_work_is_at_most_quadratic,
    true,
    true
);
local_fallback_test!(fixed_local_fallback_work_is_linear, false, false);
local_fallback_test!(fixed_deferred_local_fallback_work_is_linear, false, true);

#[test]
fn unknown_branch_fallback_work_is_at_most_quadratic() {
    let work = SIZES.map(|terms| {
        measure(
            "unknown-branches",
            terms,
            &parsed_module(&unknown_source(terms)),
            true,
        )
    });
    assert_growth("unknown-branches", &work, 4);
}

#[test]
fn pending_fallback_preserves_later_completion_and_deferred_capture_types() {
    // The numeric result of vec_len must not constrain its vector's element.
    // Use independent element types to catch speculative completion leaking out
    // of a shape query, and check both checked representations after completion.
    for deferred in [false, true] {
        for (annotation, element) in [("Int", Type::int()), ("String", Type::string())] {
            let source = local_source(
                true,
                deferred,
                3,
                &format!(" let fixed: Vec<{annotation}> = x\n"),
            );
            let (module, diagnostics) = analyze(&source);
            assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
            let lowered = lower_checked_surface_module(&module);
            assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
            let core = lowered.core.expect("completed local reaches core");
            let ir = lowered.ir.expect("completed local reaches typed IR");
            let caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
            let typed = ir.functions.iter().find(|f| f.name == "caller").unwrap();
            let vector = crate::type_lowering::core_type(&Type::vec(element));
            assert_completed_binding(&caller.body, &typed.body, &vector);
            let (core_body, ir_body) = numeric_bodies(&caller.body, &typed.body, deferred, &vector);
            assert_numeric_sum(core_body, ir_body);
        }
    }
}

// Completion constrains later reads, not the earlier empty literal.
fn assert_completed_binding(
    core: &[veln_core::CoreStmt],
    ir: &[veln_ir::IrStmt],
    vector: &veln_core::CoreType,
) {
    let core_value = core
        .iter()
        .find_map(|s| match &s.kind {
            CoreStmtKind::Let { name, ty, expr } if name == "fixed" => Some((ty, &expr.ty)),
            _ => None,
        })
        .expect("completed core binding");
    let ir_value = ir
        .iter()
        .find_map(|s| match &s.kind {
            veln_ir::IrStmtKind::Let { name, ty, value } if name == "fixed" => {
                Some((ty, &value.ty))
            }
            _ => None,
        })
        .expect("completed IR binding");
    assert_eq!(core_value, (vector, vector));
    assert_eq!(ir_value, core_value);
}

fn numeric_bodies<'a>(
    core: &'a [veln_core::CoreStmt],
    ir: &'a [veln_ir::IrStmt],
    deferred: bool,
    expected_capture: &veln_core::CoreType,
) -> (&'a [veln_core::CoreStmt], &'a [veln_ir::IrStmt]) {
    if !deferred {
        return (core, ir);
    }
    let block = core
        .iter()
        .find_map(|s| match &s.kind {
            CoreStmtKind::Defer(block) => Some(block),
            _ => None,
        })
        .expect("core cleanup");
    let typed_block = ir
        .iter()
        .find_map(|s| match &s.kind {
            veln_ir::IrStmtKind::Defer(block) => Some(block),
            _ => None,
        })
        .expect("IR cleanup");
    assert_registration_capture(block, typed_block, expected_capture);
    (&block.body, &typed_block.body)
}

fn assert_registration_capture(
    core: &veln_core::CoreDeferredBlock,
    ir: &veln_ir::IrDeferredBlock,
    expected: &veln_core::CoreType,
) {
    assert_eq!(core.captures.len(), 1);
    assert_eq!(core.captures[0].name, "x");
    assert_eq!(&core.captures[0].ty, expected);
    assert_eq!(ir.captures.len(), 1);
    assert_eq!(ir.captures[0].name, "x");
    assert_eq!(ir.captures[0].ty, core.captures[0].ty);
}

fn assert_numeric_sum(core: &[veln_core::CoreStmt], ir: &[veln_ir::IrStmt]) {
    let core_sum = core
        .iter()
        .find(|s| matches!(&s.kind, CoreStmtKind::Let { name, .. } if name == "sum"))
        .expect("core arithmetic binding");
    assert_lowered_type(core_sum, &Type::int());
    let ir_sum = ir
        .iter()
        .find_map(|s| match &s.kind {
            veln_ir::IrStmtKind::Let { name, value, .. } if name == "sum" => Some(value),
            _ => None,
        })
        .expect("IR arithmetic binding");
    assert_eq!(ir_sum.ty, crate::type_lowering::core_type(&Type::int()));
}

#[test]
fn numeric_fallback_does_not_complete_an_unconstrained_vector_element() {
    for deferred in [false, true] {
        let (_, diagnostics) = analyze(&local_source(true, deferred, 3, ""));
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(
            diagnostics[0].id, "type.local_inference_incomplete",
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn numeric_fallback_keeps_completion_between_evaluated_siblings() {
    let (module, diagnostics) = analyze(
        "fn first<T>(values: Vec<T>) -> T\n first<T>(values)\nend\n\
         fn caller() -> ()\n let values = []\n let sum = \
         (begin\n let fixed: Vec<Float> = values\n 1.0\nend) + first(values)\n ()\nend\n",
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let core = lowered.core.unwrap();
    let caller = core.functions.iter().find(|f| f.name == "caller").unwrap();
    assert_lowered_type(&caller.body[1], &Type::float());
}

mod changing_captures;
