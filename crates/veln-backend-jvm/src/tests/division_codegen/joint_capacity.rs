use super::*;

mod mixed_layout;

const LEAVES: usize = 10_920;
const OPERATION: &str = "f0() / last(d)";
const DIVISOR: &str = "last(d)";

#[test]
fn division_tree_fits_when_site_helpers_and_callees_would_exhaust_one_pool() {
    // The distinct calls and division tree already need nearly 65,535 code
    // bytes at three bytes per call. Site helpers fit the code but need about
    // half a constant pool in addition to the references to the leaf calls.
    let source = concat!(
        "fn f0() -> Int\n  1\nend\n",
        "fn last(d: Int) -> Int\n  d\nend\n",
        "fn wide(d: Int) -> Int\n  f0() / last(d)\nend\n",
        "pub fn main(d: Int) -> () effects [stdio]\n",
        "  defer stdio::print(\"cleanup|\")\n  stdio::print(\"before|\")\n",
        "  let _ = wide(d)\n  stdio::print(\"after|\")\nend\n",
    );
    let ir = grow_division_tree(source);
    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int]);
    let location =
        DivisionLocation::new(source, source.find(OPERATION).unwrap(), OPERATION, DIVISOR);
    let root = temp_dir("division-joint-capacity");
    write_jvm_program(&root, &program);
    let trace = root.join("runtime-errors.tsv");
    let human = location.human();
    for (arg, expected) in [
        ("1", (0, "before|after|cleanup|", "")),
        ("0", (1, "before|cleanup|", human.as_str())),
    ] {
        let name = format!("division-joint-capacity-{arg}");
        let output = run_joint_capacity_case(&root, &trace, &name, &[arg]);
        assert_long_quotient_result(&name, &output, expected);
    }
    location.assert_trace(&trace);
    let _ = fs::remove_dir_all(root);
}

fn run_joint_capacity_case(
    root: &std::path::Path,
    trace: &std::path::Path,
    name: &str,
    args: &[&str],
) -> std::process::Output {
    let child = Command::new("java")
        .args(["-Xverify:all", "-cp"])
        .arg(root)
        .arg("VelnEntry")
        .args(args)
        .env("VELN_RUNTIME_ERRORS", trace)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{name}: failed to start Java 25: {error}"));
    wait_for_test_child(child, name, Duration::from_secs(30))
}

fn grow_division_tree(source: &str) -> TypedProgram {
    let mut ir = lower_to_ir(source);
    let entry = ir.functions.pop().expect("main");
    let mut wide = ir.functions.pop().expect("wide");
    let IrStmtKind::Return { value } = &mut wide.body.statements[0].kind else {
        panic!("expected a quotient return");
    };
    // An intervening multiply is not itself relocatable. Its safe quotient
    // subtrees must still be considered when emitting the enclosing division.
    let mut tree = balanced_quotient(value, 1, LEAVES);
    let IrExprKind::Binary { op, .. } = &mut tree.kind else {
        panic!("expected the root of the generated tree");
    };
    *op = veln_ast::BinaryOp::Multiply;
    let IrExprKind::Binary { right, .. } = &mut value.kind else {
        panic!("expected the outer division");
    };
    **right = tree;
    let seed = ir.functions[0].clone();
    ir.functions.extend((1..LEAVES - 1).map(|index| {
        let mut callee = seed.clone();
        callee.name = format!("f{index}");
        callee
    }));
    ir.functions.extend([wide, entry]);
    ir
}

fn balanced_quotient(seed: &IrExpr, lo: usize, hi: usize) -> IrExpr {
    let IrExprKind::Binary { op, left, right } = &seed.kind else {
        panic!("expected a division seed");
    };
    if lo + 1 == hi {
        if hi == LEAVES {
            return (**right).clone(); // Keep the runtime-bound input and its source range.
        }
        let mut leaf = (**left).clone();
        leaf.kind = IrExprKind::Call {
            target: IrCallTarget::Function(format!("f{lo}")),
            args: Vec::new(),
        };
        return leaf;
    }
    let mid = (lo + hi) / 2;
    IrExpr {
        kind: IrExprKind::Binary {
            op: *op,
            left: Box::new(balanced_quotient(seed, lo, mid)),
            right: Box::new(balanced_quotient(seed, mid, hi)),
        },
        ..seed.clone()
    }
}
