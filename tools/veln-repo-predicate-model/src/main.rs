use veln_repo_predicate_model::workloads::measurements;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let deterministic = match args.as_slice() {
        [] => false,
        [flag] if flag == "--deterministic" => true,
        _ => {
            eprintln!("usage: veln-repo-predicate-model [--deterministic]");
            std::process::exit(2);
        }
    };
    print!("{}", measurements(deterministic));
}
