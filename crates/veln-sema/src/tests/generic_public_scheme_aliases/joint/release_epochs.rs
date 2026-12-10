use super::*;

#[test]
fn release_epochs_keep_independent_admission_with_contravariant_callbacks() {
    // The negative pair in c can be accepted independently of the conflicting
    // contravariant consumers. Its net must not spread through rejected calls,
    // and keeping those conflicts must not suppress c's accepted invocation.
    for reverse in [false, true] {
        for omitted_results in [false, true] {
            let bodies = [
                "fn a() -> Int\n d()\n let mb = make(b)\n positive(mb)\nend\n",
                "fn b() -> Int\n let ma = make(a)\n mixed(ma, c)\n negative(d)\nend\n",
                "fn c() -> Int\n c()\n negative_pair(a, d)\nend\n",
                "fn d() -> Int\n negative(b)\nend\n",
            ];
            let bodies = if reverse {
                bodies.into_iter().rev().collect::<String>()
            } else {
                bodies.concat()
            };
            let bodies = if omitted_results {
                bodies.replace("() -> Int", "()")
            } else {
                bodies
            };
            let source = format!(
                "fn discard<T>(value: T) -> ()\n ()\nend\n\
                 fn make<T>(value: T) -> fn(T) -> ()\n discard\nend\n\
                 fn negative(f: fn() -> Int) -> Int effects [net]\n 1\nend\n\
                 fn negative_pair(f: fn() -> Int, g: fn() -> Int) -> Int effects [net]\n 1\nend\n\
                 fn positive(f: fn(fn() -> Int effects [net]) -> ()) -> Int effects [net]\n 1\nend\n\
                 fn mixed(f: fn(fn() -> Int effects [net]) -> (), g: fn() -> Int) -> Int effects [net]\n 1\nend\n{bodies}"
            );
            let (module, diagnostics) = analyze(&source);
            assert_eq!(diagnostics.len(), 5, "{source}\n{diagnostics:#?}");
            assert!(
                diagnostics.iter().all(|d| d.id == "type.mismatch"),
                "{source}\n{diagnostics:#?}"
            );
            let environment = TypeEnvironment::from_module(&module);
            for name in ["a", "b", "d"] {
                assert!(
                    environment.function(name).unwrap().effects.is_empty(),
                    "{name}: {source}"
                );
            }
            assert_eq!(
                environment.function("c").unwrap().effects,
                ["net"],
                "{source}"
            );
        }
    }
}
