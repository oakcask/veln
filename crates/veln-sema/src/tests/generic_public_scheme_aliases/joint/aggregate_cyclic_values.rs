use super::*;

#[test]
fn transported_aggregate_callback_cycles_keep_occurrence_and_shape_scoped_evidence() {
    for callee in ["consume", "sink", "local"] {
        for (ty, value) in [
            ("{cb: CALLBACK}", "{cb: callback}"),
            ("Vec<CALLBACK>", "[callback]"),
            ("{items: Vec<{cb: CALLBACK}>}", "{items: [{cb: callback}]}"),
        ] {
            for argument in ["value", "holder.value"] {
                for reverse in [false, true] {
                    for accepted in [false, true] {
                        let callback_type = if accepted {
                            "fn() -> Int effects [Other, net]"
                        } else {
                            "fn() -> Int effects [Other]"
                        };
                        let ty = ty.replace("CALLBACK", callback_type);
                        let wrapper = format!(
                            "fn wrapper() -> Int\n let local = ((sink))\n let value = {value}\n let holder = {{value: value}}\n {callee}<{ty}>({argument})\n 1\nend\n"
                        );
                        let callback = "fn callback() -> Int\n wrapper()\nend\n";
                        let source = format!(
                            "pub effect Other\n value() -> Int\nend\nfn consume<T, effect E>(x: T) -> T effects [net]\n x\nend\npub fn sink = consume\n{}{}pub fn caller() -> Int{}\n wrapper()\nend\n",
                            if reverse { wrapper.as_str() } else { callback },
                            if reverse { callback } else { wrapper.as_str() },
                            if accepted { " effects [net]" } else { "" },
                        );
                        let (module, diagnostics) = analyze(&source);
                        assert_eq!(
                            diagnostics.len(),
                            usize::from(!accepted),
                            "{source}\n{diagnostics:#?}"
                        );
                        if !accepted {
                            assert_eq!(diagnostics[0].id, "type.mismatch");
                            let span = diagnostics[0].span.as_ref().unwrap();
                            assert_eq!(&source[span.start.offset..span.end.offset], argument);
                        }
                        let environment = TypeEnvironment::from_module(&module);
                        for name in ["wrapper", "callback", "caller"] {
                            let signature = environment.function(name).unwrap();
                            assert_eq!(signature.return_type, Type::int());
                            assert_eq!(
                                signature.effects.iter().any(|e| e == "net"),
                                accepted,
                                "{name}: {source}"
                            );
                        }
                        let checked = facts(&module, "wrapper");
                        assert_eq!(checked.generic.len(), usize::from(accepted));
                    }
                }
            }
        }
    }
}
