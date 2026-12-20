use std::fmt::Write;

use super::*;

const PREFIX_METHODS: usize = 20;
const DIVISIONS_PER_PREFIX: usize = 4_500;
const CHAIN_LENGTH: usize = 32;
const CHAINS: usize = 322;

#[test]
fn high_division_sites_fit_in_a_long_caller_with_many_distinct_callees() {
    // Prefixes raise wide's site IDs past 65,535 without using its pool.
    // In wide, the chains need many distinct call references and leave no
    // room in the method for an extra instruction at each division.
    let (source, ir) = high_site_fixture();
    let name = "high-division-sites-with-many-callees";
    let program = try_generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int])
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_long_quotient_run(name, &program, &["-Xverify:all"], &["1"], (0, "after", ""));
    // The late site also has bit 15 set: its low half must not be sign-extended.
    assert_zero_division_site(name, &program, &source, "last(d)", "0", "before|");
}

fn high_site_fixture() -> (String, TypedProgram) {
    let source = high_site_source();
    let mut ir = lower_to_ir(&source);
    for function in &mut ir.functions[..PREFIX_METHODS] {
        pad_divisions(function, DIVISIONS_PER_PREFIX);
    }

    // Expand the frontend-checked seed with distinct direct calls at the IR
    // boundary. The late zero witness keeps its original source spans.
    let entry = ir.functions.pop().expect("entry");
    let mut wide = ir.functions.pop().expect("wide method");
    let seed = ir.functions[PREFIX_METHODS].clone();
    let seed_chain = wide.body.statements.remove(0);
    let chains = (0..CHAINS).map(|_| {
        let mut chain = seed_chain.clone();
        let IrStmtKind::Expr { value } = &mut chain.kind else {
            panic!("expected a division chain");
        };
        let mut expr = value;
        for _ in 0..CHAIN_LENGTH {
            let IrExprKind::Binary { left, right, .. } = &mut expr.kind else {
                panic!("expected a division");
            };
            let IrExprKind::Call { target, .. } = &mut right.kind else {
                panic!("expected a direct divisor call");
            };
            let mut callee = seed.clone();
            callee.name = format!("f{}", ir.functions.len());
            *target = IrCallTarget::Function(callee.name.clone());
            ir.functions.push(callee);
            expr = left;
        }
        chain
    });
    wide.body.statements.splice(..0, chains);
    ir.functions.extend([wide, entry]);
    (source, ir)
}

fn high_site_source() -> String {
    let mut source = String::new();
    for index in 0..PREFIX_METHODS {
        writeln!(
            source,
            "fn prefix{index}(d: Int) -> ()\n  d / d\n  d / d\n  ()\nend"
        )
        .unwrap();
    }
    source.push_str("fn one() -> Int\n  1\nend\nfn last(d: Int) -> Int\n  d\nend\n");
    writeln!(
        source,
        "fn wide(d: Int) -> ()\n  d{}",
        " / one()".repeat(CHAIN_LENGTH)
    )
    .unwrap();
    source.push_str("  7 / last(d)\n  ()\nend\npub fn main(d: Int) -> () effects [stdio]\n");
    for index in 0..PREFIX_METHODS {
        writeln!(source, "  prefix{index}(1)").unwrap();
    }
    source.push_str("  if d == 0\n    stdio::print(\"before|\")\n  end\n  wide(d)\n  stdio::print(\"after\")\nend\n");
    source
}
