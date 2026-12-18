use super::fields::take_field_work;
use std::fmt::Write;
use std::time::Instant;
use veln_ast::lower_surface_ast;
use veln_source::SourceFile;
use veln_syntax::parse;

#[test]
fn chained_branch_refusal_work_is_subquadratic_with_live_bindings() {
    let small = 128usize;
    let large = 2 * small;
    let distinct_small = measure_field_join_work(small, true);
    let distinct_large = measure_field_join_work(large, true);
    let repeated_small = measure_field_join_work(small, false);
    let repeated_large = measure_field_join_work(large, false);
    // Each guard adds one field; same-label joins stay constant work and
    // distinct labels do at most a logarithmic path update per guard.
    // The first join has no inherited paths, so compare against the number
    // of joins that can perform an update to a previous version.
    assert!(
        repeated_large * (small - 1) <= repeated_small * (large - 1),
        "same label: {small} joins visited {repeated_small} fields, {large} joins visited {repeated_large}"
    );
    assert!(
        distinct_large < 3 * distinct_small
            && distinct_large <= repeated_large * (large.ilog2() as usize + 1),
        "distinct labels: {small} joins visited {distinct_small} fields, {large} joins visited {distinct_large}"
    );
}

fn measure_field_join_work(joins: usize, distinct: bool) -> usize {
    let source = chained_branch_source(joins, distinct);
    let case = format!("{joins} joins, distinct labels: {distinct}");
    eprintln!("{case}");
    let start = Instant::now();
    let parsed = parse(&source);
    let parse_time = start.elapsed();
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let start = Instant::now();
    let module = lower_surface_ast(&parsed.tree);
    let lower_time = start.elapsed();
    take_field_work();
    let start = Instant::now();
    let diagnostics = crate::analyze_surface_module(&module);
    let analyze_time = start.elapsed();
    let field_work = take_field_work();
    eprintln!(
        "{case}: parse={parse_time:?} lower={lower_time:?} analyze={analyze_time:?} field work={field_work}"
    );
    assert_eq!(diagnostics.len(), joins, "{diagnostics:#?}");
    assert!(
        diagnostics.iter().all(|d| d.id == "type.remainder_by_zero"),
        "{diagnostics:#?}"
    );
    assert!(field_work > joins, "the input did not exercise field joins");
    field_work
}

fn chained_branch_source(joins: usize, distinct: bool) -> SourceFile {
    let mut text = String::from("fn producer(flag: Bool, x: Int)\n  let r_0 = {clean: x}\n");
    for index in 0..joins {
        let field = if distinct { index } else { 0 };
        writeln!(
            text,
            "  let r_{} = if flag\n    r_{index}\n  else\n    {{f_{field}: x % 0}}\n  end",
            index + 1,
        )
        .unwrap();
    }
    writeln!(text, "  r_{joins}\nend").unwrap();
    SourceFile::new("main.veln", text)
}

#[test]
fn chained_joins_preserve_selection_prerequisites_of_each_binding() {
    use crate::types::TypeEnvironment;

    let mut mismatches = Vec::new();
    for (case, selection, expected_effects) in [
        ("older path on old binding", "old.older", &[][..]),
        ("older path on new binding", "new.older", &[][..]),
        ("newer path on new binding", "new.newer", &[][..]),
        (
            "later refusal absent from old binding",
            "old.newer",
            &["net"][..],
        ),
        (
            "independent sibling on new binding",
            "new.clean",
            &["net"][..],
        ),
    ] {
        eprintln!("{case}: {selection}");
        let text = format!(
            "fn keep(v: Int) -> Int effects [net]
  v
end
fn producer(flag: Bool, x: Int)
  let initial = {{clean: x, older: x, newer: x}}
  let old = if flag
    initial
  else
    {{older: x % 0}}
  end
  let new = if flag
    old
  else
    {{newer: x % 0}}
  end
  keep({selection})
end
"
        );
        let parsed = parse(&SourceFile::new("main.veln", text));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = lower_surface_ast(&parsed.tree);
        let environment = TypeEnvironment::from_module(&module);
        let (diagnostics, _) =
            crate::pipeline::analyze_surface_module_with_facts_for_test(&module, &environment);
        let ids = diagnostics
            .iter()
            .map(|d| d.id.as_ref())
            .collect::<Vec<&str>>();
        let effects = &environment.function("producer").unwrap().effects;
        if ids != ["type.remainder_by_zero"; 2] || effects != expected_effects {
            mismatches.push(format!(
                "{case}: {selection} expected only two zero-remainder diagnostics and effects \
                 {expected_effects:?}, got {ids:?} and {effects:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
