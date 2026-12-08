use super::*;

#[test]
fn public_generic_alias_chains_retain_only_reached_edges_and_terminal_body() {
    for reverse in [false, true] {
        for count in [32, 64, 128] {
            let mut aliases = (0..count)
                .map(|index| {
                    let target = if index + 1 == count {
                        "identity".into()
                    } else {
                        format!("alias{}", index + 1)
                    };
                    format!("pub fn alias{index} = {target}\n")
                })
                .collect::<Vec<_>>();
            if reverse {
                aliases.reverse();
            }
            let source = format!(
                "mod app\n{}fn identity<T>(value: T) -> T\n value\nend\npub fn unused = missing\npub fn cycle = cycle\npub fn main() -> Int\n alias0<Int>(1)\nend\n",
                aliases.concat()
            );
            let start = std::time::Instant::now();
            let module = lower(&source);
            let parse_lower_time = start.elapsed();
            let start = std::time::Instant::now();
            reachability_counters::reset();
            let reachable = reachable_entry_module(&module, "main", FunctionKind::Function);
            eprintln!(
                "reachable public aliases reverse={reverse} n={count}: parse/lower={parse_lower_time:?} reachable={:?}",
                start.elapsed()
            );
            assert_eq!(
                reachable_function_names(&reachable),
                [("app", "identity"), ("app", "main")]
            );
            assert_eq!(reachable.aliases.len(), count);
            assert!(
                reachable.aliases.iter().all(|alias| alias
                    .name
                    .as_deref()
                    .unwrap()
                    .starts_with("alias"))
            );
            assert_eq!(reachability_counters::snapshot().2, 2);
        }
    }
}
