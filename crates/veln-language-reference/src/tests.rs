use super::*;
use std::path::PathBuf;

struct StaticRules(&'static str);

impl RuleSource for StaticRules {
    fn typing_rules(&self, _repo_root: &Path) -> Result<String, String> {
        Ok("# Typing rules\n\n## sample\n".into())
    }

    fn complete_grammar(&self, _repo_root: &Path) -> Result<String, String> {
        Ok(self.0.to_string())
    }
}

struct StaticExamples(BTreeMap<String, BTreeMap<String, String>>);

impl ExampleSource for StaticExamples {
    fn selected_examples(
        &self,
        _repo_root: &Path,
        _descriptors: &[Descriptor],
    ) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
        Ok(self.0.clone())
    }
}

macro_rules! mini_grammar {
    ($module_rule:literal) => {
        concat!(
            $module_rule,
            "item          ::= module_value_decl | function_decl | test_decl | type_decl | effect_decl | handler_decl | schema_decl | public_alias\n",
            "int_literal    ::= DecimalLiteral\n",
            "number_token  ::= DecimalFloatLiteral | HexadecimalFloatLiteral\n",
            "module_header  ::= \"mod\" ModuleHeaderPath NL\n",
            "use_decl       ::= \"use\" module_path use_alias? import_source? NL\n",
            "use_alias      ::= \"as\" alias_name\n",
            "alias_name     ::= Identifier\n",
            "import_source  ::= \"from\" PackageString\n",
            "module_path    ::= Name (\"::\" Name)*\n",
            "public_alias   ::= \"pub\" (\"fn\" | \"type\" | \"schema\") Name \"=\" MemberPath NL\n",
            "module_value_decl ::= \"pub\"? \"let\" LowerName \":\" TypeText \"=\" expr NL\n",
            "function_decl      ::= \"pub\"? \"fn\" Name FunctionSignature\n",
            "FunctionSignature ::= function_binder_list | function_binder_list\n",
            "function_binder_list ::= \"<\" ordinary_identifier_text (\",\" row_tail)? \">\"\n",
            "ordinary_identifier_text    ::= ordinary identifier\n",
            "row_tail  ::= \"effect\" Name\n",
            "test_decl      ::= \"test\" Name\n",
            "type_decl      ::= \"pub\"? \"type\" Name\n",
            "effect_decl    ::= \"pub\"? \"effect\" Name\n",
            "handler_decl   ::= \"pub\"? \"handler\" Name\n",
            "effect_operation ::= Name \"(\" \")\"\n",
            "effects_clause       ::= \"effects\" \"[\" \"]\"\n",
            "perform_expr       ::= \"perform\" MemberPath\n",
            "handler_operation_clause ::= Name \"(\" \")\"\n",
            "handle_expr        ::= single_handle | expression_handle | block_handle\n",
            "single_handle  ::= \"handle\" expr \"with\" handler_application\n",
            "expression_handle ::= \"handle\" expr \"with\" NL+ handler_entries \"end\"\n",
            "block_handle   ::= \"handle\" NL+ predicate_body_2 \"with\" NL+ handler_entries \"end\"\n",
            "handler_application ::= MemberPath \"(\" \")\"\n",
            "handler_entries ::= handler_application (\",\" NL+ handler_application)* \",\"? NL+\n",
            "predicate_body_2          ::= (defer_statement | expr)*\n",
            "defer_statement ::= \"defer\" expr NL | \"defer\" NL predicate_body_2 \"end\"\n",
            "expr          ::= primary_expr\n",
            "binary_op      ::= \"+\"\n",
            "prefix_expr    ::= primary_expr\n",
            "primary_expr   ::= Name\n",
            "begin_expr     ::= \"begin\" NL predicate_body_2 \"end\"\n",
            "if_expr            ::= \"if\" expr NL branch_body else_if_tail* final_else? \"end\"\n",
            "else_if_tail        ::= \"else\" \"if\" expr NL branch_body\n",
            "final_else          ::= \"else\" NL branch_body\n",
            "branch_body    ::= branch_body_line+\n",
            "branch_body_line    ::= expr branch_line_end\n",
            "branch_line_end ::= NL | lookahead(\"end\")\n",
            "pattern       ::= \"_\"\n",
            "type_params_opt ::= \"<\" Name \">\"\n",
            "variant_refinement_type ::= variant_alternative (\"|\" variant_alternative)*\n",
            "variant_alternative ::= named_adt_base variant_type_arguments? \"::\" UpperName\n",
            "named_adt_base ::= (Name \"::\")* UpperName\n",
            "named_type_arguments ::= \"<\" TypeText \">\"\n",
            "variant_type_arguments ::= \"<\" TypeText \">\"\n",
            "type_path ::= Name (\"::\" Name)*\n",
            "return_clause        ::= \"->\" TypeText\n",
            "result_binding_opt ::= Name \":\"\n",
            "type_variant   ::= UpperName\n",
            "constructor_pattern ::= ConstructorName\n",
            "contract      ::= \"require\" ContractPredicate NL\n",
            "schema_validation_opt ::= \"validate\" ContractPredicate NL\n",
            "schema_field_where_opt ::= \"where\" ContractPredicate\n",
            "schema_decl    ::= \"schema\" Name\n",
            "schema_field   ::= Name \":\" TypeText\n",
            "schema_field_type_tokens ::= TypeText\n",
            "schema_decode_expr  ::= \"decode\" MemberPath \"from\" expr \"at\" expr\n",
            "schema_encode_expr  ::= \"encode\" MemberPath \"from\" expr\n",
            "schema_validate_expr ::= \"validate\" MemberPath \"from\" expr \"at\" expr\n",
            "underscore_token      ::= \"_\" identifier-continue+\n",
            "let_pattern    ::= \"_\"\n",
            "PackageString ::= String\n",
        )
    };
}

