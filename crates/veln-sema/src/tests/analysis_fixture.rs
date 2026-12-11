use super::*;
use crate::types::TypeEnvironment;

// Assertions about one scenario consume one semantic snapshot, rather than
// rebuilding coupled private type/effect inference for every function or fact.
pub(in crate::tests) struct Fixture {
    module: SurfaceModule,
    pub(in crate::tests) environment: TypeEnvironment,
    checked: crate::semantic_model::CheckedCallTypes,
    empty: crate::semantic_model::FunctionCallTypes,
}

impl std::ops::Deref for Fixture {
    type Target = SurfaceModule;

    fn deref(&self) -> &Self::Target {
        &self.module
    }
}

pub(in crate::tests) fn analyze(text: &str) -> (Fixture, Vec<Diagnostic>) {
    let parsed = parse(&SourceFile::new("main.veln", text));
    assert!(parsed.diagnostics.is_empty(), "{:#?}", parsed.diagnostics);
    from_module(lower_surface_ast(&parsed.tree))
}

pub(in crate::tests) fn from_module(module: SurfaceModule) -> (Fixture, Vec<Diagnostic>) {
    let environment = TypeEnvironment::from_module(&module);
    let (diagnostics, checked) =
        crate::pipeline::analyze_surface_module_with_facts_for_test(&module, &environment);
    (
        Fixture {
            module,
            environment,
            checked,
            empty: Default::default(),
        },
        diagnostics,
    )
}

pub(in crate::tests) fn facts<'a>(
    fixture: &'a Fixture,
    name: &str,
) -> &'a crate::semantic_model::FunctionCallTypes {
    let function = fixture
        .module
        .functions
        .iter()
        .find(|function| function.name.as_deref() == Some(name))
        .unwrap();
    let key = (
        function.package_name.clone(),
        function.module_name.clone(),
        name.to_owned(),
    );
    fixture.checked.get(&key).unwrap_or(&fixture.empty)
}

pub(in crate::tests) fn assert_effects(fixture: &Fixture, expected: &[&str], source: &str) {
    let mut actual = fixture
        .environment
        .function("wrapper")
        .unwrap()
        .effects
        .clone();
    actual.sort();
    assert_eq!(actual, expected, "{source}");
}
