use super::*;

#[test]
fn integer_addition_and_negation_in_wide_calls_fit_at_the_joint_classfile_limits() {
    // At the original method limit there is no room for tokens. The
    // distinct callees leave too few pool slots for per-site helpers.
    // Each wide chain needs both addition and negation to be movable.
    let ir = quotient_of_wide_calls_with_arithmetic();
    let program = generate_classfiles_with_entry(&ir, "main");
    let name = "division-with-arithmetic-in-wide-calls";
    let root = temp_dir(name);
    write_direct_call_program(&root, program);
    let output = run_joint_capacity_case(&root, &root.join("runtime-errors.tsv"), name, &[]);
    assert_long_quotient_result(name, &output, (0, "-1", ""));
    let _ = fs::remove_dir_all(root);
}

fn wide_call_source() -> String {
    use std::fmt::Write;

    let mut source = String::from("fn one() -> Int\n  1\nend\n");
    let params = integer_parameters(60);
    writeln!(source, "fn pick({params}) -> Int\n  p1\nend").unwrap();
    source.push_str(concat!(
        "fn wide() -> Int\n  -one() / one()\nend\n",
        "pub fn main() -> () effects [stdio]\n  stdio::print(int_to_string(wide()))\nend\n",
    ));
    source
}

fn integer_parameters(arity: usize) -> String {
    (0..arity)
        .map(|index| format!("p{index}: Int"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn quotient_of_wide_calls_with_arithmetic() -> TypedProgram {
    let mut ir = lower_to_ir(&wide_call_source());
    let entry = ir.functions.pop().unwrap();
    let mut wide = ir.functions.pop().unwrap();
    let IrStmtKind::Return { value } = &mut wide.body.statements[0].kind else {
        panic!("expected a quotient return");
    };
    let [one, pick, ..] = ir.functions.as_slice() else {
        panic!("expected callee templates");
    };
    let mut functions = Vec::new();
    *value = wide_arithmetic_tree(value, &mut functions, one, pick);
    ir.functions.extend(functions);
    ir.functions.extend([wide, entry]);
    ir
}

fn wide_arithmetic_tree(
    value: &IrExpr,
    functions: &mut Vec<IrFunction>,
    one: &IrFunction,
    pick: &IrFunction,
) -> IrExpr {
    let IrExprKind::Binary { left, right, .. } = &value.kind else {
        panic!("expected a division seed");
    };
    let negated_call = |functions: &mut Vec<_>| IrExpr {
        kind: IrExprKind::Prefix {
            op: veln_ast::PrefixOp::Negate,
            expr: Box::new(distinct_call(right, functions, one, Vec::new())),
        },
        ..(**left).clone()
    };
    let mut tree = negated_call(functions);
    for arity in [26, 25, 25, 25, 25] {
        let mut last = pick.clone();
        last.params.truncate(arity);
        let head = IrExpr {
            kind: IrExprKind::Binary {
                op: veln_ast::BinaryOp::Add,
                left: Box::new(negated_call(functions)),
                right: Box::new(distinct_call(right, functions, one, Vec::new())),
            },
            ..(**right).clone()
        };
        let rhs = wide_call_chain(right, functions, one, [pick, &last], head);
        tree = quotient(value, tree, rhs);
    }
    for _ in 0..45 {
        let rhs = distinct_call(right, functions, one, Vec::new());
        tree = quotient(value, tree, rhs);
    }
    tree
}

#[test]
fn constrained_branch_and_following_call_tree_fit_at_the_joint_classfile_limits() {
    let ir = branch_followed_by_call_tree();
    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Bool]);
    let name = "division-with-branch-and-call-tree";
    let root = temp_dir(name);
    write_direct_call_program(&root, program);
    let output = run_joint_capacity_case(&root, &root.join("runtime-errors.tsv"), name, &["true"]);
    assert_long_quotient_result(name, &output, (0, "", ""));
    let _ = fs::remove_dir_all(root);
}

fn branch_followed_by_call_tree() -> TypedProgram {
    let mut ir = lower_to_ir(&branch_source());
    let mut entry = ir.functions.pop().unwrap();
    let first = ir.functions.pop().unwrap();
    let one = ir.functions.pop().unwrap();
    let [branch, tail] = entry.body.statements.as_mut_slice() else {
        panic!("expected a branch and a tail expression");
    };
    let (IrStmtKind::Expr { value: branch }, IrStmtKind::Return { value: tail }) =
        (&mut branch.kind, &mut tail.kind)
    else {
        panic!("expected a branch and a return");
    };
    let IrExprKind::Match { arms, .. } = &mut branch.kind else {
        panic!("expected the lowered branch");
    };
    let mut calls = CallTreeFixture {
        functions: Vec::new(),
        leaf: &one,
        first: &first,
    };
    let mut division = |calls: &mut CallTreeFixture<'_>, _| {
        let left = calls.call(tail, &one, Vec::new());
        let right = calls.call(tail, &one, Vec::new());
        quotient(tail, left, right)
    };
    arms[0].value = constrained_branch(
        &mut calls,
        tail,
        &first,
        arms[0].value.clone(),
        &mut division,
    );
    arms[1].value.kind = direct_call(calls.functions[0].name.clone());
    let (tree, functions) = following_call_tree(calls, tail, &first, &mut division);
    *tail = tree;
    ir.functions.extend(functions);
    ir.functions.push(entry);
    ir
}

