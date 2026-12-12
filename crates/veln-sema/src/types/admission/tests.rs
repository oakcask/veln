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
