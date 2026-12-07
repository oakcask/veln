use super::*;
use std::collections::VecDeque;

type Operation = (String, String);
type HandlerScope = HashMap<Operation, usize>;

enum Work {
    Dependency {
        caller: usize,
        target: usize,
        scope: usize,
    },
    Operation {
        caller: usize,
        operation: Operation,
        scope: usize,
    },
}

// A call's unhandled operation requirements flow through the handlers selected
// at that call site. A selected provider adds an ordinary execution dependency.
// The worklist visits new facts, never rescans every body for an individual call.
pub(super) struct Dependencies {
    pub(super) targets: HashMap<String, usize>,
    graph: Vec<Vec<usize>>,
    edges: HashSet<(usize, usize)>,
    scoped_edges: HashSet<(usize, usize, usize)>,
    callers: Vec<Vec<(usize, usize)>>,
    operations: Vec<HashSet<Operation>>,
    scopes: Vec<HandlerScope>,
    work: VecDeque<Work>,
}

impl Dependencies {
    pub(super) fn new(size: usize, targets: HashMap<String, usize>) -> Self {
        Self {
            targets,
            graph: vec![Vec::new(); size],
            edges: HashSet::new(),
            scoped_edges: HashSet::new(),
            callers: vec![Vec::new(); size],
            operations: vec![HashSet::new(); size],
            scopes: vec![HashMap::new()],
            work: VecDeque::new(),
        }
    }

    pub(super) fn dependency(&mut self, caller: usize, target: usize, scope: usize) {
        self.work.push_back(Work::Dependency {
            caller,
            target,
            scope,
        });
    }

    pub(super) fn operation(
        &mut self,
        caller: usize,
        effect: String,
        operation: String,
        scope: usize,
    ) {
        self.work.push_back(Work::Operation {
            caller,
            operation: (effect, operation),
            scope,
        });
    }

    pub(super) fn handler_scope(&mut self, previous: usize, handler: &HandlerSignature) -> usize {
        let mut scope = self.scopes[previous].clone();
        for clause in &handler.operation_clauses {
            if let Some(target) = self.targets.get(&clause.target_name) {
                scope.insert((handler.effect.clone(), clause.operation.clone()), *target);
            }
        }
        self.scopes.push(scope);
        self.scopes.len() - 1
    }

    pub(super) fn finish(mut self) -> Vec<Vec<usize>> {
        while let Some(work) = self.work.pop_front() {
            match work {
                Work::Dependency {
                    caller,
                    target,
                    scope,
                } => {
                    if !self.scoped_edges.insert((caller, target, scope)) {
                        continue;
                    }
                    if self.edges.insert((caller, target)) {
                        self.graph[caller].push(target);
                    }
                    self.callers[target].push((caller, scope));
                    for operation in &self.operations[target] {
                        self.work.push_back(Work::Operation {
                            caller,
                            operation: operation.clone(),
                            scope,
                        });
                    }
                }
                Work::Operation {
                    caller,
                    operation,
                    scope,
                } => {
                    if let Some(target) = self.scopes[scope].get(&operation).copied() {
                        self.dependency(caller, target, scope);
                    } else if self.operations[caller].insert(operation.clone()) {
                        for &(caller, scope) in &self.callers[caller] {
                            self.work.push_back(Work::Operation {
                                caller,
                                operation: operation.clone(),
                                scope,
                            });
                        }
                    }
                }
            }
        }
        self.graph
    }
}
