use super::*;
use veln_core::CheckedProgram;
use veln_source::SourceFile;

fn entry_with_colliding_core_function(
    source: &str,
    other_effects: &[&str],
) -> (SurfaceModule, CheckedProgram) {
    let parsed = veln_syntax::parse(&SourceFile::new("main.veln", source));
    assert!(parsed.diagnostics.is_empty());
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    let lowered = veln_sema::lower_checked_surface_module(&module);
    assert!(lowered.diagnostics.is_empty(), "{:#?}", lowered.diagnostics);
    let mut core = lowered.core.expect("checked core").into_parts();
    let mut other = core.functions[0].clone();
    // IDs are local to each parsed source; a dependency can precede the entry
    // with the same ID but unrelated effects, even with the same source range.
    other.name = "dep::main".to_string();
    other.span.file = SourceFile::new("dep.veln", source).path().clone();
    other.effects = other_effects
        .iter()
        .map(|effect| effect.to_string())
        .collect();
    core.functions.insert(0, other);
    (module, CheckedProgram::new(core))
}

fn retained_effect(module: &SurfaceModule, core: &CheckedProgram) -> Option<Diagnostic> {
    retained_user_effect_diagnostic(
        module,
        Some(core),
        "main",
        RunnableEntryDiagnostic {
            kind: FunctionKind::Function,
            subject: "entry",
            node_kind: "fn",
            boundary: "run_entry",
        },
    )
}

#[test]
fn runnable_entry_ignores_dependency_effects_with_colliding_source_local_ids() {
    let (module, core) =
        entry_with_colliding_core_function("pub fn main() -> ()\n()\nend\n", &["dep::Audit"]);
    assert!(retained_effect(&module, &core).is_none());
}

#[test]
fn runnable_entry_retains_own_effects_despite_a_host_only_id_collision() {
    let (module, core) = entry_with_colliding_core_function(
        "effect Audit\nrecord() -> ()\nend\npub fn main() -> () effects [Audit]\nperform Audit::record()\nend\n",
        &["stdio"],
    );
    let diagnostic = retained_effect(&module, &core).expect("unhandled entry effect");
    assert_eq!(diagnostic.id, "effect.unhandled_user");
    assert!(diagnostic.message.contains("Audit"));
    assert_eq!(diagnostic.span, Some(module.functions[0].span.clone()));
}