const MINI_GRAMMAR: &str = mini_grammar!("source_file        ::= item*\n");

type DescriptorMutation = fn(&mut Vec<Descriptor>);

#[test]
fn grammar_parser_groups_continuation_lines() {
    let grammar = parse_grammar("expr ::= A\n      | B\nName ::= Ident\n").unwrap();
    assert_eq!(grammar[0].name, "expr");
    assert_eq!(grammar[0].lines, ["expr ::= A", "      | B"]);
}

#[test]
fn descriptor_rejections_cover_invalid_metadata_and_relations() {
    let grammar = parse_grammar(MINI_GRAMMAR).unwrap();
    let cases: &[(&str, DescriptorMutation)] = &[
        ("invalid topic identifier", |descriptors| {
            descriptors[0].id = "Bad"
        }),
        ("duplicate topic identifier", |descriptors| {
            descriptors[1].id = "lexical-structure"
        }),
        ("empty display name", |descriptors| {
            descriptors[0].title = " \t"
        }),
        ("empty summary", |descriptors| descriptors[0].summary = ""),
        ("empty keywords", |descriptors| {
            descriptors[0].keywords = &[]
        }),
        ("duplicate normalized keywords", |descriptors| {
            descriptors[0].keywords = &["same", "same"]
        }),
        ("missing relation", |descriptors| {
            descriptors[0].related = &["missing"]
        }),
        ("self relation", |descriptors| {
            descriptors[0].related = &["lexical-structure"]
        }),
        ("duplicate normalized relation", |descriptors| {
            descriptors[0].related = &["contracts", "contracts"]
        }),
        ("unknown grammar", |descriptors| {
            descriptors[0].grammar = &["Missing"]
        }),
        ("duplicate normalized grammar", |descriptors| {
            descriptors[0].grammar = &["source_file", "source_file"]
        }),
        ("empty example display name", |descriptors| {
            descriptors[0].examples = &[ExampleSelection {
                case: "check/source-surface",
                display_name: "",
                files: &["main.veln"],
            }]
        }),
        ("empty example case", |descriptors| {
            descriptors[0].examples = &[ExampleSelection {
                case: "",
                display_name: "case",
                files: &["main.veln"],
            }]
        }),
        ("empty example files", |descriptors| {
            descriptors[0].examples = &[ExampleSelection {
                case: "check/source-surface",
                display_name: "case",
                files: &[],
            }]
        }),
        ("external example case", |descriptors| {
            descriptors[0].examples = &[ExampleSelection {
                case: "../check/source-surface",
                display_name: "case",
                files: &["main.veln"],
            }]
        }),
        ("external example file", |descriptors| {
            descriptors[0].examples = &[ExampleSelection {
                case: "check/source-surface",
                display_name: "case",
                files: &["../main.veln"],
            }]
        }),
    ];
    for (name, mutate) in cases {
        let mut descriptors = topic_descriptors();
        mutate(&mut descriptors);
        assert!(
            validate_descriptors(&descriptors, &grammar).is_err(),
            "{name} should be rejected"
        );
    }

    assert!(parse_grammar("source_file ::= item\nsource_file ::= Other\n").is_err());
}

