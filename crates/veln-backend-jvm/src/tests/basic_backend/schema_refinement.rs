use super::*;

#[test]
fn schema_refinement_validation_preserves_values_and_reports_first_mismatch() {
    let ir = lower_to_ir(concat!(
        "type State\n",
        "  Connected(value: Int)\n",
        "  Closing(value: Int)\n",
        "  Closed(value: Int)\n",
        "end\n",
        "schema Child\n",
        "  first: State::Connected | State::Closing\n",
        "end\n",
        "schema ConnectedPacket\n",
        "  child: Child\n",
        "  nested: {detail: {z_first: State::Connected, a_second: State::Connected}}\n",
        "  second: State::Connected\n",
        "end\n",
        "fn check(packet: {child: {first: State}, nested: {detail: {z_first: State, a_second: State}}, second: State}, base: ByteOffset) -> Result<{child: {first: State::Connected | State::Closing}, nested: {detail: {z_first: State::Connected, a_second: State::Connected}}, second: State::Connected}, DecodeError>\n",
        "  validate ConnectedPacket from packet at base\n",
        "end\n",
        "fn observe_value(packet: {child: {first: State}, nested: {detail: {z_first: State, a_second: State}}, second: State}) -> {child: {first: State}, nested: {detail: {z_first: State, a_second: State}}, second: State} effects [stdio]\n",
        "  stdio::println(\"value\")\n",
        "  packet\n",
        "end\n",
        "fn observe_offset(base: ByteOffset) -> ByteOffset effects [stdio]\n",
        "  stdio::println(\"offset\")\n",
        "  base\n",
        "end\n",
        "fn print_result(result: Result<{child: {first: State::Connected | State::Closing}, nested: {detail: {z_first: State::Connected, a_second: State::Connected}}, second: State::Connected}, DecodeError>) -> () effects [stdio]\n",
        "  match result\n",
        "    Ok(packet) => match packet.child.first\n",
        "      Connected(value) => stdio::println(string::concat(\"ok:\", int_to_string(value)))\n",
        "      Closing(value) => stdio::println(string::concat(\"ok:\", int_to_string(value)))\n",
        "    end\n",
        "    Err(WithReason(id, carried, path, reason)) => begin\n",
        "      stdio::println(id)\n",
        "      stdio::println(int_to_string(byte_offset_to_int(carried)))\n",
        "      stdio::println(path)\n",
        "      stdio::println(reason)\n",
        "    end\n",
        "    Err(WithoutReason(id, carried, path)) => begin\n",
        "      stdio::println(id)\n",
        "      stdio::println(int_to_string(byte_offset_to_int(carried)))\n",
        "      stdio::println(path)\n",
        "    end\n",
        "  end\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let first_offset = byte_offset(7)?\n",
        "  let second_offset = byte_offset(19)?\n",
        "  let third_offset = byte_offset(23)?\n",
        "  let fourth_offset = byte_offset(29)?\n",
        "  let ordered = validate ConnectedPacket from observe_value({child: {first: Connected(3)}, nested: {detail: {z_first: Connected(4), a_second: Connected(5)}}, second: Connected(6)}) at observe_offset(first_offset)\n",
        "  print_result(ordered)\n",
        "  print_result(check({child: {first: Closed(11)}, nested: {detail: {z_first: Closed(12), a_second: Closed(13)}}, second: Closed(14)}, second_offset))\n",
        "  print_result(check({child: {first: Connected(17)}, nested: {detail: {z_first: Closed(19), a_second: Closed(21)}}, second: Closed(23)}, third_offset))\n",
        "  print_result(check({child: {first: Connected(29)}, nested: {detail: {z_first: Connected(31), a_second: Closed(37)}}, second: Closed(41)}, fourth_offset))\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("schema-refinement-validation", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "value\noffset\nok:3\n",
            "schema.variant_refinement_mismatch\n",
            "19\n",
            "/ConnectedPacket/child/first\n",
            "actual variant `Closed`; expected one of `Connected, Closing`\n",
            "schema.variant_refinement_mismatch\n",
            "23\n",
            "/ConnectedPacket/nested/detail/z_first\n",
            "actual variant `Closed`; expected one of `Connected`\n",
            "schema.variant_refinement_mismatch\n",
            "29\n",
            "/ConnectedPacket/nested/detail/a_second\n",
            "actual variant `Closed`; expected one of `Connected`\n",
        )
    );
}

