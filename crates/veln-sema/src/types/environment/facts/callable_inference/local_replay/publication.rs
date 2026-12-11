use super::*;

// Lookup spelling is needed only to prune duplicate immutable inputs. The
// dependency graph, not this conservative syntactic set, determines ownership.
fn lookup_names(module: &SurfaceModule, writes: &[usize]) -> BTreeSet<String> {
    fn expr_names(expr: &veln_ast::Expr, names: &mut BTreeSet<String>) {
        if let veln_ast::ExprKind::NamePath { segments, .. } = &expr.kind {
            names.extend(segments.last().cloned());
        }
        expr.for_each_child(&mut |child| expr_names(child, names));
    }
    fn body_names(body: &[veln_ast::BodyLine], names: &mut BTreeSet<String>) {
        for line in body {
            match &line.kind {
                veln_ast::BodyLineKind::Let { expr, .. }
                | veln_ast::BodyLineKind::Expr { expr } => expr_names(expr, names),
                veln_ast::BodyLineKind::Defer { body, .. } => body_names(body, names),
            }
        }
    }
    let mut names = BTreeSet::new();
    for &write in writes {
        let function = &module.functions[write];
        body_names(&function.body, &mut names);
        for contract in &function.contracts {
            names.extend(
                contract
                    .text
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    names
}

impl RegionInputs<'_> {
    pub(super) fn publication_inputs(
        &self,
        writes: &[usize],
        signatures: BTreeSet<usize>,
    ) -> PublicationInputs {
        if self.ownership.publications_by_declaration.is_empty() {
            return PublicationInputs {
                signature_indices: signatures.into_iter().collect(),
                read_aliases: Vec::new(),
                publications: BTreeSet::new(),
            };
        }
        let names = lookup_names(self.module, writes);
        let mut inputs = PublicationInputs {
            signature_indices: Vec::new(),
            read_aliases: Vec::new(),
            publications: BTreeSet::new(),
        };
        for global in signatures {
            let signature = &self.functions[global];
            let key = key(signature);
            let aliases = self.ownership.publications_by_declaration.get(&key);
            let written = self
                .ownership
                .ast_by_key
                .get(&key)
                .is_some_and(|owner| writes.binary_search(owner).is_ok());
            if written {
                // Mutable terminals republish their complete admitted chains
                // after each inference wave, never from a stale alias clone.
                inputs
                    .publications
                    .extend(aliases.into_iter().flatten().copied());
                inputs.signature_indices.push(global);
                continue;
            }
            inputs.include_read(self.module, &names, global, signature, aliases);
        }
        inputs
    }
}

impl PublicationInputs {
    fn include_read(
        &mut self,
        module: &SurfaceModule,
        names: &BTreeSet<String>,
        global: usize,
        signature: &FunctionSignature,
        aliases: Option<&Vec<usize>>,
    ) {
        let mut aliased = false;
        for &alias in aliases.into_iter().flatten() {
            let alias = &module.aliases[alias];
            if alias.name.as_ref().is_some_and(|name| names.contains(name)) {
                self.read_aliases.push((global, alias.clone()));
                aliased = true;
            }
        }
        // An immutable source alias is a lookup input, just like an alias
        // from the reusable base. Keep the terminal too if it is directly
        // named. Leaf-name matching is deliberately conservative across
        // owners and lexical shadows; it can only add immutable inputs.
        if !aliased || names.contains(&signature.name) {
            self.signature_indices.push(global);
        }
    }
}

pub(super) fn refresh_read_alias(
    terminal: &FunctionSignature,
    alias: &veln_ast::PublicAlias,
) -> FunctionSignature {
    // Refresh read aliases at the epoch boundary too: another accepted
    // release can have changed this terminal since plan construction.
    FunctionSignature {
        name: alias.name.clone().unwrap(),
        module_name: alias.module_name.clone(),
        package_name: alias.package_name.clone(),
        visibility: Visibility::Public,
        node_id: alias.node_id,
        span: alias.span.clone(),
        alias_declaration: Some(Arc::new(terminal.clone())),
        ..terminal.clone()
    }
}
