use veln_ir::{IrFunction, IrStmt};

use super::*;

#[test]
fn partly_outlined_quotient_preserves_order_and_both_kinds_of_location() {
    // Only the 256-leaf chunk is large enough to move: the leading negation
    // prevents cutting the whole left spine, and each later tree is smaller.
    // Inlining location operands in the remainder overflows the caller.
    let source = partial_layout_source("f0() / inside(a)");
    let ir = partly_outlinable_tree(&source);
    assert_partial_layout(&source, &ir, ["1", "1"], "inside(a)");
}

#[test]
fn division_leaves_inside_direct_calls_fit_at_the_joint_classfile_limits() {
    // Distinct calls and one division per leaf put fn_wide within ten bytes
    // of the original method limit. Neither per-leaf outlines nor splitting
    // the owners can make room for all the site helper references.
    let source = partial_layout_source("f0() / -inside(a)");
    let ir = division_leaves_in_call_tree(&source);
    assert_partial_layout(&source, &ir, ["-1", "1"], "-inside(a)");
}

fn partial_layout_source(moved: &str) -> String {
    format!(
        concat!(
            "fn f0() -> Int\n  1\nend\n",
            "fn first(a: Int, b: Int) -> Int\n  a\nend\n",
            "fn start() -> Int effects [stdio]\n  stdio::print(\"left|\")\n  1\nend\n",
            "fn inside(d: Int) -> Int effects [stdio]\n  stdio::print(\"inside|\")\n  d\nend\n",
            "fn outside(d: Int) -> Int effects [stdio]\n  stdio::print(\"outside|\")\n  d\nend\n",
            "fn wide(a: Int, b: Int) -> Int effects [stdio]\n",
            "  f0() / f0()\n  {}\n  f0() / outside(b)\n  -f0()\nend\n",
            "pub fn main(a: Int, b: Int) -> () effects [stdio]\n",
            "  defer stdio::print(\"cleanup|\")\n  stdio::print(\"before|\")\n",
            "  let _ = wide(a, b)\n  stdio::print(\"after|\")\nend\n",
        ),
        moved
    )
}

fn assert_partial_layout(source: &str, ir: &TypedProgram, nonzero: [&str; 2], inside: &str) {
    let program = generate_classfiles_with_entry_arg_types(
        ir,
        "main",
        &[EntryArgType::Int, EntryArgType::Int],
    );
    let root = temp_dir("partial-division-outline");
    write_direct_call_program(&root, program);
    let run = |name: &str, args: &[&str]| {
        let trace = root.join(format!("{name}.tsv"));
        (run_joint_capacity_case(&root, &trace, name, args), trace)
    };
    let (output, _) = run("nonzero", &nonzero);
    assert_long_quotient_result(
        "nonzero",
        &output,
        (0, "before|left|inside|outside|after|cleanup|", ""),
    );
    for (name, args, divisor, stdout) in [
        (
            "outlined",
            ["0", "0"],
            inside,
            "before|left|inside|cleanup|",
        ),
        (
            "caller",
            [nonzero[0], "0"],
            "outside(b)",
            "before|left|inside|outside|cleanup|",
        ),
    ] {
        let operation = format!("f0() / {divisor}");
        let location = DivisionLocation::new(
            source,
            source.find(&operation).unwrap(),
            &operation,
            divisor,
        );
        let (output, trace) = run(name, &args);
        assert_long_quotient_result(name, &output, (1, stdout, &location.human()));
        location.assert_trace(&trace);
    }
    let _ = fs::remove_dir_all(root);
}

fn grow_partial_layout(
    source: &str,
    build: impl FnOnce(&[IrFunction], [&IrExpr; 4]) -> (IrExpr, Vec<IrFunction>),
) -> TypedProgram {
    let mut ir = lower_to_ir(source);
    let entry = ir.functions.pop().unwrap();
    let mut wide = ir.functions.pop().unwrap();
    let [padding, moved, retained, start] = wide.body.statements.as_mut_slice() else {
        panic!("expected division and negation seeds");
    };
    let (
        IrStmtKind::Expr { value: padding },
        IrStmtKind::Expr { value: moved },
        IrStmtKind::Expr { value: retained },
        IrStmtKind::Return { value: start },
    ) = (&padding.kind, &moved.kind, &retained.kind, &mut start.kind)
    else {
        panic!("expected division expressions and a return");
    };
    let (tree, functions) = build(&ir.functions, [padding, moved, retained, start]);
    *start = tree;
    wide.body.statements.drain(..3);
    ir.functions.extend(functions);
    ir.functions.extend([wide, entry]);
    ir
}