#[test]
fn schema_refinement_validation_executes_source_adt_payload_plan() {
    let ir = lower_to_ir(concat!(
        "type State\n  Connected\n  Closed\nend\n",
        "type Box<A>\n  Boxed(A)\n  Empty\nend\n",
        "schema Packet\n  item: Box<State::Connected>\nend\n",
        "fn print_result(result: Result<{item: Box<State::Connected>}, DecodeError>) -> () effects [stdio]\n",
        "  match result\n",
        "    Ok(_) => stdio::println(\"ok\")\n",
        "    Err(WithReason(id, carried, path, _)) => begin\n",
        "      stdio::println(id)\n",
        "      stdio::println(int_to_string(byte_offset_to_int(carried)))\n",
        "      stdio::println(path)\n",
        "    end\n",
        "    Err(_) => stdio::println(\"unexpected\")\n",
        "  end\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let offset = byte_offset(47)?\n",
        "  let accepted: {item: Box<State>} = {item: Boxed(Connected)}\n",
        "  let rejected: {item: Box<State>} = {item: Boxed(Closed)}\n",
        "  let absent: {item: Box<State>} = {item: Empty}\n",
        "  print_result(validate Packet from accepted at offset)\n",
        "  print_result(validate Packet from rejected at offset)\n",
        "  print_result(validate Packet from absent at offset)\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) =
        run_jvm_program_when_java_is_available("schema-refinement-source-adt", &program, &[])
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "ok\n",
            "schema.variant_refinement_mismatch\n",
            "47\n",
            "/Packet/item/Boxed/0\n",
            "ok\n",
        )
    );
}

#[test]
fn schema_refinement_validation_executes_regular_recursive_source_adt_plans() {
    let ir = lower_to_ir(concat!(
        "type State\n  Connected\n  Closed\nend\n",
        "type Direct<A>\n  DNext(value: Direct<A>)\n  DValue(value: A)\nend\n",
        "type Left<A>\n  LNext(value: Right<A>)\n  LValue(value: A)\nend\n",
        "type Right<A>\n  RBack(value: Left<A>)\nend\n",
        "schema Packet\n",
        "  direct: Direct<State::Connected>::DNext\n",
        "  mutual: Left<State::Connected>\n",
        "end\n",
        "fn print_result(result: Result<{direct: Direct<State::Connected>::DNext, mutual: Left<State::Connected>}, DecodeError>) -> () effects [stdio]\n",
        "  match result\n",
        "    Ok(_) => stdio::println(\"ok\")\n",
        "    Err(WithReason(id, carried, path, _)) => begin\n",
        "      stdio::println(id)\n",
        "      stdio::println(int_to_string(byte_offset_to_int(carried)))\n",
        "      stdio::println(path)\n",
        "    end\n",
        "    Err(_) => stdio::println(\"unexpected\")\n",
        "  end\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let offset = byte_offset(53)?\n",
        "  let accepted: {direct: Direct<State>, mutual: Left<State>} = {direct: DNext(DValue(Connected)), mutual: LNext(RBack(LValue(Connected)))}\n",
        "  let root_failure: {direct: Direct<State>, mutual: Left<State>} = {direct: DValue(Connected), mutual: LValue(Connected)}\n",
        "  let direct_failure: {direct: Direct<State>, mutual: Left<State>} = {direct: DNext(DNext(DValue(Closed))), mutual: LValue(Connected)}\n",
        "  let mutual_failure: {direct: Direct<State>, mutual: Left<State>} = {direct: DNext(DValue(Connected)), mutual: LNext(RBack(LNext(RBack(LValue(Closed)))))}\n",
        "  print_result(validate Packet from accepted at offset)\n",
        "  print_result(validate Packet from root_failure at offset)\n",
        "  print_result(validate Packet from direct_failure at offset)\n",
        "  print_result(validate Packet from mutual_failure at offset)\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "schema-refinement-recursive-source-adt",
        &program,
        &[],
    ) else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "ok\n",
            "schema.variant_refinement_mismatch\n",
            "53\n",
            "/Packet/direct\n",
            "schema.variant_refinement_mismatch\n",
            "53\n",
            "/Packet/direct/DNext/value/DNext/value/DValue/value\n",
            "schema.variant_refinement_mismatch\n",
            "53\n",
            "/Packet/mutual/LNext/value/RBack/value/LNext/value/RBack/value/LValue/value\n",
        )
    );
}

