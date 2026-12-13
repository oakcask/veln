use std::{fs, process::Command};

#[test]
fn parser_and_sema_smoke_run_isolated_real_workers() {
    let root = std::env::temp_dir().join(format!("veln-fuzz-smoke-{}", std::process::id()));
    for target in ["parser", "sema"] {
        let output = Command::new(env!("CARGO_BIN_EXE_veln-repo-fuzz"))
            .args(["smoke", target, "200", "17"])
            .arg(root.join(target))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let summary = String::from_utf8(output.stdout).unwrap();
        assert!(
            summary.contains(&format!("target={target} seed=17 executed=")),
            "{summary}"
        );
        assert!(
            fs::read_dir(root.join(target)).unwrap().next().is_none(),
            "successful campaigns leave no reproducer"
        );
    }
    fs::remove_dir_all(root).unwrap();
}
