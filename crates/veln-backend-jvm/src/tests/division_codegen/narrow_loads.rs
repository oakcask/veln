use super::*;

#[test]
fn division_helpers_do_not_widen_later_loads_in_the_same_body() {
    // With three-byte loads, the branch cannot reach across these literals
    // and divisions; it fits with two-byte loads. The first "x" must remain
    // after the divisions, and both arguments must enter the branch.
    let source = format!(
        "pub fn main(divisor: Int) -> ()\n  if divisor >= 0\n{}{}    ()\n  end\nend\n",
        "    let _ = 7 / divisor\n".repeat(1_000),
        "    \"x\"\n".repeat(6_500)
    );
    assert_layout_division("division-helper-load-width", &source, "divisor");
}

fn distinct_literal_functions(functions: usize, literals: usize) -> String {
    use std::fmt::Write;

    let mut source = String::new();
    for i in 0..functions {
        writeln!(source, "fn a{i}(d: Int) -> Int").unwrap();
        for j in 0..literals {
            writeln!(source, "  \"s{i}_{j}\"").unwrap();
        }
        source.push_str("  1\nend\n");
    }
    source
}

#[test]
fn division_layout_retries_limits_reached_before_the_first_site() {
    // Each prefix body fits by itself. Only three such bodies together
    // exhaust the pool; the first division stays in the last method.
    for (name, bodies, main) in [
        ("division-pool-control", 2, "a0(d) + a1(d) + 7 / d"),
        (
            "division-pool-before-site",
            3,
            "a0(d) + a1(d) + a2(d) + 7 / d",
        ),
    ] {
        let mut source = distinct_literal_functions(bodies, 12_000);
        source.push_str(&format!("pub fn main(d: Int) -> Int\n  {main}\nend\n"));
        assert_layout_division(name, &source, "d");
    }

    // A pool well below capacity already widens "x" in the next body.
    // The same body fits when its constant loads are narrow. Neither
    // body contains a site, so the retry must consider the later entry.
    let prefix = distinct_literal_functions(1, 130);
    for (limit, body) in [
        ("branch", near_short_branch_limit()),
        ("code", near_method_code_limit()),
    ] {
        let name = format!("division-{limit}-before-site");
        let source = format!(
            "{prefix}fn witness(d: Int) -> ()\n{body}end\npub fn main(d: Int) -> Int\n  let _ = a0(d)\n  witness(d)\n  7 / d\nend\n"
        );
        assert_layout_division(&name, &source, "d");
    }
}

fn near_short_branch_limit() -> String {
    format!(
        "  if d >= 0\n{}    ()\n  end\n",
        "    \"x\"\n".repeat(9_000)
    )
}

fn near_method_code_limit() -> String {
    "  \"x\"\n".repeat(17_000) + "  ()\n"
}

#[test]
fn division_layout_preserves_shared_narrow_loads_at_short_branch_limit() {
    assert_layout_reuses_shared_load("branch", &near_short_branch_limit());
}

#[test]
fn division_layout_preserves_shared_narrow_loads_at_method_code_limit() {
    assert_layout_reuses_shared_load("code", &near_method_code_limit());
}

fn assert_layout_reuses_shared_load(limit: &str, body: &str) {
    use std::fmt::Write;

    for count in [4, 5] {
        // The fifth division-heavy body exhausts the shared pool.
        // Keep the seed before that load and the witness after it.
        // Without the seed, the witness's own prefix makes "x" wide.
        let mut source = String::from("fn seed() -> ()\n  \"x\"\n  ()\nend\n");
        for index in 0..count {
            writeln!(
                source,
                "fn heavy{index}(d: Int) -> ()\n  let _ = 7 / d\n  let _ = 7 / d\n  ()\nend"
            )
            .unwrap();
        }
        source.push_str("fn witness(d: Int) -> ()\n");
        append_literal_prefix(&mut source, "uniq", 130);
        writeln!(
            source,
            "{body}end\npub fn main(d: Int) -> () effects [stdio]\n  seed()"
        )
        .unwrap();
        for index in 0..count {
            writeln!(source, "  heavy{index}(d)").unwrap();
        }
        source.push_str("  witness(d)\n  stdio::print(\"after\")\nend\n");
        let mut ir = lower_to_ir(&source);
        for heavy in ir
            .functions
            .iter_mut()
            .filter(|f| f.name.starts_with("heavy"))
        {
            pad_divisions(heavy, DIVISIONS_PER_LONG_METHOD);
        }
        assert_successful_nonzero_layout(&format!("division-shared-{limit}-{count}"), &ir);
    }
}

#[test]
fn division_layout_recovers_loads_widened_by_the_diagnostic_reference() {
    // With the old two-operand call, "divide" shares the method name's
    // UTF-8 slot and "x" is still narrow. The located call has a different
    // name and descriptor, so "x" can already be wide before splitting.
    let mut source =
        String::from("fn seed(d: Int) -> ()\n  let _ = 7 + d\n  let _ = 7 / d\n  \"divide\"\n");
    append_literal_prefix(&mut source, "seed", 113);
    source.push_str("  \"x\"\n  ()\nend\nfn witness() -> ()\n");
    append_literal_prefix(&mut source, "uniq", 130);
    source.push_str(&near_method_code_limit());
    source.push_str(
        "end\npub fn main(d: Int) -> () effects [stdio]\n  seed(d)\n  witness()\n  stdio::print(\"after\")\nend\n",
    );
    assert_successful_nonzero_execution("division-shared-diagnostic-reference", &source);
}

