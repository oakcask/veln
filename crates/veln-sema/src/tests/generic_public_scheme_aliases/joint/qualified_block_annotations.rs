use super::*;

#[test]
fn qualified_generic_block_annotations_keep_accepted_joint_invocation_effects() {
    for local in [false, true] {
        for annotated in [false, true] {
            for written in [false, true] {
                let callee = if local { "local" } else { "renamed" };
                let source = format!(
                    "use api\nfn consume<T, effect E>(x: T) -> T effects [stdio]\n\
                     stdio::println(\"called\")\n x\nend\npub fn renamed = consume\n\
                     pub fn caller() -> Int{}\n let local = renamed\n {callee}<Int>(begin\n\
                     let item{} = api::Item(1)\n 1\n end)\nend\n",
                    if written { " effects [stdio]" } else { "" },
                    if annotated { ": api::Item<Int>" } else { "" }
                );
                let module = merged_modules_with_identities(vec![
                    ("main", SourceFile::new("main.veln", &source)),
                    (
                        "api",
                        SourceFile::new("api.veln", "pub type Item<T>\n pub Item(value: T)\nend\n"),
                    ),
                ]);
                let diagnostics = analyze_surface_module(&module);
                assert_eq!(
                    diagnostics.len(),
                    usize::from(!written),
                    "{source}\n{diagnostics:#?}"
                );
                if !written {
                    assert_eq!(diagnostics[0].id, "effect.missing_public");
                }
                let environment = TypeEnvironment::from_module(&module);
                assert_eq!(environment.function("caller").unwrap().effects, ["stdio"]);
                let checked = facts(&module, "caller");
                assert_eq!(checked.generic.len(), 1, "{source}");
                let instance = checked.generic.values().next().unwrap();
                assert_eq!(instance.target_name, "consume");
                assert_eq!(instance.params.as_slice(), &[Type::int()]);
                assert_eq!(instance.result, Type::int());
                if written {
                    let lowered = lower_checked_surface_module(&module);
                    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
                    assert!(lowered.core.is_some() && lowered.ir.is_some());
                }
            }
        }
    }
}