#[test]
fn schema_refinement_validation_executes_explicitly_refined_recursive_edges() {
    let ir = lower_to_ir(concat!(
        "type State\n  Connected\n  Closed\nend\n",
        "type Node<A>\n  Next(state: A, next: Option<Node<A>::Next>)\n  End\nend\n",
        "schema Packet\n  item: Node<State::Connected>::Next\nend\n",
        "fn print_result(result: Result<{item: Node<State::Connected>::Next}, DecodeError>) -> () effects [stdio]\n",
        "  match result\n",
        "    Ok(_) => stdio::println(\"ok\")\n",
        "    Err(WithReason(id, carried, path, _)) => begin\n",
        "      stdio::println(id)\n",
        "      stdio::println(int_to_string(byte_offset_to_int(carried)))\n",
        "      stdio::println(path)\n",
        "    end\n",
        "    Err(_) => stdio::println(\"unexpected\")\n",
        "  end\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let offset = byte_offset(61)?\n",
        "  let accepted: {item: Node<State>} = {item: Next(Connected, Some(Next(Connected, None)))}\n",
        "  let rejected: {item: Node<State>} = {item: Next(Connected, Some(Next(Closed, None)))}\n",
        "  print_result(validate Packet from accepted at offset)\n",
        "  print_result(validate Packet from rejected at offset)\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "schema-refinement-explicit-recursive-edge",
        &program,
        &[],
    ) else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "ok\n",
            "schema.variant_refinement_mismatch\n",
            "61\n",
            "/Packet/item/Next/next/Next/state\n",
        )
    );
}

#[test]
fn schema_refinement_validation_executes_finite_nested_generic_instantiations() {
    let ir = lower_to_ir(concat!(
        "type State\n  Connected\n  Closed\nend\n",
        "type Box<A>\n  Boxed(value: A)\nend\n",
        "schema Packet\n  item: Box<Box<State::Connected>>\nend\n",
        "fn print_result(result: Result<{item: Box<Box<State::Connected>>}, DecodeError>) -> () effects [stdio]\n",
        "  match result\n",
        "    Ok(_) => stdio::println(\"ok\")\n",
        "    Err(WithReason(id, _, path, _)) => begin\n",
        "      stdio::println(id)\n",
        "      stdio::println(path)\n",
        "    end\n",
        "    Err(_) => stdio::println(\"unexpected\")\n",
        "  end\n",
        "end\n",
        "pub fn main() -> Result<(), String> effects [stdio]\n",
        "  let accepted: {item: Box<Box<State>>} = {item: Boxed(Boxed(Connected))}\n",
        "  let rejected: {item: Box<Box<State>>} = {item: Boxed(Boxed(Closed))}\n",
        "  print_result(validate Packet from accepted at byte_offset(0)?)\n",
        "  print_result(validate Packet from rejected at byte_offset(0)?)\n",
        "  Ok(())\n",
        "end\n",
    ));
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "schema-refinement-finite-nested-generic-instantiations",
        &program,
        &[],
    ) else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "ok\n",
            "schema.variant_refinement_mismatch\n",
            "/Packet/item/Boxed/value/Boxed/value\n",
        )
    );
}

#[test]
fn schema_refinement_validation_executes_imported_recursive_source_adt_plan() {
    let app = SourceFile::new(
        "app.veln",
        concat!(
            "use api\n",
            "schema Packet\n  item: api::Node<api::State::Connected>\nend\n",
            "fn print_result(result: Result<{item: api::Node<api::State::Connected>}, DecodeError>) -> () effects [stdio]\n",
            "  match result\n",
            "    Ok(_) => stdio::println(\"ok\")\n",
            "    Err(WithReason(id, _, path, _)) => begin\n",
            "      stdio::println(id)\n",
            "      stdio::println(path)\n",
            "    end\n",
            "    Err(_) => stdio::println(\"unexpected\")\n",
            "  end\n",
            "end\n",
            "pub fn main() -> Result<(), String> effects [stdio]\n",
            "  let offset = byte_offset(67)?\n",
            "  let accepted: {item: api::Node<api::State>} = {item: api::Next(api::Value(api::Connected))}\n",
            "  let rejected: {item: api::Node<api::State>} = {item: api::Next(api::Next(api::Value(api::Closed)))}\n",
            "  print_result(validate Packet from accepted at offset)\n",
            "  print_result(validate Packet from rejected at offset)\n",
            "  Ok(())\n",
            "end\n",
        ),
    );
    let api = SourceFile::new(
        "api.veln",
        concat!(
            "pub type State\n  pub Connected\n  pub Closed\nend\n",
            "pub type Node<A>\n  pub Next(value: Node<A>)\n  pub Value(value: A)\nend\n",
        ),
    );
    let analysis = analyze_project(
        Project {
            root: std::path::PathBuf::new(),
            files: vec![app, api],
            manifest: None,
        },
        DoctestMode::Exclude,
    );
    let diagnostics = analysis.checked_diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let lowered = analysis
        .lower_reachable_entry("main", FunctionKind::Function)
        .lowered;
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let ir = lowered
        .ir
        .expect("imported recursive source ADT should lower");
    let program = generate_classfiles_with_entry(&ir, "main");
    let Some(output) = run_jvm_program_when_java_is_available(
        "schema-refinement-imported-recursive-source-adt",
        &program,
        &[],
    ) else {
        return;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        concat!(
            "ok\n",
            "schema.variant_refinement_mismatch\n",
            "/Packet/item/Next/value/Next/value/Value/value\n",
        )
    );
}