fn partly_outlinable_tree(source: &str) -> TypedProgram {
    grow_partial_layout(source, |functions, [padding, moved, retained, start]| {
        let (tree, next) = partial_layout_tree(padding, moved, retained, start);
        let new_functions = (2..next)
            .map(|index| IrFunction {
                name: format!("f{index}"),
                ..functions[0].clone()
            })
            .collect();
        (tree, new_functions)
    })
}

fn division_leaves_in_call_tree(source: &str) -> TypedProgram {
    const MOVED: usize = 2_810;
    const LEAVES: usize = 5_460;
    grow_partial_layout(source, |functions, [padding, moved, retained, _]| {
        let [leaf, first, left, ..] = functions else {
            panic!("expected callee templates");
        };
        let mut calls = CallTreeFixture {
            functions: Vec::new(),
            leaf,
            first,
        };
        let mut quotient_leaf = |calls: &mut CallTreeFixture<'_>, index| {
            if index == MOVED - 1 {
                return moved.clone();
            }
            if index == LEAVES - 1 {
                return retained.clone();
            }
            let lhs = if index == 0 {
                IrExpr {
                    kind: direct_call(left.name.clone()),
                    ..padding.clone()
                }
            } else {
                calls.call(padding, calls.leaf, Vec::new())
            };
            let rhs = calls.call(padding, calls.leaf, Vec::new());
            quotient(padding, lhs, rhs)
        };
        let lhs = calls.tree(padding, 0, MOVED, &mut quotient_leaf);
        let rhs = calls.tree(padding, MOVED, LEAVES, &mut quotient_leaf);
        let tree = calls.call(padding, first, vec![lhs, rhs]);
        (tree, calls.functions)
    })
}

fn partial_layout_tree(
    padding: &IrExpr,
    moved: &IrExpr,
    retained: &IrExpr,
    start: &IrExpr,
) -> (IrExpr, usize) {
    let mut next = 1;
    let mut tree = start.clone();
    for (count, witness) in std::iter::once((256, Some(moved)))
        .chain(std::iter::repeat_n((192, None), 55))
        .chain(std::iter::once((104, Some(retained))))
    {
        let mut chunk = quotient_tree(padding, next, next + count, &|index, leaf| {
            let name = if index == 1 {
                "start".to_string()
            } else {
                format!("f{index}")
            };
            leaf.kind = direct_call(name);
        });
        if let Some(witness) = witness {
            set_last_quotient_span_and_divisor(&mut chunk, witness);
        }
        tree = quotient(padding, tree, chunk);
        next += count;
    }
    (tree, next)
}

#[test]
fn quotient_chunks_below_the_coarse_cutoff_fit_at_both_classfile_limits() {
    let ir = small_chunk_tree();
    let program = generate_classfiles_with_entry(&ir, "main");
    assert_long_quotient_run(
        "division-tree-with-small-chunks",
        &program,
        &["-Xverify:all"],
        &[],
        (0, "", ""),
    );
}

fn small_chunk_tree() -> TypedProgram {
    // The leading negation prevents moving the left spine. Each right-hand
    // chunk is too small for the coarse pass, but moving a chunk eliminates
    // many distinct helper references from the near-limit caller.
    const LEAVES: usize = 10_921;
    const CHUNK: usize = 192;
    let mut ir = lower_to_ir(
        "fn f0() -> Int\n  1\nend\npub fn main() -> Int\n  f0() / f0()\n  -f0()\nend\n",
    );
    let mut entry = ir.functions.pop().unwrap();
    let [division, negation] = entry.body.statements.as_slice() else {
        panic!("expected division and negation seeds");
    };
    let (IrStmtKind::Expr { value: seed }, IrStmtKind::Return { value: start }) =
        (&division.kind, &negation.kind)
    else {
        panic!("expected a division expression and a negated return");
    };
    let mut tree = start.clone();
    for lo in (1..LEAVES).step_by(CHUNK) {
        let chunk = quotient_tree(seed, lo, (lo + CHUNK).min(LEAVES), &|index, leaf| {
            leaf.kind = direct_call(format!("f{index}"));
        });
        tree = quotient(seed, tree, chunk);
    }
    entry.body.statements = vec![IrStmt {
        kind: IrStmtKind::Return { value: tree },
        ..negation.clone()
    }];
    let seed_callee = ir.functions[0].clone();
    ir.functions.extend((1..LEAVES).map(|index| IrFunction {
        name: format!("f{index}"),
        ..seed_callee.clone()
    }));
    ir.functions.push(entry);
    ir
}

