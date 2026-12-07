//! Finite, reproducible synthetic inputs; not compiler transfer tests.
use crate::*;

pub fn int(id: u32) -> Int {
    Int::Value(Path::scalar(id))
}
pub fn boolean(id: u32) -> Formula {
    Formula::Bool(Bool::Value(Path::scalar(id)))
}
pub fn query(id: u32, facts: Formula, goal: Formula) -> Query {
    Query { id, facts, goal }
}

// Expectations are hand-prepared, not obtained from candidate outputs.
pub fn mandatory() -> Vec<(&'static str, Query, Outcome)> {
    use Outcome::*;
    let t = Formula::literal(true);
    let zero = Int::Literal(0);
    let x = int(0);
    let y = int(1);
    let z = int(2);
    let positive = Formula::lt(zero.clone(), x.clone());
    vec![
        (
            "literal",
            query(0, t.clone(), Formula::lt(Int::Literal(-1), zero.clone())),
            Proven,
        ),
        (
            "literal-false",
            query(1, t.clone(), Formula::lt(zero.clone(), Int::Literal(-1))),
            Refuted,
        ),
        (
            "boolean-identity",
            query(
                2,
                t.clone(),
                Formula::Or(vec![boolean(10), boolean(10).negate()]),
            ),
            Proven,
        ),
        (
            "boolean-copy",
            query(
                3,
                Formula::And(vec![
                    Formula::BoolEq(Bool::Value(Path::scalar(10)), Bool::Value(Path::scalar(11))),
                    boolean(10),
                ]),
                boolean(11),
            ),
            Proven,
        ),
        (
            "copy-substitution",
            query(
                4,
                Formula::And(vec![Formula::eq(x.clone(), y.clone()), positive.clone()]),
                Formula::lt(zero.clone(), y.clone()),
            ),
            Proven,
        ),
        (
            "transitivity",
            query(
                5,
                Formula::And(vec![
                    Formula::lt(x.clone(), y.clone()),
                    Formula::le(y.clone(), z.clone()),
                ]),
                Formula::lt(x.clone(), z),
            ),
            Proven,
        ),
        (
            "weakening",
            query(6, positive.clone(), Formula::le(zero.clone(), x.clone())),
            Proven,
        ),
        (
            "complement",
            query(
                7,
                positive.clone().negate(),
                Formula::le(x.clone(), zero.clone()),
            ),
            Proven,
        ),
        (
            "minimum",
            query(8, t.clone(), Formula::le(Int::Literal(i64::MIN), x.clone())),
            Proven,
        ),
        (
            "maximum",
            query(9, t.clone(), Formula::le(x.clone(), Int::Literal(i64::MAX))),
            Proven,
        ),
        (
            "strict-minimum",
            query(
                10,
                t.clone(),
                Formula::lt(x.clone(), Int::Literal(i64::MIN)),
            ),
            Refuted,
        ),
        (
            "strict-maximum",
            query(
                11,
                t.clone(),
                Formula::lt(Int::Literal(i64::MAX), x.clone()),
            ),
            Refuted,
        ),
        (
            "contradiction",
            query(
                12,
                Formula::And(vec![positive.clone(), Formula::le(x.clone(), zero.clone())]),
                Formula::literal(false),
            ),
            Vacuous,
        ),
        (
            "false-facts",
            query(13, Formula::literal(false), Formula::literal(false)),
            Vacuous,
        ),
        (
            "mixed-not-refuted",
            query(14, Formula::le(zero.clone(), x.clone()), positive.clone()),
            Unknown(Reason::Mixed),
        ),
        (
            "fresh-value",
            query(15, positive.clone(), Formula::lt(zero.clone(), y)),
            Unknown(Reason::Mixed),
        ),
        (
            "shadowed-value",
            query(16, positive, Formula::lt(zero.clone(), int(3))),
            Unknown(Reason::Mixed),
        ),
        (
            "integer-gap",
            query(
                17,
                Formula::And(vec![
                    Formula::lt(zero.clone(), x.clone()),
                    Formula::lt(x.clone(), Int::Literal(1)),
                ]),
                t.clone(),
            ),
            Vacuous,
        ),
        (
            "disequality",
            query(
                18,
                Formula::eq(x.clone(), zero.clone()).negate(),
                Formula::Or(vec![
                    Formula::lt(x.clone(), zero.clone()),
                    Formula::lt(zero, x),
                ]),
            ),
            Proven,
        ),
        (
            "endpoint-literals",
            query(
                19,
                t,
                Formula::lt(Int::Literal(i64::MIN), Int::Literal(i64::MAX)),
            ),
            Proven,
        ),
    ]
}

