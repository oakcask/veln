use super::*;

#[test]
fn arity_and_expression_provenance_are_independent_of_ground_shape() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(Vec::new()).unwrap();
    let expected = Type::int();
    let actual = Type::int();
    for arity in [false, true] {
        for provenance in [false, true] {
            let proof = admit(
                arity,
                provenance,
                [(&expected, &actual)].into_iter(),
                &vec![],
                &adts,
            );
            assert_eq!(proof.is_some(), arity && provenance);
        }
    }
    assert!(
        admit(
            true,
            true,
            [(&expected, &Type::bool())].into_iter(),
            &vec![],
            &adts
        )
        .is_none()
    );
}

#[test]
fn admission_checks_substituted_rows_and_retains_only_the_checked_solution() {
    let adts = AdtRegistry::from_validated_source_less_descriptors(Vec::new()).unwrap();
    let expected = Type::function(vec![], Type::unit(), vec!["...E".into()]);
    let actual = Type::function(vec![], Type::unit(), vec!["stdio".into()]);
    let rows = vec![("E".into(), vec!["stdio".into()])];
    let proof = admit(true, true, [(&expected, &actual)].into_iter(), &rows, &adts).unwrap();
    assert_eq!(proof.rows(), &rows);
    let conflicting = vec![("E".into(), vec![])];
    assert!(
        admit(
            true,
            true,
            [(&expected, &actual)].into_iter(),
            &conflicting,
            &adts
        )
        .is_none()
    );
    assert_eq!(proof.rows(), &rows);
    assert!(
        admit(
            true,
            false,
            [(&expected, &actual)].into_iter(),
            &rows,
            &adts
        )
        .is_none()
    );
}