#[test]
fn quotient_with_module_reads_fits_at_the_joint_classfile_limits() {
    // The baseline method is 65,535 bytes. Treating getstatic as a barrier
    // leaves no sufficiently large relocatable subtree between reads.
    let ir = module_read_tree();
    let program = generate_classfiles_with_entry(&ir, "main");
    assert_long_quotient_run(
        "division-tree-with-module-reads",
        &program,
        &["-Xverify:all"],
        &[],
        (0, "", ""),
    );
}

fn module_read_tree() -> TypedProgram {
    let mut ir = lower_to_ir(
        "let v0: Int = 1\nfn f0() -> Int\n  1\nend\npub fn main() -> Int\n  f0() / v0\nend\n",
    );
    let mut entry = ir.functions.pop().unwrap();
    let seed_function = ir.functions.pop().unwrap();
    let seed_value = ir.module_values.pop().unwrap();
    let is_value = |index: usize| index.is_multiple_of(64);
    const LEAVES: usize = 10_922;
    let IrStmtKind::Return { value } = &mut entry.body.statements[0].kind else {
        panic!("expected a quotient return");
    };
    *value = quotient_tree(value, 0, LEAVES, &|index, leaf| {
        leaf.kind = if is_value(index) {
            let mut identity = seed_value.identity.clone();
            identity.name = format!("v{index}");
            IrExprKind::ModuleValue(identity)
        } else {
            direct_call(format!("f{index}"))
        };
    });
    for index in 0..LEAVES {
        if is_value(index) {
            let mut decl = seed_value.clone();
            decl.identity.name = format!("v{index}");
            ir.module_values.push(decl);
        } else {
            let mut function = seed_function.clone();
            function.name = format!("f{index}");
            ir.functions.push(function);
        }
    }
    ir.functions.push(entry);
    ir
}

#[test]
fn direct_call_trees_make_room_for_inline_division_at_the_joint_limits() {
    // The unary operation prevents relocating any of the divisions. Each
    // right operand is a tree of distinct calls, so helper references would
    // exhaust the caller's pool even after partitioning the declarations.
    const OPERATION: &str = "-left() / inside(d)";
    const DIVISOR: &str = "inside(d)";
    let source = concat!(
        "fn leaf() -> Int\n  1\nend\n",
        "fn first(a: Int, b: Int) -> Int\n  a\nend\n",
        "fn left() -> Int effects [stdio]\n  stdio::print(\"left|\")\n  1\nend\n",
        "fn inside(d: Int) -> Int effects [stdio]\n  stdio::print(\"inside|\")\n  d\nend\n",
        "fn finish() -> Int effects [stdio]\n  stdio::print(\"finish|\")\n  1\nend\n",
        "fn later() -> Int effects [stdio]\n  stdio::print(\"later|\")\n  1\nend\n",
        "fn wide(a: Int, b: Int, c: Int, e: Int, d: Int) -> Int effects [stdio]\n",
        "  finish()\n  later()\n  -left() / inside(d)\nend\n",
        "pub fn main(d: Int) -> () effects [stdio]\n",
        "  defer stdio::print(\"cleanup|\")\n  stdio::print(\"before|\")\n",
        "  stdio::print(int_to_string(wide(1, 1, 1, 1, d)))\n  stdio::print(\"|after|\")\nend\n",
    );
    let ir = quotient_of_call_trees(source);
    let program = generate_classfiles_with_entry_arg_types(&ir, "main", &[EntryArgType::Int]);
    let root = temp_dir("division-with-call-trees");
    write_direct_call_program(&root, program);
    // Full verification reads the serialized constant pools and Code
    // attributes, including those linked during split-class preparation.
    let trace = root.join("runtime-errors.tsv");
    let location =
        DivisionLocation::new(source, source.find(OPERATION).unwrap(), OPERATION, DIVISOR);
    let human = location.human();
    for (name, arg, expected) in [
        (
            "nonzero",
            "1",
            (0, "before|left|inside|finish|later|-1|after|cleanup|", ""),
        ),
        (
            "zero",
            "0",
            (1, "before|left|inside|finish|cleanup|", human.as_str()),
        ),
    ] {
        let output = run_joint_capacity_case(&root, &trace, name, &[arg]);
        assert_long_quotient_result(name, &output, expected);
    }
    location.assert_trace(&trace);
    let _ = fs::remove_dir_all(root);
}