#[test]
fn descriptor_rejections_keep_specific_error_messages() {
    let grammar = parse_grammar(MINI_GRAMMAR).unwrap();
    let cases: &[(&str, DescriptorMutation)] = &[
        (
            "topic identifiers must be lowercase ASCII identifiers: Bad",
            |descriptors| descriptors[0].id = "Bad",
        ),
        (
            "topic `lexical-structure` selects unknown grammar production `Missing`",
            |descriptors| descriptors[0].grammar = &["Missing"],
        ),
        (
            "topic `lexical-structure` has non-repository-relative `example file` value `../main.veln`",
            |descriptors| {
                descriptors[0].examples = &[ExampleSelection {
                    case: "check/source-surface",
                    display_name: "case",
                    files: &["../main.veln"],
                }]
            },
        ),
        (
            "topic `lexical-structure` relates to unknown topic `missing`",
            |descriptors| descriptors[0].related = &["missing"],
        ),
    ];

    for (expected, mutate) in cases {
        let mut descriptors = topic_descriptors();
        mutate(&mut descriptors);
        assert_eq!(
            validate_descriptors(&descriptors, &grammar),
            Err((*expected).to_string())
        );
    }
}

#[test]
fn example_rejections_cover_manifest_selection_boundary() {
    let repo = repo_root();
    let mut descriptors = topic_descriptors();
    descriptors[0].examples = &[ExampleSelection {
        case: "missing/case",
        display_name: "missing case",
        files: &["main.veln"],
    }];
    assert!(example_authority::validate_examples(&repo, &descriptors).is_err());

    let mut descriptors = topic_descriptors();
    descriptors[0].examples = &[ExampleSelection {
        case: "check/manifest-exports",
        display_name: "not selected",
        files: &["unselected.veln"],
    }];
    assert!(example_authority::validate_examples(&repo, &descriptors).is_err());
}

#[test]
fn public_token_projection_matches_lexer_recognition_in_both_directions() {
    validate_token_projection(PUBLIC_KEYWORDS, PUBLIC_PUNCTUATION).unwrap();
    assert!(
        validate_token_projection(
            &[PUBLIC_KEYWORDS[0], PUBLIC_KEYWORDS[0]],
            PUBLIC_PUNCTUATION
        )
        .is_err()
    );
    assert!(
        validate_token_projection(
            &[
                PUBLIC_KEYWORDS[0],
                veln_syntax::PublicToken {
                    kind: PUBLIC_KEYWORDS[0].kind,
                    spelling: "fresh",
                }
            ],
            PUBLIC_PUNCTUATION,
        )
        .is_err()
    );
    assert!(validate_token_projection(&PUBLIC_KEYWORDS[1..], PUBLIC_PUNCTUATION).is_err());
}

#[test]
fn digest_uses_domain_and_length_transcript() {
    assert_eq!(
        catalog_digest(b"abc"),
        "a3cdd70a4b7a26454e811a4fcc85d17b0dc413e30dc511bbd3d9475aaf7a7921"
    );
    assert_ne!(catalog_digest(b"abc"), catalog_digest(b"abcd"));
}

#[test]
fn normalization_makes_set_order_and_unicode_equivalent() {
    let mut left = json!({"values": normalized_set(&["beta", "e\u{301}clair"])});
    let right = json!({"values": normalized_set(&["éclair", "beta"])});
    assert_eq!(
        canonical_json(&left).unwrap(),
        canonical_json(&right).unwrap()
    );
    left["values"] = json!(normalized_set(&["a\r\nb", "c\rd"]));
    assert_eq!(left["values"], json!(["a\nb", "c\nd"]));
}

#[test]
fn repository_relative_rejects_external_paths() {
    assert!(repository_relative(Path::new(
        "examples/specification/check/source-surface"
    )));
    assert!(!repository_relative(Path::new("../outside")));
    assert!(!repository_relative(Path::new("/outside")));
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("language-reference package must live under crates")
        .to_path_buf()
}

fn selected_examples(
    descriptors: &[Descriptor],
    source: &str,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut examples = BTreeMap::new();
    for descriptor in descriptors {
        for selection in descriptor.examples {
            let files = examples
                .entry(selection.case.to_string())
                .or_insert_with(BTreeMap::new);
            for file in selection.files {
                files
                    .entry((*file).to_string())
                    .or_insert_with(|| source.to_string());
            }
        }
    }
    examples
}

#[path = "tests/generation.rs"]
mod generation;
#[path = "tests/rendering.rs"]
mod rendering;

#[path = "tests/example_authority.rs"]
mod example_authority;

#[test]
fn published_examples_are_executable_case_inputs() {
    let repo = repo_root();
    let descriptors = topic_descriptors();
    let published = validate_examples(&repo, &descriptors).unwrap();
    let selected = example_authority::validate_examples(&repo, &descriptors).unwrap();
    for (case, files) in published {
        for (file, source) in files {
            assert_eq!(selected[&case][&file], source);
        }
    }
}