#[test]
fn schema_refinement_diamond_metadata_growth_is_bounded_by_shared_plan_nodes() {
    let n10 = schema_refinement_diamond_ir(10);
    let n14 = schema_refinement_diamond_ir(14);
    assert_eq!(n10.schema_refinement_validators[0].plan.nodes.len(), 13);
    assert_eq!(n14.schema_refinement_validators[0].plan.nodes.len(), 17);

    let n10_footprint = crate::classfile::function_code_footprint(&n10, "check");
    let n14_footprint = crate::classfile::function_code_footprint(&n14, "check");
    assert!(
        n14_footprint < n10_footprint * 2,
        "shared graph metadata should grow linearly: N10={n10_footprint}, N14={n14_footprint}"
    );
    generate_classfiles_with_entry(&n14, "main");
}

fn schema_refinement_diamond_ir(depth: usize) -> TypedProgram {
    let mut source =
        String::from("type State\n  Connected\n  Closed\nend\ntype N0<A>\n  Leaf(value: A)\nend\n");
    for level in 1..=depth {
        source.push_str(&format!(
            "type N{level}<A>\n  Left(value: N{}<A>)\n  Right(value: N{}<A>)\nend\n",
            level - 1,
            level - 1,
        ));
    }
    source.push_str(&format!(
        "schema Packet\n  item: N{depth}<State::Connected>\nend\nfn check(value: {{item: N{depth}<State>}}, base: ByteOffset) -> Result<{{item: N{depth}<State::Connected>}}, DecodeError>\n  validate Packet from value at base\nend\npub fn main() -> ()\n  ()\nend\n"
    ));
    lower_to_ir(&source)
}
#[test]
fn bytecode_backend_schema_encode_step_calls_match_runtime_metadata_contract() {
    for budgeted in [false, true] {
        let mut ir = lower_to_ir(concat!(
            "schema PacketWire\n",
            "  format binary\n",
            "\n",
            "  value: UInt8\n",
            "end\n",
            "\n",
            "fn encode_budget() -> ByteCount\n",
            "  match byte_count(1)\n",
            "    Ok(value) => value\n",
            "    Err(_) => encode_budget()\n",
            "  end\n",
            "end\n",
            "\n",
            "pub fn main() -> Result<ByteChunk, EncodeError>\n",
            "  encode PacketWire from {value: 7}\n",
            "end\n",
        ));
        let budget_type = ir
            .functions
            .iter()
            .find(|function| function.name == "encode_budget")
            .map(|function| function.return_type.clone())
            .expect("budget helper should be lowered");
        let function = ir
            .functions
            .iter_mut()
            .find(|function| function.name == "main")
            .expect("main should be lowered");
        let value = function
            .body
            .iter_mut()
            .find_map(|statement| match &mut statement.kind {
                IrStmtKind::Return { value } => Some(value),
                _ => None,
            })
            .expect("main should return the schema encode call");
        let IrExprKind::Call { target, args } = &mut value.kind else {
            panic!("main should return a call");
        };
        assert!(matches!(target, IrCallTarget::SchemaEncode(name) if name == "PacketWire"));
        *target = IrCallTarget::SchemaEncodeStep("PacketWire".to_string());
        if budgeted {
            let node_id = value.node_id;
            let span = value.span.clone();
            args.push(IrExpr {
                node_id,
                ty: budget_type,
                kind: IrExprKind::Call {
                    target: IrCallTarget::Function("encode_budget".to_string()),
                    args: Vec::new(),
                },
                span,
            });
        }

        let program = generate_classfiles_with_entry(&ir, "main");
        let case = if budgeted {
            "schema-encode-step-budgeted"
        } else {
            "schema-encode-step"
        };
        let Some(output) = run_jvm_program_when_java_is_available(case, &program, &[]) else {
            return;
        };

        assert!(
            output.status.success(),
            "{case}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{case}");
    }
}