fn quotient_of_call_trees(source: &str) -> TypedProgram {
    // 50 right operands and 21,789 calls, including the negated left operand.
    // The remaining 21,788 calls are divided among odd-sized binary trees.
    let mut ir = lower_to_ir(source);
    let entry = ir.functions.pop().unwrap();
    let mut wide = ir.functions.pop().unwrap();
    let [finish, later, division] = wide.body.statements.as_slice() else {
        panic!("expected two call seeds and the quotient");
    };
    let (
        IrStmtKind::Expr { value: finish },
        IrStmtKind::Expr { value: later },
        IrStmtKind::Return { value: seed },
    ) = (&finish.kind, &later.kind, &division.kind)
    else {
        panic!("expected call expressions and a division return");
    };
    let IrExprKind::Binary { left, right, .. } = &seed.kind else {
        panic!("expected a division seed");
    };
    let mut tree = (**left).clone();
    let [leaf, first, ..] = ir.functions.as_slice() else {
        panic!("expected callee templates");
    };
    let mut calls = CallTreeFixture {
        functions: Vec::new(),
        leaf,
        first,
    };
    for chunk in 0..50 {
        // Give the observable first tree the most reclaimable code. The
        // remaining counts keep the caller at the original code boundary.
        let leaves = match chunk {
            0 => 221,
            1..=16 => 219,
            _ => 218,
        };
        let rhs = calls.tree(right, 0, leaves, &mut |calls, leaf| {
            let witness = match (chunk, leaf) {
                (0, 0) => right,
                (0, last) if last + 1 == leaves => finish,
                (1, 0) => later,
                _ => return calls.call(right, calls.leaf, Vec::new()),
            };
            IrExpr {
                span: right.span.clone(),
                ..witness.clone()
            }
        });
        tree = quotient(seed, tree, rhs);
    }
    wide.body.statements = vec![IrStmt {
        kind: IrStmtKind::Return { value: tree },
        ..division.clone()
    }];
    ir.functions.extend(calls.functions);
    ir.functions.extend([wide, entry]);
    ir
}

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
    let IrExprKind::Binary { left, right, .. } = &value.kind else {
        panic!("expected a division seed");
    };
    let [one, pick, ..] = ir.functions.as_slice() else {
        panic!("expected callee templates");
    };
    let mut functions = Vec::new();
    let negated_call = |functions: &mut Vec<_>| IrExpr {
        kind: IrExprKind::Prefix {
            op: veln_ast::PrefixOp::Negate,
            expr: Box::new(distinct_call(right, functions, one, Vec::new())),
        },
        ..(**left).clone()
    };
    let mut tree = negated_call(&mut functions);
    for arity in [26, 25, 25, 25, 25] {
        let mut last = pick.clone();
        last.params.truncate(arity);
        let head = IrExpr {
            kind: IrExprKind::Binary {
                op: veln_ast::BinaryOp::Add,
                left: Box::new(negated_call(&mut functions)),
                right: Box::new(distinct_call(right, &mut functions, one, Vec::new())),
            },
            ..(**right).clone()
        };
        let rhs = wide_call_chain(right, &mut functions, one, [pick, &last], head);
        tree = quotient(value, tree, rhs);
    }
    for _ in 0..45 {
        let rhs = distinct_call(right, &mut functions, one, Vec::new());
        tree = quotient(value, tree, rhs);
    }
    *value = tree;
    ir.functions.extend(functions);
    ir.functions.extend([wide, entry]);
    ir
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
    let params = integer_parameters(63);
    let mut ir = lower_to_ir(&format!(
        "let mv0: Int = 1\nlet mv1: Int = 1\n\
         fn one() -> Int\n  1\nend\n\
         fn first({params}) -> Int\n  p0\nend\n\
         pub fn main(flag: Bool) -> Int\n\
           if flag\n    if flag\n      mv0\n    else\n      mv1\n    end\n  else\n    one()\n  end\n\
           one() / one()\nend\n"
    ));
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
    // The nested branch prevents moving the chain of calls around it.
    // Leave seven bytes of short-branch displacement in the fixed-width
    // layout; the two wider calls also leave little operand stack room.
    let (mut remaining, mut width) = (3_602, 1);
    let mut head = arms[0].value.clone();
    while remaining > 0 {
        let count = match remaining {
            1_772 => 61,
            1_711 => 62,
            _ => remaining.min(width),
        };
        let mut callee = first.clone();
        callee.params.truncate(count + 1);
        let args = std::iter::once(head)
            .chain((0..count).map(|index| division(&mut calls, index)))
            .collect();
        head = calls.call(tail, &callee, args);
        remaining -= count;
        width = (width + 1).min(60);
    }
    arms[0].value = head;
    arms[1].value.kind = direct_call(calls.functions[0].name.clone());

    // This tree is outside the constrained branch. Leaving it in the caller
    // would need too many fixed-width calls to fit the linked constant pool.
    let mut binary = first.clone();
    binary.params.truncate(2);
    calls.first = &binary;
    let tree = calls.tree(tail, 0, 2_727, &mut division);
    let mut unary = first.clone();
    unary.params.truncate(1);
    *tail = distinct_call(tail, &mut calls.functions, &unary, vec![tree]);
    ir.functions.extend(calls.functions);
    ir.functions.push(entry);
    ir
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

