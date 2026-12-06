use super::*;
use std::path::PathBuf;

struct StaticGrammar(&'static str);

impl GrammarSource for StaticGrammar {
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
            "Item          ::= ModuleValueDecl | Function | TestDecl | TypeDecl | EffectDecl | HandlerDecl | SchemaDecl | PublicAlias\n",
            "IntLiteral    ::= DecimalLiteral\n",
            "FloatLiteral  ::= DecimalFloatLiteral | HexadecimalFloatLiteral\n",
            "ModuleHeader  ::= \"mod\" ModuleHeaderPath NL\n",
            "UseDecl       ::= \"use\" ModulePath UseAlias? ImportSource? NL\n",
            "UseAlias      ::= \"as\" AliasName\n",
            "AliasName     ::= Identifier\n",
            "ImportSource  ::= \"from\" PackageString\n",
            "ModulePath    ::= Name (\"::\" Name)*\n",
            "PublicAlias   ::= \"pub\" (\"fn\" | \"type\" | \"schema\") Name \"=\" MemberPath NL\n",
            "ModuleValueDecl ::= \"pub\"? \"let\" LowerName \":\" TypeText \"=\" Expr NL\n",
            "Function      ::= \"pub\"? \"fn\" Name FunctionSignature\n",
            "FunctionSignature ::= EffectOnlyBinderList | OrdinaryBinderList\n",
            "OrdinaryBinderList ::= \"<\" TypeBinder (\",\" EffectBinder)? \">\"\n",
            "EffectOnlyBinderList ::= \"<\" EffectBinder \">\"\n",
            "TypeBinder    ::= ordinary identifier\n",
            "EffectBinder  ::= \"effect\" Name\n",
            "TestDecl      ::= \"test\" Name\n",
            "TypeDecl      ::= \"pub\"? \"type\" Name\n",
            "EffectDecl    ::= \"pub\"? \"effect\" Name\n",
            "HandlerDecl   ::= \"pub\"? \"handler\" Name\n",
            "EffectOperation ::= Name \"(\" \")\"\n",
            "Effects       ::= \"effects\" \"[\" \"]\"\n",
            "Perform       ::= \"perform\" MemberPath\n",
            "HandlerOperationClause ::= Name \"(\" \")\"\n",
            "Handle        ::= SingleHandle | ExpressionHandle | BlockHandle\n",
            "SingleHandle  ::= \"handle\" Expr \"with\" HandlerApplication\n",
            "ExpressionHandle ::= \"handle\" Expr \"with\" NL+ HandlerEntries \"end\"\n",
            "BlockHandle   ::= \"handle\" NL+ Body \"with\" NL+ HandlerEntries \"end\"\n",
            "HandlerApplication ::= MemberPath \"(\" \")\"\n",
            "HandlerEntries ::= HandlerApplication (\",\" NL+ HandlerApplication)* \",\"? NL+\n",
            "Body          ::= (DeferStatement | Expr)*\n",
            "DeferStatement ::= \"defer\" Expr NL | \"defer\" NL Body \"end\"\n",
            "Expr          ::= PrimaryExpr\n",
            "BinaryOp      ::= \"+\"\n",
            "PrefixExpr    ::= PrimaryExpr\n",
            "PrimaryExpr   ::= Name\n",
            "BeginExpr     ::= \"begin\" NL Body \"end\"\n",
            "If            ::= \"if\" Expr NL BranchBody ElseIf* Else? \"end\"\n",
            "ElseIf        ::= \"else\" \"if\" Expr NL BranchBody\n",
            "Else          ::= \"else\" NL BranchBody\n",
            "BranchBody    ::= BranchLine+\n",
            "BranchLine    ::= Expr BranchLineEnd\n",
            "BranchLineEnd ::= NL | lookahead(\"end\")\n",
            "Pattern       ::= \"_\"\n",
            "TypeParamList ::= \"<\" Name \">\"\n",
            "VariantRefinementType ::= VariantAlternative (\"|\" VariantAlternative)*\n",
            "VariantAlternative ::= NamedAdtBase RefinementTypeArguments? \"::\" UpperName\n",
            "NamedAdtBase ::= (Name \"::\")* UpperName\n",
            "NamedTypeArguments ::= \"<\" TypeText \">\"\n",
            "RefinementTypeArguments ::= \"<\" TypeText \">\"\n",
            "TypePath ::= Name (\"::\" Name)*\n",
            "Return        ::= \"->\" TypeText\n",
            "ResultBinding ::= Name \":\"\n",
            "TypeVariant   ::= UpperName\n",
            "ConstructorPattern ::= ConstructorName\n",
            "Contract      ::= \"require\" ContractPredicate NL\n",
            "SchemaValidation ::= \"validate\" ContractPredicate NL\n",
            "SchemaFieldWhere ::= \"where\" ContractPredicate\n",
            "SchemaDecl    ::= \"schema\" Name\n",
            "SchemaField   ::= Name \":\" TypeText\n",
            "SchemaFieldType ::= TypeText\n",
            "SchemaDecode  ::= \"decode\" MemberPath \"from\" Expr \"at\" Expr\n",
            "SchemaEncode  ::= \"encode\" MemberPath \"from\" Expr\n",
            "SchemaValidate ::= \"validate\" MemberPath \"from\" Expr \"at\" Expr\n",
            "HoleName      ::= \"_\" identifier-continue+\n",
            "LetPattern    ::= \"_\"\n",
            "PackageString ::= String\n",
        )
    };
}

const MINI_GRAMMAR: &str = mini_grammar!("Module        ::= Item*\n");

type DescriptorMutation = fn(&mut Vec<Descriptor>);

#[test]
fn grammar_parser_groups_continuation_lines() {
    let grammar = parse_grammar("Expr ::= A\n      | B\nName ::= Ident\n").unwrap();
    assert_eq!(grammar[0].name, "Expr");
    assert_eq!(grammar[0].lines, ["Expr ::= A", "      | B"]);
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
            descriptors[0].grammar = &["Module", "Module"]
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

    assert!(parse_grammar("Module ::= Item\nModule ::= Other\n").is_err());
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
    assert!(validate_examples(&repo, &descriptors).is_err());

    let mut descriptors = topic_descriptors();
    descriptors[0].examples = &[ExampleSelection {
        case: "check/manifest-exports",
        display_name: "not selected",
        files: &["unselected.veln"],
    }];
    assert!(validate_examples(&repo, &descriptors).is_err());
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
        .expect("language-reference package must live under tools")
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

mod freshness;
mod rendering;
