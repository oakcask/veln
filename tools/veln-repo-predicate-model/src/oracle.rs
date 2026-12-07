//! Independent concrete evaluator. No atoms, graph, candidate evaluation,
//! accounting, or candidate input preparation is used here.
use crate::{Bool, Formula, Int, Outcome, Path, Query, Reason};
use std::collections::{BTreeMap, BTreeSet};

pub fn decide(query: &Query) -> Result<Outcome, &'static str> {
    let mut ints = BTreeSet::new();
    let mut bools = BTreeSet::new();
    let mut constants = BTreeSet::from([i64::MIN, i64::MAX]);
    for f in [&query.facts, &query.goal] {
        collect(f, &mut ints, &mut bools, &mut constants);
    }
    if ints.len() > 3 || bools.len() > 3 || constants.len() > 10 {
        return Err("oracle domain cap");
    }
    let n = ints.len() as i128;
    let mut representatives = BTreeSet::new();
    for constant in constants {
        for offset in -n..=n {
            if let Ok(value) = i64::try_from(constant as i128 + offset) {
                representatives.insert(value);
            }
        }
    }
    let representatives: Vec<_> = representatives.into_iter().collect();
    let ints: Vec<_> = ints.into_iter().collect();
    let bools: Vec<_> = bools.into_iter().collect();
    let count = representatives.len().pow(ints.len() as u32) * (1 << bools.len());
    if count > 100_000 {
        return Err("oracle assignment cap");
    }
    let mut yes = false;
    let mut no = false;
    for mut ordinal in 0..count {
        let mut integer_values = BTreeMap::new();
        for path in &ints {
            integer_values.insert(path, representatives[ordinal % representatives.len()]);
            ordinal /= representatives.len();
        }
        let mut boolean_values = BTreeMap::new();
        for path in &bools {
            boolean_values.insert(path, ordinal % 2 == 1);
            ordinal /= 2;
        }
        if truth(&query.facts, &integer_values, &boolean_values) {
            if truth(&query.goal, &integer_values, &boolean_values) {
                yes = true;
            } else {
                no = true;
            }
        }
    }
    Ok(match (yes, no) {
        (false, false) => Outcome::Vacuous,
        (true, false) => Outcome::Proven,
        (false, true) => Outcome::Refuted,
        (true, true) => Outcome::Unknown(Reason::Mixed),
    })
}

fn collect(
    f: &Formula,
    ints: &mut BTreeSet<Path>,
    bools: &mut BTreeSet<Path>,
    constants: &mut BTreeSet<i64>,
) {
    match f {
        Formula::Bool(value) => {
            if let Bool::Value(path) = value {
                bools.insert(path.clone());
            }
        }
        Formula::BoolEq(a, b) => {
            for value in [a, b] {
                if let Bool::Value(path) = value {
                    bools.insert(path.clone());
                }
            }
        }
        Formula::Order { left, right, .. } => {
            for value in [left, right] {
                match value {
                    Int::Value(path) => {
                        ints.insert(path.clone());
                    }
                    Int::Literal(value) => {
                        constants.insert(*value);
                    }
                }
            }
        }
        Formula::Not(f) => collect(f, ints, bools, constants),
        Formula::And(fs) | Formula::Or(fs) => {
            for f in fs {
                collect(f, ints, bools, constants);
            }
        }
    }
}
fn truth(f: &Formula, ints: &BTreeMap<&Path, i64>, bools: &BTreeMap<&Path, bool>) -> bool {
    let integer = |i: &Int| match i {
        Int::Literal(i) => *i,
        Int::Value(p) => ints[p],
    };
    let boolean = |b: &Bool| match b {
        Bool::Literal(b) => *b,
        Bool::Value(p) => bools[p],
    };
    match f {
        Formula::Bool(b) => boolean(b),
        Formula::BoolEq(a, b) => boolean(a) == boolean(b),
        Formula::Order {
            left,
            right,
            strict,
        } => {
            if *strict {
                integer(left) < integer(right)
            } else {
                integer(left) <= integer(right)
            }
        }
        Formula::Not(f) => !truth(f, ints, bools),
        Formula::And(fs) => fs.iter().all(|f| truth(f, ints, bools)),
        Formula::Or(fs) => fs.iter().any(|f| truth(f, ints, bools)),
    }
}
