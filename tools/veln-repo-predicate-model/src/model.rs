//! Isolated, bounded comparison model. No compiler or summary trust boundary.
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Path {
    pub root: u32,
    pub fields: Vec<u16>,
}
impl Path {
    pub fn scalar(root: u32) -> Self {
        Self {
            root,
            fields: vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Int {
    Literal(i64),
    Value(Path),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bool {
    Literal(bool),
    Value(Path),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Formula {
    Bool(Bool),
    BoolEq(Bool, Bool),
    // The only primitive integer atoms. Equality lowers to two inclusive bounds.
    Order { left: Int, right: Int, strict: bool },
    Not(Box<Formula>),
    And(Vec<Formula>),
    Or(Vec<Formula>),
}
impl Formula {
    pub fn literal(value: bool) -> Self {
        Self::Bool(Bool::Literal(value))
    }
    pub fn negate(self) -> Self {
        Self::Not(Box::new(self))
    }
    pub fn le(left: Int, right: Int) -> Self {
        Self::Order {
            left,
            right,
            strict: false,
        }
    }
    pub fn lt(left: Int, right: Int) -> Self {
        Self::Order {
            left,
            right,
            strict: true,
        }
    }
    pub fn eq(left: Int, right: Int) -> Self {
        Self::And(vec![
            Self::le(left.clone(), right.clone()),
            Self::le(right, left),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    // Resolved stable obligation identity; declaration order is not identity.
    pub id: u32,
    pub facts: Formula,
    pub goal: Formula,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Mixed,
    Steps,
    Retention,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Proven,
    Refuted,
    Vacuous,
    Unknown(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub version: u32,
    pub steps: u64,
    pub retention: usize,
}
// Chosen from the fixed-envelope measurements, not a compiler default.
pub const POLICY: Policy = Policy {
    version: 1,
    steps: 65_536,
    retention: 1_024,
};
pub const EXPLORATORY: Policy = Policy {
    version: 1,
    steps: 262_144,
    retention: 4_096,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub input_units: usize,
    pub steps: u64,
    pub retained: usize,
    pub peak: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub outcomes: BTreeMap<u32, Outcome>,
    pub metrics: Metrics,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputError {
    DuplicateObligation,
    InputCap,
    FormulaCap,
    DepthCap,
    AtomCap,
    IntegerCap,
    PathCap,
    ConflictingTypes,
    UnsupportedPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Atom {
    Bool(Path),
    Order(Int, Int, bool),
}
struct Prepared<'a> {
    query: &'a Query,
    atoms: Vec<Atom>,
    integers: Vec<Path>,
}

#[derive(Default)]
struct Inspection {
    units: usize,
    types: BTreeMap<Path, bool>,
}
impl Inspection {
    fn path(&mut self, path: &Path, integer: bool) -> Result<(), InputError> {
        if path.fields.len() > 128 {
            return Err(InputError::PathCap);
        }
        self.units += 1 + path.fields.len();
        if let Some(old) = self.types.insert(path.clone(), integer)
            && old != integer
        {
            return Err(InputError::ConflictingTypes);
        }
        Ok(())
    }

    fn boolean(&mut self, value: &Bool, atoms: &mut BTreeSet<Atom>) -> Result<(), InputError> {
        if let Bool::Value(path) = value {
            self.path(path, false)?;
            atoms.insert(Atom::Bool(path.clone()));
        }
        Ok(())
    }

    fn atoms(
        &mut self,
        formula: &Formula,
        atoms: &mut BTreeSet<Atom>,
        integers: &mut BTreeSet<Path>,
    ) -> Result<(), InputError> {
        match formula {
            Formula::Bool(value) => self.boolean(value, atoms)?,
            Formula::BoolEq(a, b) => {
                self.boolean(a, atoms)?;
                self.boolean(b, atoms)?;
            }
            Formula::Order {
                left,
                right,
                strict,
            } => {
                for term in [left, right] {
                    if let Int::Value(path) = term {
                        self.path(path, true)?;
                        integers.insert(path.clone());
                    }
                }
                atoms.insert(Atom::Order(left.clone(), right.clone(), *strict));
            }
            Formula::Not(_) | Formula::And(_) | Formula::Or(_) => {}
        }
        Ok(())
    }

    fn query<'a>(&mut self, query: &'a Query) -> Result<Prepared<'a>, InputError> {
        let mut atoms = BTreeSet::new();
        let mut integers = BTreeSet::new();
        let mut nodes = 0;
        let mut stack = vec![(&query.facts, 1), (&query.goal, 1)];
        while let Some((formula, depth)) = stack.pop() {
            if depth > 128 {
                return Err(InputError::DepthCap);
            }
            nodes += 1;
            self.units += 1;
            if nodes > 4096 {
                return Err(InputError::FormulaCap);
            }
            self.atoms(formula, &mut atoms, &mut integers)?;
            match formula {
                Formula::Not(inner) => stack.push((inner, depth + 1)),
                Formula::And(fs) | Formula::Or(fs) => {
                    stack.extend(fs.iter().map(|f| (f, depth + 1)));
                }
                _ => {}
            }
            self.check_caps(atoms.len(), integers.len())?;
        }
        Ok(Prepared {
            query,
            atoms: atoms.into_iter().collect(),
            integers: integers.into_iter().collect(),
        })
    }

    fn check_caps(&self, atoms: usize, integers: usize) -> Result<(), InputError> {
        if self.units > 65_536 {
            return Err(InputError::InputCap);
        }
        if atoms > 128 {
            return Err(InputError::AtomCap);
        }
        if integers > 128 {
            return Err(InputError::IntegerCap);
        }
        Ok(())
    }
}

fn inspect<'a>(
    queries: &'a [Query],
    policy: Policy,
) -> Result<(Vec<Prepared<'a>>, usize), InputError> {
    if policy.version != 1 {
        return Err(InputError::UnsupportedPolicy);
    }
    if queries.len() > 256 {
        return Err(InputError::InputCap);
    }
    let mut sorted = BTreeMap::new();
    let mut inspection = Inspection::default();
    for query in queries {
        if sorted.contains_key(&query.id) {
            return Err(InputError::DuplicateObligation);
        }
        sorted.insert(query.id, inspection.query(query)?);
    }
    Ok((sorted.into_values().collect(), inspection.units))
}

struct Meter {
    policy: Policy,
    metrics: Metrics,
}
impl Meter {
    fn step(&mut self) -> Result<(), Reason> {
        if self.metrics.steps == self.policy.steps {
            return Err(Reason::Steps);
        }
        self.metrics.steps += 1;
        Ok(())
    }
    fn retain(&mut self, count: usize) -> Result<(), Reason> {
        if count > self.policy.retention - self.metrics.retained {
            return Err(Reason::Retention);
        }
        self.metrics.retained += count;
        self.metrics.peak = self.metrics.peak.max(self.metrics.retained);
        Ok(())
    }
    fn release(&mut self, count: usize) {
        self.metrics.retained -= count;
    }
}

#[derive(Clone, Copy)]
struct Edge {
    from: usize,
    to: usize,
    bound: i128,
}

/// Reuse only allocation capacity, never facts, proofs, budgets, or summaries.
#[derive(Default)]
pub struct Model {
    edges: Vec<Edge>,
}
impl Model {
    pub fn control(queries: &[Query], policy: Policy) -> Result<Metrics, InputError> {
        let (_, input_units) = inspect(queries, policy)?;
        Ok(Metrics {
            input_units,
            ..Metrics::default()
        })
    }

    /// One complete verification unit, not a per-call/per-SCC budget. Nested
    /// synthetic groups must be flattened before this boundary. Canonical IDs
    /// determine order. There is deliberately no unchecked-summary import API.
    pub fn run(&mut self, queries: &[Query], policy: Policy) -> Result<Report, InputError> {
        let (prepared, input_units) = inspect(queries, policy)?;
        let mut meter = Meter {
            policy,
            metrics: Metrics {
                input_units,
                ..Metrics::default()
            },
        };
        let mut outcomes = BTreeMap::new();
        let mut exhausted = None;
        for query in prepared {
            let result = if let Some(reason) = exhausted {
                Err(reason)
            } else {
                self.prove(&query, &mut meter)
            };
            let outcome = match result {
                Ok(outcome) => outcome,
                Err(reason) => {
                    exhausted = Some(reason);
                    Outcome::Unknown(reason)
                }
            };
            self.edges.clear();
            // Scratch is discarded even on partial search; no authority leaks.
            meter.metrics.retained = 0;
            outcomes.insert(query.query.id, outcome);
        }
        Ok(Report {
            outcomes,
            metrics: meter.metrics,
        })
    }

    fn prove(&mut self, query: &Prepared<'_>, meter: &mut Meter) -> Result<Outcome, Reason> {
        // Logical slots: one atom, one assigned bit, one integer vertex, and
        // one distance per vertex. Input AST/path bytes are counted separately.
        let base = query.atoms.len() * 2 + (query.integers.len() + 1) * 2;
        meter.retain(base)?;
        let mut values = vec![false; query.atoms.len()];
        let mut yes = false;
        let mut no = false;
        loop {
            meter.step()?; // one valuation
            if eval(&query.query.facts, query, &values, meter)?
                && self.feasible(query, &values, meter)?
            {
                if eval(&query.query.goal, query, &values, meter)? {
                    yes = true;
                } else {
                    no = true;
                }
                if yes && no {
                    return Ok(Outcome::Unknown(Reason::Mixed));
                }
            }
            // Charge each visited bit, including carry, so long vectors are
            // not hidden behind a nominal single search step.
            let mut carry = true;
            for bit in &mut values {
                meter.step()?;
                *bit = !*bit;
                if *bit {
                    carry = false;
                    break;
                }
            }
            if carry {
                break;
            }
        }
        Ok(match (yes, no) {
            (false, false) => Outcome::Vacuous,
            (true, false) => Outcome::Proven,
            (false, true) => Outcome::Refuted,
            (true, true) => unreachable!(),
        })
    }

    fn feasible(
        &mut self,
        query: &Prepared<'_>,
        values: &[bool],
        meter: &mut Meter,
    ) -> Result<bool, Reason> {
        self.edges.clear();
        let mut push = |edge| -> Result<(), Reason> {
            meter.step()?;
            meter.retain(1)?;
            self.edges.push(edge);
            Ok(())
        };
        for index in 1..=query.integers.len() {
            push(Edge {
                from: 0,
                to: index,
                bound: i64::MAX as i128,
            })?;
            push(Edge {
                from: index,
                to: 0,
                bound: -(i64::MIN as i128),
            })?;
        }
        for (atom, value) in query.atoms.iter().zip(values) {
            if let Atom::Order(a, b, strict) = atom {
                // not(a <= b) is b < a; not(a < b) is b <= a.
                let (a, b, strict) = if *value {
                    (a, b, *strict)
                } else {
                    (b, a, !strict)
                };
                let (x, offset_x) = term(a, &query.integers);
                let (y, offset_y) = term(b, &query.integers);
                push(Edge {
                    from: y,
                    to: x,
                    bound: offset_y - offset_x - i128::from(strict),
                })?;
            }
        }
        // Bellman-Ford over signed differences; i128 intermediates prevent
        // endpoint overflow. V passes detect negative cycles, not samples.
        let vertices = query.integers.len() + 1;
        let mut distance = vec![0_i128; vertices];
        let mut feasible = false;
        for _ in 0..vertices {
            let mut changed = false;
            for edge in &self.edges {
                meter.step()?;
                let next = distance[edge.from] + edge.bound;
                if next < distance[edge.to] {
                    distance[edge.to] = next;
                    changed = true;
                }
            }
            if !changed {
                feasible = true;
                break;
            }
        }
        meter.release(self.edges.len());
        self.edges.clear();
        Ok(feasible)
    }
}

fn term(value: &Int, integers: &[Path]) -> (usize, i128) {
    match value {
        Int::Literal(value) => (0, *value as i128),
        Int::Value(path) => (integers.binary_search(path).unwrap() + 1, 0),
    }
}
fn atom_value(atom: Atom, query: &Prepared<'_>, values: &[bool]) -> bool {
    values[query.atoms.binary_search(&atom).unwrap()]
}
fn bool_value(value: &Bool, query: &Prepared<'_>, values: &[bool]) -> bool {
    match value {
        Bool::Literal(value) => *value,
        Bool::Value(path) => atom_value(Atom::Bool(path.clone()), query, values),
    }
}
fn eval(
    formula: &Formula,
    query: &Prepared<'_>,
    values: &[bool],
    meter: &mut Meter,
) -> Result<bool, Reason> {
    meter.step()?;
    Ok(match formula {
        Formula::Bool(value) => bool_value(value, query, values),
        Formula::BoolEq(a, b) => bool_value(a, query, values) == bool_value(b, query, values),
        Formula::Order {
            left,
            right,
            strict,
        } => atom_value(
            Atom::Order(left.clone(), right.clone(), *strict),
            query,
            values,
        ),
        Formula::Not(inner) => !eval(inner, query, values, meter)?,
        Formula::And(fs) => {
            let mut result = true;
            for f in fs {
                result &= eval(f, query, values, meter)?;
            }
            result
        }
        Formula::Or(fs) => {
            let mut result = false;
            for f in fs {
                result |= eval(f, query, values, meter)?;
            }
            result
        }
    })
}
