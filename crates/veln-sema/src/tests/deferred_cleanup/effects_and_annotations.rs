use super::*;

#[test]
fn cleanup_region_effects_contribute_to_the_enclosing_function() {
    for body in [
        concat!(
            "  defer\n",
            "    perform Log::write()\n",
            "  end\n",
            "  ()\n"
        ),
        concat!(
            "  let value: Int = begin\n",
            "    perform Log::write()\n",
            "    1\n",
            "  end\n",
            "  ()\n",
        ),
    ] {
        let diagnostics = diagnostics_for(&format!(
            "effect Log\n  write() -> ()\nend\npub fn main() -> ()\n{body}end\n"
        ));

        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.id == "effect.missing_public"),
            "{diagnostics:#?}"
        );
    }
}

#[test]
fn handler_begin_cleanup_region_collects_direct_and_dependent_effects() {
    let diagnostics = diagnostics_for(concat!(
        "effect Ask\n",
        "  value() -> ()\n",
        "end\n",
        "effect Log\n",
        "  write() -> ()\n",
        "end\n",
        "effect Audit\n",
        "  record() -> ()\n",
        "end\n",
        "fn audit() -> ()\n",
        "  perform Audit::record()\n",
        "end\n",
        "pub handler ask() for Ask\n",
        "  value() => begin\n",
        "    perform Log::write()\n",
        "    audit()\n",
        "  end\n",
        "end\n",
    ));

    let missing_effects = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "handler.missing_public_effect")
        .map(|diagnostic| diagnostic.message.as_str())
        .collect::<Vec<_>>();
    assert!(
        missing_effects
            .iter()
            .any(|message| message.contains("`Log`")),
        "{diagnostics:#?}"
    );
    assert!(
        missing_effects
            .iter()
            .any(|message| message.contains("`Audit`")),
        "{diagnostics:#?}"
    );
}

#[test]
fn handled_begin_effect_does_not_escape_through_private_function_inference() {
    let diagnostics = diagnostics_for(concat!(
        "effect Ask\n",
        "  value() -> Int\n",
        "end\n",
        "handler answer() for Ask\n",
        "  value() => 1\n",
        "end\n",
        "fn handled() -> Int\n",
        "  handle begin\n",
        "    perform Ask::value()\n",
        "  end with answer()\n",
        "end\n",
        "pub fn main() -> Int\n",
        "  handled()\n",
        "end\n",
    ));

    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn schema_annotation_boundaries_cover_nested_cleanup_regions_and_handler_clauses() {
    let diagnostics = diagnostics_for(concat!(
        "schema Packet\n",
        "  value: Int\n",
        "end\n",
        "effect Ask\n",
        "  value() -> ()\n",
        "end\n",
        "fn main() -> ()\n",
        "  let direct: Packet = ()\n",
        "  let begun: () = begin\n",
        "    let in_begin: Packet = ()\n",
        "    ()\n",
        "  end\n",
        "  defer\n",
        "    let in_defer: Packet = ()\n",
        "    let nested: () = begin\n",
        "      let deeply_nested: Packet = ()\n",
        "      ()\n",
        "    end\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
        "handler ask() for Ask\n",
        "  value() => begin\n",
        "    let in_handler: Packet = ()\n",
        "    ()\n",
        "  end\n",
        "end\n",
    ));

    let boundary_diagnostics = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "type.schema_reference")
        .collect::<Vec<_>>();
    assert_eq!(boundary_diagnostics.len(), 5, "{diagnostics:#?}");
    assert!(boundary_diagnostics.iter().all(|diagnostic| {
        let details = diagnostic.details.to_json();
        details.contains("\"schema\":\"Packet\"")
            && details.contains("\"use_kind\":\"local_annotation\"")
    }));
}

#[test]
fn schema_primitive_annotation_boundaries_match_across_cleanup_regions() {
    let diagnostics = diagnostics_for(concat!(
        "fn main() -> ()\n",
        "  let direct_exact: UInt16be = ()\n",
        "  let direct_lower: uint24be = ()\n",
        "  let begun: () = begin\n",
        "    let begin_exact: UInt16be = ()\n",
        "    let begin_lower: uint24be = ()\n",
        "    ()\n",
        "  end\n",
        "  defer\n",
        "    let defer_exact: UInt16be = ()\n",
        "    let defer_lower: uint24be = ()\n",
        "    ()\n",
        "  end\n",
        "  ()\n",
        "end\n",
    ));

    let exact_boundaries = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "schema.exact_width_primitive")
        .collect::<Vec<_>>();
    assert_eq!(exact_boundaries.len(), 3, "{diagnostics:#?}");
    assert!(exact_boundaries.iter().all(|diagnostic| {
        diagnostic
            .details
            .to_json()
            .contains("\"reason\":\"local_annotation\"")
    }));

    let lowercase_boundaries = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.id == "schema.lowercase_primitive")
        .collect::<Vec<_>>();
    assert_eq!(lowercase_boundaries.len(), 3, "{diagnostics:#?}");
    assert!(lowercase_boundaries.iter().all(|diagnostic| {
        diagnostic
            .details
            .to_json()
            .contains("\"reason\":\"local_annotation\"")
    }));
}
