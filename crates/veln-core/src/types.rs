#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreType {
    /// An unavailable type retained for diagnostics or recovery.
    Unknown,
    /// An accepted empty aggregate's uninstantiated element type. This is not
    /// an inference wildcard and must not stand in for a missing value's type.
    Erased,
    Named {
        name: String,
        args: Vec<CoreType>,
    },
    Record(Vec<(String, CoreType)>),
    Function {
        params: Vec<CoreType>,
        variadic: Option<Box<CoreType>>,
        return_type: Box<CoreType>,
        effects: Vec<String>,
    },
}

impl CoreType {
    pub fn contains_unknown(&self) -> bool {
        match self {
            Self::Unknown => true,
            Self::Erased => false,
            Self::Named { args, .. } => args.iter().any(Self::contains_unknown),
            Self::Record(fields) => fields.iter().any(|(_, ty)| ty.contains_unknown()),
            Self::Function {
                params,
                variadic,
                return_type,
                ..
            } => {
                params.iter().any(Self::contains_unknown)
                    || variadic.as_deref().is_some_and(Self::contains_unknown)
                    || return_type.contains_unknown()
            }
        }
    }

    pub fn named(name: impl Into<String>, args: Vec<CoreType>) -> Self {
        Self::Named {
            name: name.into(),
            args,
        }
    }

    pub fn bool() -> Self {
        Self::named("Bool", Vec::new())
    }

    pub fn int() -> Self {
        Self::named("Int", Vec::new())
    }

    pub fn float() -> Self {
        Self::named("Float", Vec::new())
    }

    pub fn string() -> Self {
        Self::named("String", Vec::new())
    }

    pub fn unit() -> Self {
        Self::named("Unit", Vec::new())
    }

    pub fn result(value: CoreType, error: CoreType) -> Self {
        Self::named("Result", vec![value, error])
    }

    pub fn option(value: CoreType) -> Self {
        Self::named("Option", vec![value])
    }

    pub fn vec(value: CoreType) -> Self {
        Self::named("Vec", vec![value])
    }

    pub fn dict(key: CoreType, value: CoreType) -> Self {
        Self::named("Dict", vec![key, value])
    }

    pub fn result_parts(&self) -> Option<(&CoreType, &CoreType)> {
        match self {
            Self::Named { name, args } if name == "Result" && args.len() == 2 => {
                Some((&args[0], &args[1]))
            }
            _ => None,
        }
    }

    pub fn option_part(&self) -> Option<&CoreType> {
        match self {
            Self::Named { name, args } if name == "Option" && args.len() == 1 => Some(&args[0]),
            _ => None,
        }
    }

    pub fn vec_part(&self) -> Option<&CoreType> {
        match self {
            Self::Named { name, args } if name == "Vec" && args.len() == 1 => Some(&args[0]),
            _ => None,
        }
    }

    pub fn dict_parts(&self) -> Option<(&CoreType, &CoreType)> {
        match self {
            Self::Named { name, args } if name == "Dict" && args.len() == 2 => {
                Some((&args[0], &args[1]))
            }
            _ => None,
        }
    }

