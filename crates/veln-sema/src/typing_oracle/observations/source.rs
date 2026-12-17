use super::{
    Body, Clause, Declaration, ExternalSignature, Initializer, OwnedSource, PreparedObservation,
    SourceObservation,
};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};
use veln_ast::NodeId;

impl PreparedObservation<'_> {
    pub(super) fn source(&mut self, file: Option<OwnedSource<'_>>) -> SourceObservation {
        let bodies = self.source_bodies(file);
        let clauses = self.source_clauses(file);
        let initializers = self.source_initializers(file);
        let external = if file.is_some() {
            self.referenced_external_signatures(&bodies, &clauses)
        } else {
            Vec::new()
        };
        SourceObservation {
            types: self.types.clone(),
            bodies,
            external,
            clauses,
            initializers,
        }
    }

    fn source_bodies(&mut self, file: Option<OwnedSource<'_>>) -> Vec<(usize, Body)> {
        let indexes = match file {
            Some(file) => self
                .functions_by_file
                .get(&file)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            None => &[],
        };
        let interner = &mut self.interner;
        let observe = |index| {
            Self::body(
                self.module,
                &self.environment,
                &self.declarations,
                interner,
                index,
                file,
            )
        };
        match file {
            Some(_) => indexes.iter().copied().map(observe).collect(),
            None => (0..self.module.functions.len()).map(observe).collect(),
        }
    }

    fn source_clauses(&self, file: Option<OwnedSource<'_>>) -> HashMap<NodeId, Clause> {
        let mut clauses = HashMap::new();
        let observe_handler = |index: usize| {
            let handler = &self.module.handlers[index];
            for clause in &handler.operation_clauses {
                let input = Body {
                    declarations: Arc::clone(&self.declarations),
                    observed_source: file
                        .map(|(path, owner)| (path.clone(), owner.map(str::to_owned))),
                    ..Body::default()
                };
                if let Some(observed) =
                    crate::analysis::observe_clause(handler, clause, &self.environment, input)
                {
                    clauses.insert(clause.node_id, observed);
                }
            }
        };
        if let Some(file) = file {
            if let Some(indexes) = self.handlers_by_file.get(&file) {
                indexes.iter().copied().for_each(observe_handler);
            }
        } else {
            (0..self.module.handlers.len()).for_each(observe_handler);
        }
        clauses
    }

    fn source_initializers(
        &mut self,
        file: Option<OwnedSource<'_>>,
    ) -> HashMap<NodeId, Initializer> {
        let mut initializers = HashMap::new();
        let observe_initializer = |index: usize| {
            let value = &self.module.module_values[index];
            let input = Body::default();
            if let Some(observed) = crate::analysis::observe_initializer(
                value,
                index,
                &self.environment,
                &mut self.interner,
                input,
            ) {
                initializers.insert(value.node_id, observed);
            }
        };
        if let Some(file) = file {
            if let Some(indexes) = self.values_by_file.get(&file) {
                indexes.iter().copied().for_each(observe_initializer);
            }
        } else {
            (0..self.module.module_values.len()).for_each(observe_initializer);
        }
        initializers
    }

    fn referenced_external_signatures(
        &self,
        bodies: &[(usize, Body)],
        clauses: &HashMap<NodeId, Clause>,
    ) -> Vec<ExternalSignature> {
        let external_index = |d| match d {
            Declaration::External(index) => Some(index),
            _ => None,
        };
        let selected: BTreeSet<_> = bodies
            .iter()
            .map(|(_, body)| body)
            .chain(clauses.values().map(|clause| &clause.body))
            .flat_map(|body| {
                body.function_references
                    .values()
                    .copied()
                    .chain(body.decisions.values().filter_map(|d| d.declaration))
                    .filter_map(external_index)
            })
            .collect();
        selected
            .into_iter()
            .filter_map(|index| self.external(index))
            .collect()
    }
}
