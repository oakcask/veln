use super::*;

// Module data admission is independent of private function inference: its
// restricted initializers cannot call functions. Reuse the module-value checker
// once, on demand, rather than treating a declaration annotation as proof that
// an invalid initializer or its dependents are available. Never recheck argument
// bodies or rebuild a TypeEnvironment in an individual argument query.
pub(crate) struct EffectModuleValues<'a> {
    module: &'a SurfaceModule,
    declarations: &'a TypeEnvironment,
    checked: std::cell::OnceCell<TypeEnvironment>,
}

impl<'a> EffectModuleValues<'a> {
    pub(in crate::types) fn new(
        module: &'a SurfaceModule,
        declarations: &'a TypeEnvironment,
    ) -> Self {
        Self {
            module,
            declarations,
            checked: std::cell::OnceCell::new(),
        }
    }

    pub(crate) fn module_value_path_in_owner(
        &self,
        segments: &[String],
        current_module: Option<&str>,
        current_package: Option<&str>,
    ) -> ModuleValueLookup<'_> {
        let declared =
            self.declarations
                .module_value_path_in_owner(segments, current_module, current_package);
        if matches!(declared, ModuleValueLookup::Missing) || self.module.module_values.is_empty() {
            return declared;
        }
        let checked = self.checked.get_or_init(|| {
            let mut environment = self.declarations.clone();
            crate::analysis::check_module_values(
                self.module,
                &mut environment,
                &mut crate::analysis::VariantDiagnosticInterner::default(),
            );
            environment
        });
        checked.module_value_path_in_owner(segments, current_module, current_package)
    }
}