#[test]
fn division_layout_recovers_shared_loads_after_the_first_method_limit() {
    assert_layout_recovers_later_shared_load("both-methods-need-narrow-loads", 17_000);
}

#[test]
fn division_layout_recovers_later_shared_load_when_the_first_method_fits() {
    assert_layout_recovers_later_shared_load("first-method-fits", 15_000);
}

fn assert_layout_recovers_later_shared_load(name: &str, repeats: usize) {
    // The old divide reference made both "x" and "divide" narrow. At
    // 17,000 loads, the widened "x" exceeds the code limit before the
    // shared attempt reaches the first use of "divide". The later witness
    // needs that shared load to fit after moving to its own class.
    let mut source =
        String::from("fn seed_x(d: Int) -> Int\nrequire 7 / d > 0\n  let _ = 7 / d\n  ()\n");
    append_literal_prefix(&mut source, "prefix", 101);
    source.push_str("  \"x\"\n  1\nend\nfn witness_x() -> ()\n");
    source.push_str(&"  \"x\"\n".repeat(repeats));
    source
        .push_str("  ()\nend\nfn seed_y() -> ()\n  \"divide\"\n  ()\nend\nfn witness_y() -> ()\n");
    append_literal_prefix(&mut source, "unique", 130);
    source.push_str(&"  \"divide\"\n".repeat(17_000));
    source.push_str(concat!(
        "  ()\nend\nfn extra() -> ()\n  ()\nend\n",
        "pub fn main(d: Int) -> () effects [stdio]\n",
        "  let _ = seed_x(d)\n  witness_x()\n  seed_y()\n  witness_y()\n  extra()\n",
        "  stdio::print(\"after\")\nend\n",
    ));
    assert_successful_nonzero_execution(name, &source);
}

fn high_site_pool_exhaustion_source() -> String {
    use std::fmt::Write;

    // High site IDs exhaust the shared pool in h32. The first uses of
    // "in-method" and "divide" then occur in the rejecting body and a
    // later body, respectively. The witness needs both loads to stay
    // narrow even when its own distinct literals are first in its pool.
    let mut source = String::new();
    for index in 0..34 {
        writeln!(source, "fn h{index}(d: Int) -> ()\n  7 / d\n  7 / d").unwrap();
        if index == 32 {
            source.push_str("  \"in-method\"\n");
        }
        source.push_str("  ()\nend\n");
    }
    source.push_str("fn seed() -> ()\n  \"divide\"\n  ()\nend\nfn witness(d: Int) -> ()\n");
    append_literal_prefix(&mut source, "unique", 130);
    // Across the short branch, each pair costs six bytes when both
    // loads are narrow and at least seven if either is widened.
    source.push_str("  if d >= 0\n");
    source.push_str(&"    \"divide\"\n    \"in-method\"\n".repeat(4_700));
    source.push_str("    ()\n  end\nend\n");
    for index in 0..33 {
        writeln!(source, "fn z{index}() -> ()\n  ()\nend").unwrap();
    }
    source.push_str("pub fn main(d: Int) -> () effects [stdio]\n");
    for index in 0..34 {
        writeln!(source, "  h{index}(d)").unwrap();
    }
    source.push_str("  seed()\n  witness(d)\n");
    for index in 0..33 {
        writeln!(source, "  z{index}()").unwrap();
    }
    source.push_str("  let divisor = d - 1\n  7 / divisor\n  stdio::print(\"after\")\nend\n");

    source
}

#[test]
fn division_sites_preserve_shared_loads_after_pool_exhaustion() {
    let source = high_site_pool_exhaustion_source();
    let name = "division-shared-loads-after-pool-exhaustion";
    let mut ir = lower_to_ir(&source);
    // Inflate emitter input without reparsing the repeated padding. The
    // late division in main still has its own source span.
    for function in ir
        .functions
        .iter_mut()
        .filter(|function| function.name.starts_with('h'))
    {
        pad_divisions(function, 4_000);
    }
    let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["2"], (0, "after", ""));
    assert_zero_division_site(name, &program, &source, "divisor", "1", "");
}

fn append_literal_prefix(source: &mut String, prefix: &str, count: usize) {
    use std::fmt::Write;

    for index in 0..count {
        writeln!(source, "  \"{prefix}{index}\"").unwrap();
    }
}

fn assert_successful_nonzero_execution(name: &str, source: &str) {
    assert_successful_nonzero_layout(name, &lower_to_ir(source));
}

fn assert_successful_nonzero_layout(name: &str, ir: &TypedProgram) {
    let program = try_generate_classfiles_with_entry_arg_types(ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: expected nonzero execution, got {error}"));
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["1"], (0, "after", ""));
}