struct CallTreeFixture<'a> {
    functions: Vec<IrFunction>,
    leaf: &'a IrFunction,
    first: &'a IrFunction,
}

impl CallTreeFixture<'_> {
    fn tree(
        &mut self,
        seed: &IrExpr,
        lo: usize,
        hi: usize,
        leaf: &mut impl FnMut(&mut Self, usize) -> IrExpr,
    ) -> IrExpr {
        if hi == lo + 1 {
            return leaf(self, lo);
        }
        let mid = (lo + hi) / 2;
        let left = self.tree(seed, lo, mid, leaf);
        let right = self.tree(seed, mid, hi, leaf);
        self.call(seed, self.first, vec![left, right])
    }

    fn call(&mut self, seed: &IrExpr, function: &IrFunction, args: Vec<IrExpr>) -> IrExpr {
        distinct_call(seed, &mut self.functions, function, args)
    }
}

fn distinct_call(
    seed: &IrExpr,
    functions: &mut Vec<IrFunction>,
    function: &IrFunction,
    args: Vec<IrExpr>,
) -> IrExpr {
    let name = format!("call{}", functions.len());
    functions.push(IrFunction {
        name: name.clone(),
        ..function.clone()
    });
    IrExpr {
        kind: IrExprKind::Call {
            target: IrCallTarget::Function(name),
            args,
        },
        ..seed.clone()
    }
}

fn write_direct_call_program(root: &Path, mut program: JvmProgram) {
    // These fixtures only use direct calls; none can load a function adapter.
    program
        .classes
        .retain(|class| !class.path.starts_with("VelnProgram$fn_"));
    write_jvm_program(root, &program);
}

fn set_last_quotient_span_and_divisor(tree: &mut IrExpr, witness: &IrExpr) {
    let IrExprKind::Binary { left, right, .. } = &mut tree.kind else {
        panic!("expected a generated division");
    };
    if matches!(right.kind, IrExprKind::Binary { .. }) {
        set_last_quotient_span_and_divisor(right, witness);
    } else {
        let IrExprKind::Binary {
            left: start,
            right: divisor,
            ..
        } = &witness.kind
        else {
            panic!("expected witness division");
        };
        left.span = start.span.clone();
        *right = divisor.clone();
        tree.span = witness.span.clone();
    }
}

fn quotient_tree(
    seed: &IrExpr,
    lo: usize,
    hi: usize,
    leaf: &impl Fn(usize, &mut IrExpr),
) -> IrExpr {
    if hi == lo + 1 {
        let IrExprKind::Binary { left, .. } = &seed.kind else {
            panic!("expected a division seed");
        };
        let mut value = (**left).clone();
        leaf(lo, &mut value);
        return value;
    }
    let mid = (lo + hi) / 2;
    quotient(
        seed,
        quotient_tree(seed, lo, mid, leaf),
        quotient_tree(seed, mid, hi, leaf),
    )
}

fn quotient(seed: &IrExpr, left: IrExpr, right: IrExpr) -> IrExpr {
    IrExpr {
        kind: IrExprKind::Binary {
            op: veln_ast::BinaryOp::Divide,
            left: Box::new(left),
            right: Box::new(right),
        },
        ..seed.clone()
    }
}

fn direct_call(name: String) -> IrExprKind {
    IrExprKind::Call {
        target: IrCallTarget::Function(name),
        args: Vec::new(),
    }
}