pub fn generated() -> Vec<(String, Vec<Query>)> {
    let mut result = vec![(
        "mandatory".to_string(),
        mandatory().into_iter().map(|(_, q, _)| q).collect(),
    )];
    for n in [4, 8, 16, 32, 64, 128] {
        let bool_goal = Formula::And(
            (0..n)
                .map(|id| Formula::Or(vec![boolean(id), boolean(id).negate()]))
                .collect(),
        );
        result.push((
            format!("boolean-{n}"),
            vec![query(0, Formula::literal(true), bool_goal)],
        ));
        // n identities, n-1 copy relations, and a query spanning the chain.
        let chain = Formula::And(
            (0..n - 1)
                .map(|id| Formula::eq(int(id), int(id + 1)))
                .collect(),
        );
        // Nondecreasing chains separately stress transitivity and reach the
        // 128-value cap with only one primitive atom per edge.
        let order = Formula::And(
            (0..n - 1)
                .map(|id| Formula::le(int(id), int(id + 1)))
                .collect(),
        );
        if n <= 64 {
            result.push((
                format!("alias-{n}"),
                vec![query(0, chain, Formula::eq(int(0), int(n - 1)))],
            ));
        }
        result.push((
            format!("order-{n}"),
            vec![query(0, order, Formula::le(int(0), int(n - 1)))],
        ));
        let field = Int::Value(Path {
            root: 0,
            fields: vec![7; n as usize],
        });
        result.push((
            format!("record-{n}"),
            vec![query(
                0,
                Formula::And(vec![
                    Formula::eq(field.clone(), int(1)),
                    Formula::lt(Int::Literal(0), int(1)),
                ]),
                Formula::lt(Int::Literal(0), field),
            )],
        ));
        let queries: Vec<_> = (0..n)
            .map(|id| {
                query(
                    id,
                    Formula::lt(Int::Literal(0), int(0)),
                    Formula::le(Int::Literal(0), int(0)),
                )
            })
            .collect();
        result.push((format!("repeat-{n}"), queries));
        // Producer proof obligations and caller obligations are all checked.
        // There is no imported summary fact, even when the text is repeated.
        let summary: Vec<_> = (0..n).map(alias_query).collect();
        result.push((format!("summary-{n}"), summary.clone()));
        // Synthetic component layout changes no authority or scope. A failing
        // member precludes publication by the synthetic all-Proven consumer.
        let mut component = summary;
        component.last_mut().unwrap().goal = Formula::eq(int(0), int(3)).negate();
        result.push((format!("component-{n}"), component));
    }
    result
}

pub fn outcome_counts(report: &Report) -> [usize; 6] {
    let mut counts = [0; 6];
    for outcome in report.outcomes.values() {
        counts[match outcome {
            Outcome::Proven => 0,
            Outcome::Refuted => 1,
            Outcome::Vacuous => 2,
            Outcome::Unknown(Reason::Mixed) => 3,
            Outcome::Unknown(Reason::Steps) => 4,
            Outcome::Unknown(Reason::Retention) => 5,
        }] += 1;
    }
    counts
}

pub fn alias_query(id: u32) -> Query {
    query(
        id,
        Formula::And((0..3).map(|i| Formula::eq(int(i), int(i + 1))).collect()),
        Formula::eq(int(0), int(3)),
    )
}

// Independently derived from the v1 units: alias_query costs 3,649 steps;
// true => And(k true literals) costs k+3 steps. This constructs the exact
// maintained default boundary, rather than searching for one in production.
pub fn boundary(extra: i32) -> Vec<Query> {
    let mut queries: Vec<_> = (0..17).map(alias_query).collect();
    let remaining = POLICY.steps as i64 - 17 * 3649 - 3 + extra as i64;
    queries.push(query(
        17,
        Formula::literal(true),
        Formula::And(vec![Formula::literal(true); remaining as usize]),
    ));
    queries
}

pub fn measurements(deterministic: bool) -> String {
    use std::{fmt::Write, time::Instant};
    let mut csv = String::from(
        "workload,mode,policy,version,step_limit,retention_limit,input,steps,retained,peak,proven,refuted,vacuous,mixed,step_cutoff,retention_cutoff",
    );
    if !deterministic {
        csv.push_str(",input_ns,total_ns");
    }
    csv.push('\n');
    let mut runs = vec![];
    for (name, queries) in generated() {
        for (label, policy) in [("exploratory", EXPLORATORY), ("default", POLICY)] {
            runs.push((name.clone(), queries.clone(), label, policy));
        }
    }
    for extra in [-1, 0, 1] {
        runs.push((
            format!("boundary-{extra}"),
            boundary(extra),
            "default",
            POLICY,
        ));
    }
    let record = generated()
        .into_iter()
        .find(|(name, _)| name == "record-4")
        .unwrap()
        .1;
    for retention in [21, 22] {
        runs.push((
            format!("retention-{retention}"),
            record.clone(),
            "boundary",
            Policy {
                retention,
                ..POLICY
            },
        ));
    }
    for (name, queries, label, policy) in runs {
        let start = Instant::now();
        let control = Model::control(&queries, policy).unwrap();
        let input_ns = start.elapsed().as_nanos();
        let mut model = Model::default();
        let mut reference = None;
        for mode in ["control", "cold", "warm", "reverse"] {
            let mut input = queries.clone();
            if mode == "reverse" {
                input.reverse();
            }
            let start = Instant::now();
            let report = if mode == "control" {
                Report {
                    outcomes: BTreeMap::new(),
                    metrics: control.clone(),
                }
            } else {
                model.run(&input, policy).unwrap()
            };
            let total_ns = if mode == "control" {
                0
            } else {
                start.elapsed().as_nanos()
            };
            if mode != "control" {
                if let Some(expected) = &reference {
                    assert_eq!(&report, expected);
                } else {
                    reference = Some(report.clone());
                }
            }
            let m = &report.metrics;
            let [proven, refuted, vacuous, mixed, steps, retention] = outcome_counts(&report);
            write!(csv, "{name},{mode},{label},{},{},{},{},{},{},{},{proven},{refuted},{vacuous},{mixed},{steps},{retention}",
                policy.version, policy.steps, policy.retention, m.input_units, m.steps, m.retained, m.peak).unwrap();
            if !deterministic {
                write!(csv, ",{input_ns},{total_ns}").unwrap();
            }
            csv.push('\n');
        }
    }
    csv
}