    pub fn record_field(&self, field_name: &str) -> Option<&CoreType> {
        match self {
            Self::Record(fields) => fields
                .iter()
                .find_map(|(name, ty)| (name == field_name).then_some(ty)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_erasure_is_distinct_from_recovery_in_all_type_positions() {
        assert_ne!(CoreType::Erased, CoreType::Unknown);
        for ty in [
            CoreType::Erased,
            CoreType::vec(CoreType::Erased),
            CoreType::Record(vec![("empty".into(), CoreType::vec(CoreType::Erased))]),
            CoreType::Function {
                params: vec![CoreType::vec(CoreType::Erased)],
                variadic: Some(Box::new(CoreType::Erased)),
                return_type: Box::new(CoreType::Erased),
                effects: vec![],
            },
        ] {
            assert!(!ty.contains_unknown());
        }
        assert!(CoreType::Record(vec![("missing".into(), CoreType::Unknown)]).contains_unknown());
    }

    #[test]
    fn primitive_type_constructors_use_canonical_names_without_args() {
        assert_eq!(
            CoreType::bool(),
            CoreType::Named {
                name: "Bool".to_string(),
                args: Vec::new()
            }
        );
        assert_eq!(
            CoreType::int(),
            CoreType::Named {
                name: "Int".to_string(),
                args: Vec::new()
            }
        );
        assert_eq!(
            CoreType::float(),
            CoreType::Named {
                name: "Float".to_string(),
                args: Vec::new()
            }
        );
        assert_eq!(
            CoreType::string(),
            CoreType::Named {
                name: "String".to_string(),
                args: Vec::new()
            }
        );
        assert_eq!(
            CoreType::unit(),
            CoreType::Named {
                name: "Unit".to_string(),
                args: Vec::new()
            }
        );
    }

    #[test]
    fn generic_type_constructors_preserve_nested_arguments() {
        let result = CoreType::result(
            CoreType::option(CoreType::int()),
            CoreType::vec(CoreType::string()),
        );

        assert_eq!(
            result,
            CoreType::Named {
                name: "Result".to_string(),
                args: vec![
                    CoreType::Named {
                        name: "Option".to_string(),
                        args: vec![CoreType::int()]
                    },
                    CoreType::Named {
                        name: "Vec".to_string(),
                        args: vec![CoreType::string()]
                    }
                ]
            }
        );
    }

    #[test]
    fn result_parts_accept_only_result_with_two_arguments() {
        let ok = CoreType::result(CoreType::int(), CoreType::string());
        assert_eq!(
            ok.result_parts(),
            Some((&CoreType::int(), &CoreType::string()))
        );

        let wrong_name = CoreType::named("Outcome", vec![CoreType::int(), CoreType::string()]);
        assert_eq!(wrong_name.result_parts(), None);

        let missing_error = CoreType::named("Result", vec![CoreType::int()]);
        assert_eq!(missing_error.result_parts(), None);

        let extra_arg = CoreType::named(
            "Result",
            vec![CoreType::int(), CoreType::string(), CoreType::bool()],
        );
        assert_eq!(extra_arg.result_parts(), None);
    }

    #[test]
    fn option_part_accepts_only_option_with_one_argument() {
        let some_type = CoreType::option(CoreType::bool());
        assert_eq!(some_type.option_part(), Some(&CoreType::bool()));

        let wrong_name = CoreType::named("Maybe", vec![CoreType::bool()]);
        assert_eq!(wrong_name.option_part(), None);

        let missing_arg = CoreType::named("Option", Vec::new());
        assert_eq!(missing_arg.option_part(), None);

        let extra_arg = CoreType::named("Option", vec![CoreType::bool(), CoreType::string()]);
        assert_eq!(extra_arg.option_part(), None);
    }

    #[test]
    fn vec_part_accepts_only_vec_with_one_argument() {
        let vec_type = CoreType::vec(CoreType::float());
        assert_eq!(vec_type.vec_part(), Some(&CoreType::float()));

        let wrong_name = CoreType::named("Array", vec![CoreType::float()]);
        assert_eq!(wrong_name.vec_part(), None);

        let missing_arg = CoreType::named("Vec", Vec::new());
        assert_eq!(missing_arg.vec_part(), None);

        let extra_arg = CoreType::named("Vec", vec![CoreType::float(), CoreType::int()]);
        assert_eq!(extra_arg.vec_part(), None);
    }

    #[test]
    fn dict_parts_accept_only_dict_with_two_arguments() {
        let dict_type = CoreType::dict(CoreType::string(), CoreType::int());
        assert_eq!(
            dict_type.dict_parts(),
            Some((&CoreType::string(), &CoreType::int()))
        );

        let wrong_name = CoreType::named("Map", vec![CoreType::string(), CoreType::int()]);
        assert_eq!(wrong_name.dict_parts(), None);

        let missing_value = CoreType::named("Dict", vec![CoreType::string()]);
        assert_eq!(missing_value.dict_parts(), None);

        let extra_arg = CoreType::named(
            "Dict",
            vec![CoreType::string(), CoreType::int(), CoreType::bool()],
        );
        assert_eq!(extra_arg.dict_parts(), None);
    }

    #[test]
    fn record_field_finds_the_first_matching_field() {
        let first_count = CoreType::int();
        let second_count = CoreType::string();
        let record = CoreType::Record(vec![
            ("ready".to_string(), CoreType::bool()),
            ("count".to_string(), first_count.clone()),
            ("count".to_string(), second_count),
        ]);

        assert_eq!(record.record_field("ready"), Some(&CoreType::bool()));
        assert_eq!(record.record_field("count"), Some(&first_count));
        assert_eq!(record.record_field("missing"), None);
    }

    #[test]
    fn record_field_rejects_non_record_types() {
        assert_eq!(CoreType::Unknown.record_field("anything"), None);
        assert_eq!(CoreType::int().record_field("anything"), None);
        assert_eq!(
            CoreType::Function {
                params: vec![CoreType::int()],
                variadic: None,
                return_type: Box::new(CoreType::bool()),
                effects: vec!["io".to_string()],
            }
            .record_field("anything"),
            None
        );
    }

    #[test]
    fn contains_unknown_traverses_variadic_function_type_position() {
        let function = CoreType::Function {
            params: vec![CoreType::int()],
            variadic: Some(Box::new(CoreType::Unknown)),
            return_type: Box::new(CoreType::bool()),
            effects: Vec::new(),
        };

        assert!(function.contains_unknown());
        assert!(!CoreType::option(CoreType::string()).contains_unknown());
    }
}