fn branch_source() -> String {
    let params = integer_parameters(63);
    format!(
        "let mv0: Int = 1\nlet mv1: Int = 1\n\
         fn one() -> Int\n  1\nend\n\
         fn first({params}) -> Int\n  p0\nend\n\
         pub fn main(flag: Bool) -> Int\n\
           if flag\n    if flag\n      mv0\n    else\n      mv1\n    end\n  else\n    one()\n  end\n\
           one() / one()\nend\n"
    )
}

fn constrained_branch(
    calls: &mut CallTreeFixture<'_>,
    tail: &IrExpr,
    first: &IrFunction,
    mut head: IrExpr,
    division: &mut impl FnMut(&mut CallTreeFixture<'_>, usize) -> IrExpr,
) -> IrExpr {
    // The nested branch prevents moving the chain of calls around it.
    // Leave seven bytes of short-branch displacement in the fixed-width
    // layout; the two wider calls also leave little operand stack room.
    let (mut remaining, mut width) = (3_602, 1);
    while remaining > 0 {
        let count = match remaining {
            1_772 => 61,
            1_711 => 62,
            _ => remaining.min(width),
        };
        let mut callee = first.clone();
        callee.params.truncate(count + 1);
        let args = std::iter::once(head)
            .chain((0..count).map(|index| division(calls, index)))
            .collect();
        head = calls.call(tail, &callee, args);
        remaining -= count;
        width = (width + 1).min(60);
    }
    head
}

fn following_call_tree(
    calls: CallTreeFixture<'_>,
    tail: &IrExpr,
    first: &IrFunction,
    division: &mut impl FnMut(&mut CallTreeFixture<'_>, usize) -> IrExpr,
) -> (IrExpr, Vec<IrFunction>) {
    // This tree is outside the constrained branch. Leaving it in the caller
    // would need too many fixed-width calls to fit the linked constant pool.
    let mut binary = first.clone();
    binary.params.truncate(2);
    let mut calls = CallTreeFixture {
        first: &binary,
        ..calls
    };
    let tree = calls.tree(tail, 0, 2_727, division);
    let mut unary = first.clone();
    unary.params.truncate(1);
    let tail = calls.call(tail, &unary, vec![tree]);
    (tail, calls.functions)
}

fn wide_call_chain(
    seed: &IrExpr,
    functions: &mut Vec<IrFunction>,
    leaf: &IrFunction,
    [repeated, last]: [&IrFunction; 2],
    mut head: IrExpr,
) -> IrExpr {
    for pick in std::iter::repeat_n(repeated, 72).chain([last]) {
        let args = std::iter::once(head)
            .chain((1..pick.params.len()).map(|_| distinct_call(seed, functions, leaf, Vec::new())))
            .collect();
        head = distinct_call(seed, functions, pick, args);
    }
    head
}
