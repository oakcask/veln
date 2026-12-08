:- use_module(library(filesex)).
:- use_module(library(readutil)).

:- initialization(main, main).

main(Argv) :-
    (   argv_member("--grammar", Argv)
    ->  print_grammar
    ;   argv_member("--check", Argv)
    ->  check_fixtures,
        argv_after("--check", Argv, AcceptedPaths),
        validate_paths(accepted, AcceptedPaths)
    ;   usage,
        halt(2)
    ).

argv_member(Text, Argv) :-
    member(Value, Argv),
    same_text(Value, Text).

same_text(Value, Text) :-
    string(Value),
    !,
    Value = Text.
same_text(Value, Text) :-
    atom(Value),
    atom_string(Value, Text).

usage :-
    writeln("usage: swipl -q -s docs/specification/source-surface-executable.pl -- --check [accepted-source.veln ...]|--grammar").

check_fixtures :-
    validate_fixtures(accepted, accepted_fixture),
    validate_fixtures(rejected, rejected_fixture).

accepted_fixture(Path) :-
    fixture_path(accepted, Path).

rejected_fixture(Path) :-
    fixture_path(rejected, Path).

fixture_path(Outcome, Path) :-
    directory_file_path('docs/specification/source-surface-fixtures', Outcome, Dir),
    exists_directory(Dir),
    directory_files(Dir, Entries),
    include(veln_file, Entries, Files),
    member(Name, Files),
    directory_file_path(Dir, Name, Path).

validate_fixtures(Expected, FixturePredicate) :-
    findall(Path, call(FixturePredicate, Path), Paths),
    Paths \= [],
    sort(Paths, Sorted),
    validate_paths(Expected, Sorted).

validate_paths(Expected, Paths) :-
    findall(
        Path-Actual,
        (
            member(Path, Paths),
            fixture_outcome(Path, Actual),
            Actual \= Expected
        ),
        Failures
    ),
    report_fixture_failures(Expected, Failures).

veln_file(Name) :-
    file_name_extension(_, veln, Name).

fixture_outcome(Path, Actual) :-
    setup_call_cleanup(
        open(Path, read, Stream),
        read_string(Stream, _, Text),
        close(Stream)
    ),
    (   parse_source_text(Text)
    ->  Actual = accepted
    ;   Actual = rejected
    ).

report_fixture_failures(_, []).
report_fixture_failures(Expected, Failures) :-
    Failures \= [],
    forall(
        member(Path-Actual, Failures),
        format(user_error, "~w: expected ~w, got ~w~n", [Path, Expected, Actual])
    ),
    halt(1).

argv_after(Text, Argv, Values) :-
    append(_, [Value | Values], Argv),
    same_text(Value, Text),
    !.

parse_source_text(Text) :-
    string_chars(Text, Chars),
    phrase(tokens(Tokens), Chars),
    \+ member(t(invalid, _), Tokens),
    phrase(source_file, Tokens).

print_grammar :-
    forall(grammar_line(_, Line), writeln(Line)).

grammar_line(10, "Module        ::= ModuleHeader? UseDecl* Item*").
grammar_line(20, "ModuleHeader  ::= \"mod\" ModuleHeaderPath NL").
grammar_line(30, "UseDecl       ::= \"use\" ModulePath UseAlias? ImportSource? NL").
grammar_line(32, "UseAlias      ::= \"as\" AliasName").
grammar_line(33, "AliasName     ::= Identifier").
grammar_line(35, "ImportSource  ::= \"from\" PackageString").
grammar_line(37, "ModuleHeaderPath ::= ModuleHeaderSegment (\"::\" ModuleHeaderSegment)*").
grammar_line(38, "ModuleHeaderSegment ::= Name | HoleName").
grammar_line(39, "HoleName      ::= \"_\" identifier-continue+").
grammar_line(40, "ModulePath    ::= Name (\"::\" Name)*").
grammar_line(45, "PackageString ::= String").
grammar_line(47, "IntLiteral    ::= DecimalLiteral | BinaryLiteral | HexadecimalLiteral").
grammar_line(47, "DecimalLiteral ::= ASCII decimal digit+").
grammar_line(47, "BinaryLiteral ::= \"0b\" (\"0\" | \"1\")+").
grammar_line(47, "HexadecimalLiteral ::= \"0x\" ASCII hexadecimal digit+").
grammar_line(48, "FloatLiteral  ::= DecimalFloatLiteral | HexadecimalFloatLiteral").
grammar_line(48, "DecimalFloatLiteral ::= ASCII decimal digit+ (\".\" ASCII decimal digit+ DecimalExponent? | DecimalExponent)").
grammar_line(48, "DecimalExponent ::= (\"e\" | \"E\") (\"+\" | \"-\")? ASCII decimal digit+").
grammar_line(48, "HexadecimalFloatLiteral ::= \"0x\" HexadecimalSignificand BinaryExponent").
grammar_line(48, "HexadecimalSignificand ::= ASCII hexadecimal digit+ (\".\" ASCII hexadecimal digit*)? | \".\" ASCII hexadecimal digit+").
grammar_line(48, "BinaryExponent ::= (\"p\" | \"P\") (\"+\" | \"-\")? ASCII decimal digit+").
grammar_line(50, "Item          ::= ModuleValueDecl | Function | TestDecl | EffectDecl | HandlerDecl | TypeDecl | SchemaDecl | PublicAlias").
grammar_line(55, "ModuleValueDecl ::= \"pub\"? \"let\" ModuleBindingName \":\" TypeText \"=\" Expr DeclarationEnd").
grammar_line(55, "DeclarationEnd ::= NL | EOF").
grammar_line(56, "ModuleBindingName ::= ordinary identifier with ASCII lowercase initial").
grammar_line(60, "Function      ::= \"pub\"? \"fn\" Name FunctionSignature NL").
grammar_line(70, "                  Contract* Body \"end\" NL?").
grammar_line(71, "FunctionSignature ::= \"(\" ParamList? \")\" Return? Effects? CallsiteModifier?").
grammar_line(72, "                    | EffectOnlyBinderList \"(\" ParamList? \")\" Return? Effects? CallsiteModifier?").
grammar_line(73, "                    | OrdinaryBinderList \"(\" FixedParamList? \")\" Return? Effects?").
grammar_line(80, "TestDecl      ::= \"test\" Name \"(\" \")\" Return Effects? NL").
grammar_line(90, "                  Contract* Body \"end\" NL?").
grammar_line(100, "TypeDecl      ::= \"pub\"? \"type\" Name TypeParamList? NL TypeVariant* \"end\" NL?").
grammar_line(101, "EffectDecl    ::= \"pub\"? \"effect\" Name NL EffectOperation+ \"end\" NL?").
grammar_line(101, "EffectOperation ::= Name \"(\" EffectParamList? \")\" \"->\" TypeText NL").
grammar_line(101, "EffectParamList ::= Name \":\" TypeText (\",\" Name \":\" TypeText)*").
grammar_line(101, "HandlerDecl   ::= \"pub\"? \"handler\" Name \"(\" ParamList? \")\" \"for\" MemberPath Effects? NL HandlerOperationClause+ \"end\" NL?").
grammar_line(101, "HandlerOperationClause ::= Name \"(\" HandlerOperationParams? \")\" \"=>\" Expr NL").
grammar_line(101, "HandlerOperationParams ::= Name (\",\" Name)*").
grammar_line(102, "SchemaDecl    ::= \"pub\"? \"schema\" Name NL SchemaFormat? SchemaField+ SchemaValidation? \"end\" NL?").
grammar_line(103, "SchemaFormat  ::= \"format\" \"binary\" NL").
grammar_line(104, "SchemaField   ::= Name \":\" SchemaFieldType SchemaFieldWhere? NL").
grammar_line(105, "SchemaFieldType ::= TypeText | LowercaseSchemaPrimitive | LowercaseReservedBitsPrimitive | ReservedBitsPrimitive | ByteViewPrimitive | RepeatPrimitive | CanonicalRepeatPrimitive | DispatchPrimitive | ExtensionDispatchPrimitive").
grammar_line(106, "LowercaseSchemaPrimitive ::= \"uint\" IntLiteral (\"be\" | \"le\")?").
grammar_line(106, "LowercaseReservedBitsPrimitive ::= \"uint\" IntLiteral (\"be\" | \"le\")? \"reserves\" IntLiteral").
grammar_line(106, "ReservedBitsPrimitive ::= \"ReservedBits\" \"(\" IntLiteral \",\" IntLiteral \")\"").
grammar_line(106, "ByteViewPrimitive ::= \"ByteView\" \"(\" CountExpr \")\"").
grammar_line(106, "RepeatPrimitive ::= \"Repeat\" \"(\" CountExpr \",\" SchemaFieldType \")\"").
grammar_line(106, "CanonicalRepeatPrimitive ::= \"[\" SchemaFieldType \";\" CountExpr \"]\"").
grammar_line(106, "DispatchPrimitive ::= \"Dispatch\" \"(\" SchemaFieldReference (\",\" SchemaFieldReference)? \",\" DispatchCases \")\"").
grammar_line(106, "ExtensionDispatchPrimitive ::= \"ExtensionDispatch\" \"(\" SchemaFieldReference \",\" SchemaFieldReference \",\" DispatchCases \")\"").
grammar_line(106, "DispatchCases ::= IntLiteral \"=>\" SchemaFieldType (\",\" IntLiteral \"=>\" SchemaFieldType)*").
grammar_line(106, "CountExpr ::= IntLiteral | SchemaFieldReference | SchemaFieldReference (\"-\" | \"+\" | \"*\" | \"/\") SchemaFieldReference").
grammar_line(106, "SchemaFieldReference ::= Name (\".\" Name)*").
grammar_line(107, "SchemaFieldWhere ::= \"where\" (SchemaPredicate | ByteViewMultiplePredicate)").
grammar_line(107, "ByteViewMultiplePredicate ::= \"payload_count\" \"multiple\" \"of\" (Name | IntLiteral)").
grammar_line(107, "SchemaValidation ::= \"validate\" SchemaPredicate NL").
grammar_line(108, "PublicAlias   ::= \"pub\" (\"fn\" | \"type\" | \"schema\") Name \"=\" MemberPath NL").
grammar_line(110, "TypeParamList ::= \"<\" Name (\",\" Name)* \",\"? \">\"").
grammar_line(111, "TypeText      ::= VariantRefinementType | NamedType | UnitType | RecordType | FunctionType").
grammar_line(111, "NamedType     ::= TypePath NamedTypeArguments?").
grammar_line(111, "UnitType      ::= \"(\" \")\"").
grammar_line(111, "RecordType    ::= \"{\" RecordTypeFields? \"}\"").
grammar_line(111, "RecordTypeFields ::= RecordTypeField (\",\" RecordTypeField)* \",\"?").
grammar_line(111, "RecordTypeField ::= FieldName \":\" TypeText").
grammar_line(111, "FieldName      ::= Name | \"effect\"").
grammar_line(111, "FunctionType  ::= \"fn\" \"(\" FunctionTypeParams? \")\" \"->\" TypeText Effects?").
grammar_line(111, "FunctionTypeParams ::= FunctionTypeParam (\",\" FunctionTypeParam)* \",\"?").
grammar_line(111, "FunctionTypeParam ::= Name \":\" TypeText | TypeText | \"...\" TypeText?").
grammar_line(111, "VariantRefinementType ::= VariantAlternative (\"|\" VariantAlternative)*").
grammar_line(111, "VariantAlternative ::= NamedAdtBase \"::\" UpperName | TypePath RefinementTypeArguments \"::\" UpperName").
grammar_line(111, "NamedAdtBase  ::= (Name \"::\")* UpperName").
grammar_line(111, "NamedTypeArguments ::= \"<\" TypeText (\",\" TypeText)* \",\"? \">\"").
grammar_line(111, "RefinementTypeArguments ::= \"<\" TypeText (\",\" TypeText)* \">\"").
grammar_line(111, "TypePath      ::= Name (\"::\" Name)*").
grammar_line(112, "OrdinaryBinderList ::= \"<\" TypeBinder (\",\" TypeBinder)* (\",\" EffectBinder)? \",\"? \">\"").
grammar_line(112, "EffectOnlyBinderList ::= \"<\" EffectBinder \",\"? \">\"").
grammar_line(113, "TypeBinder    ::= ordinary identifier").
grammar_line(114, "EffectBinder  ::= \"effect\" Name").
grammar_line(120, "TypeVariant   ::= \"pub\"? UpperName TypeVariantFields? NL").
grammar_line(130, "TypeVariantFields ::= \"(\" TypeVariantField (\",\" TypeVariantField)* \",\"? \")\"").
grammar_line(140, "                  | \"{\" TypeVariantField (\",\" TypeVariantField)* \",\"? \"}\"").
grammar_line(145, "TypeVariantField ::= Name \":\" TypeText | TypeText").
grammar_line(150, "ParamList     ::= Param (\",\" Param)* \",\"?").
grammar_line(160, "Param         ::= Name (\":\" (VariadicMarker TypeText? | TypeText))?").
grammar_line(162, "FixedParamList ::= FixedParam (\",\" FixedParam)* \",\"?").
grammar_line(163, "FixedParam    ::= Name (\":\" TypeText)?").
grammar_line(165, "VariadicMarker ::= \"...\"").
grammar_line(170, "Return        ::= \"->\" ResultBinding? TypeText").
grammar_line(180, "ResultBinding ::= Name \":\"").
grammar_line(190, "Effects       ::= \"effects\" \"[\" EffectList? \"]\"").
grammar_line(195, "CallsiteModifier ::= \"callsite\"").
grammar_line(200, "EffectList    ::= EffectEntry (\",\" EffectEntry)* \",\"?").
grammar_line(205, "EffectEntry   ::= MemberPath | \"...\" Name").
grammar_line(210, "Contract      ::= (\"require\" | \"ensure\" | \"invariant\") FunctionContractPredicate NL").
grammar_line(211, "FunctionContractPredicate ::= FunctionContractPredicatePrefix (FunctionContractPredicateOp FunctionContractPredicatePrefix)*").
grammar_line(212, "FunctionContractPredicateOp ::= SchemaPredicateOp | \"%\"").
grammar_line(212, "FunctionContractPredicatePrefix ::= (\"not\" | \"-\" | \"~\") FunctionContractPredicatePrefix | FunctionContractPredicatePostfix").
grammar_line(212, "FunctionContractPredicatePostfix ::= FunctionContractPredicatePrimary (FunctionContractPredicateCall | FieldAccess)*").
grammar_line(212, "FunctionContractPredicatePrimary ::= Literal | NamePath | \"perform\" MemberPath \"::\" Name FunctionContractPredicateCall | \"(\" FunctionContractPredicate \")\" | \"()\"").
grammar_line(212, "FunctionContractPredicateCall ::= \"(\" FunctionContractPredicate (\",\" FunctionContractPredicate)* \",\"? \")\" | \"(\" \")\"").
grammar_line(213, "SatisfyPredicate ::= SatisfyPredicatePrefix (SatisfyPredicateOp SatisfyPredicatePrefix)*").
grammar_line(214, "SatisfyPredicateOp ::= SchemaPredicateOp | \"%\"").
grammar_line(214, "SatisfyPredicatePrefix ::= (\"not\" | \"-\" | \"~\") SatisfyPredicatePrefix | SatisfyPredicatePostfix").
grammar_line(214, "SatisfyPredicatePostfix ::= SatisfyPredicatePrimary (SatisfyPredicateCall | FieldAccess)*").
grammar_line(214, "SatisfyPredicatePrimary ::= Literal | NamePath | \"perform\" MemberPath \"::\" Name SatisfyPredicateCall | \"(\" SatisfyPredicate \")\" | \"()\"").
grammar_line(214, "SatisfyPredicateCall ::= \"(\" SatisfyPredicate (\",\" SatisfyPredicate)* \",\"? \")\" | \"(\" \")\"").
grammar_line(215, "SchemaPredicate ::= SchemaPredicatePrefix (SchemaPredicateOp SchemaPredicatePrefix)*").
grammar_line(216, "SchemaPredicateOp ::= \"or\" | \"and\" | \"|\" | \"^\" | \"&\" | \"==\" | \"!=\"").
grammar_line(217, "                  | \"<\" | \"<=\" | \">\" | \">=\" | \"<<\" | \">>\" | \">>>\"").
grammar_line(218, "                  | \"+\" | \"-\" | \"*\" | \"/\"").
grammar_line(219, "SchemaPredicatePrefix ::= (\"not\" | \"-\" | \"~\") SchemaPredicatePrefix | SchemaPredicatePostfix").
grammar_line(219, "SchemaPredicatePostfix ::= SchemaPredicatePrimary (SchemaPredicateCall | FieldAccess)*").
grammar_line(219, "SchemaPredicatePrimary ::= Literal | NamePath | \"perform\" MemberPath \"::\" Name SchemaPredicateCall | \"(\" SchemaPredicate \")\" | \"()\"").
grammar_line(219, "SchemaPredicateCall ::= \"(\" SchemaPredicate (\",\" SchemaPredicate)* \",\"? \")\" | \"(\" \")\"").
grammar_line(220, "Body          ::= (LetLine | DeferStatement | ExprLine)*").
grammar_line(230, "LetLine       ::= \"let\" LetPattern (\":\" TypeText)? \"=\" Expr NL").
grammar_line(235, "DeferStatement ::= \"defer\" Expr NL | \"defer\" NL Body \"end\" NL?").
grammar_line(240, "LetPattern    ::= \"_\" | BindingName | ConstructorPattern | RecordPattern").
grammar_line(250, "ExprLine      ::= Expr NL").
grammar_line(260, "Expr          ::= PrefixExpr (BinaryOp PrefixExpr)*").
grammar_line(265, "BinaryOp      ::= \"|>\" | \"or\" | \"and\" | \"|\" | \"^\" | \"&\" | \"==\" | \"!=\"").
grammar_line(266, "                  | \"<\" | \"<=\" | \">\" | \">=\" | \"<<\" | \">>\" | \">>>\"").
grammar_line(267, "                  | \"+\" | \"-\" | \"*\" | \"/\" | \"%\"").
grammar_line(270, "PrefixExpr    ::= (\"not\" | \"-\" | \"~\") PrefixExpr | PostfixExpr").
grammar_line(280, "PostfixExpr   ::= PrimaryExpr (Call | TypeArgs | FieldAccess | \"?\")*").
grammar_line(290, "PrimaryExpr   ::= Hole | Literal | NamePath | Perform | Handle | SchemaDecode | SchemaEncode | SchemaValidate | BeginExpr | \"(\" Expr \")\" | \"()\"").
grammar_line(300, "                  | Record | Dict | List | Match | If").
grammar_line(300, "Hole          ::= (\"_\" | HoleName) SatisfyClause?").
grammar_line(300, "SatisfyClause ::= \"satisfy\" Name \"=>\" SatisfyPredicate").
grammar_line(301, "BeginExpr     ::= \"begin\" NL CleanupBody \"end\"").
grammar_line(302, "CleanupBody   ::= (CleanupLetLine | CleanupDefer | CleanupExprLine)*").
grammar_line(302, "CleanupLetLine ::= \"let\" LetPattern (\":\" TypeText)? \"=\" CleanupExprLine").
grammar_line(302, "CleanupDefer  ::= \"defer\" Expr CleanupLineEnd | \"defer\" NL CleanupBody \"end\" NL?").
grammar_line(302, "CleanupExprLine ::= Expr CleanupLineEnd").
grammar_line(302, "CleanupLineEnd ::= NL | lookahead(\"end\")").
grammar_line(305, "SchemaDecode  ::= \"decode\" MemberPath \"from\" Expr \"at\" Expr").
grammar_line(307, "SchemaEncode  ::= \"encode\" MemberPath \"from\" Expr").
grammar_line(309, "SchemaValidate ::= \"validate\" MemberPath \"from\" Expr \"at\" Expr").
grammar_line(308, "Perform       ::= \"perform\" MemberPath \"::\" Name \"(\" ArgList? \")\"").
grammar_line(309, "Handle        ::= SingleHandle | ExpressionHandle | BlockHandle").
grammar_line(309, "SingleHandle  ::= \"handle\" Expr DelimitedNL* \"with\" HandlerApplication").
grammar_line(309, "DelimitedNL   ::= NL while a grouping delimiter is open and no expression block is open").
grammar_line(309, "ExpressionHandle ::= \"handle\" Expr DelimitedNL* \"with\" NL+ HandlerEntries \"end\"").
grammar_line(309, "BlockHandle   ::= \"handle\" NL+ Body \"with\" NL+ HandlerEntries \"end\"").
grammar_line(309, "HandlerApplication ::= MemberPath DelimitedNL* \"(\" ArgList? \")\"").
grammar_line(309, "HandlerEntries ::= HandlerApplication (\",\" NL+ HandlerApplication)* \",\"? NL+").
grammar_line(310, "Call          ::= \"(\" ArgList? \")\"").
grammar_line(320, "ArgList       ::= Expr (\",\" Expr)* \",\"?").
grammar_line(330, "TypeArgs      ::= \"<\" TypeText (\",\" TypeText)* \",\"? \">\"").
grammar_line(340, "FieldAccess   ::= \".\" Name").
grammar_line(350, "Record        ::= \"{\" (Name \":\" Expr) (\",\" Name \":\" Expr)* \",\"? \"}\"").
grammar_line(360, "Dict          ::= \"{\" Expr \":\" Expr (\",\" Expr \":\" Expr)* \",\"? \"}\"").
grammar_line(370, "List          ::= \"[\" ArgList? \"]\"").
grammar_line(380, "Match         ::= \"match\" Expr NL MatchArm+ \"end\"").
grammar_line(390, "MatchArm      ::= Pattern \"=>\" Expr NL+").
grammar_line(400, "If            ::= \"if\" Expr NL BranchBody ElseIf* Else? \"end\"").
grammar_line(410, "ElseIf        ::= \"else\" \"if\" Expr NL BranchBody").
grammar_line(415, "Else          ::= \"else\" NL BranchBody").
grammar_line(421, "BranchBody    ::= BranchLine+").
grammar_line(422, "BranchLine    ::= \"let\" LetPattern (\":\" TypeText)? \"=\" Expr BranchLineEnd | \"defer\" Expr BranchLineEnd | \"defer\" NL CleanupBody \"end\" NL? | Expr BranchLineEnd").
grammar_line(423, "BranchLineEnd ::= NL | lookahead(\"else\") | lookahead(\"end\")").
grammar_line(420, "Pattern       ::= \"_\" | BindingName | Literal | ConstructorPattern | RecordPattern").
grammar_line(430, "ConstructorPattern ::= ConstructorName \"(\" PatternList? \")\" | ConstructorName").
grammar_line(440, "ConstructorName ::= UpperName | Name \"::\" Name (\"::\" Name)*").
grammar_line(450, "RecordPattern ::= \"{\" PatternFieldList? \"}\"").
grammar_line(460, "PatternList   ::= Pattern (\",\" Pattern)* \",\"?").
grammar_line(470, "PatternFieldList ::= PatternField (\",\" PatternField)* \",\"?").
grammar_line(460, "PatternField  ::= Name \":\" Pattern").
grammar_line(470, "MemberPath    ::= Name (\"::\" Name)*").

tokens(Tokens) -->
    raw_tokens(RawTokens),
    { classify_structural_tokens(RawTokens, Tokens) }.

raw_tokens(Tokens) -->
    trivia,
    (   one_token(Token0)
    ->  { Tokens = [Token0 | Rest] },
        raw_tokens(Rest)
    ;   [],
        { Tokens = [] }
    ).

classify_structural_tokens(RawTokens, Tokens) :-
    classify_structural_tokens(
        RawTokens,
        structural_state(0, [], [], none, none, false),
        Tokens
    ).

classify_structural_tokens([], _, []).
classify_structural_tokens([Token0 | Rest], State0, [Token | Tokens]) :-
    Rest = [Next | _],
    !,
    classify_structural_token(Token0, Next, State0, Token, State),
    classify_structural_tokens(Rest, State, Tokens).
classify_structural_tokens([Token0], State0, [Token]) :-
    classify_structural_token(Token0, none, State0, Token, _).

classify_structural_token(
    t(nl, Text),
    _,
    structural_state(Depth, Blocks0, Candidates0, Continued0, Previous, PreviousHandle),
    t(NewlineKind, Text),
    structural_state(Depth, Blocks, Candidates, Continued, nl, false)
) :-
    structural_newline_kind(Depth, Blocks0, Continued0, Previous, PreviousHandle, NewlineKind),
    structural_newline_state(
        Depth,
        Blocks0,
        Candidates0,
        Continued0,
        Previous,
        PreviousHandle,
        Blocks,
        Candidates,
        Continued
    ),
    !.
classify_structural_token(
    Token,
    Next,
    structural_state(Depth0, Blocks0, Candidates0, Continued0, Previous, _),
    Token,
    structural_state(Depth, Blocks, Candidates, Continued, Kind, HandleStarted)
) :-
    Token = t(Kind, _),
    structural_non_newline_state(
        Kind,
        Next,
        Depth0,
        Blocks0,
        Candidates0,
        Continued0,
        Previous,
        Depth,
        Blocks,
        Candidates,
        Continued,
        HandleStarted
    ).

structural_newline_kind(_, [_ | _], _, _, _, nl) :- !.
structural_newline_kind(_, _, _, _, true, nl) :- !.
structural_newline_kind(_, _, false, with, _, nl) :- !.
structural_newline_kind(Depth, _, _, _, _, delimited_nl) :- Depth > 0, !.
structural_newline_kind(_, _, _, _, _, nl).

structural_newline_state(
    Depth,
    Blocks0,
    [candidate(_, CandidateDepth) | Candidates],
    Continued,
    _,
    true,
    [block(handle, Depth) | Blocks0],
    [candidate(true, CandidateDepth) | Candidates],
    Continued
) :- !.
structural_newline_state(
    Depth,
    Blocks0,
    Candidates,
    false,
    with,
    false,
    [block(handle, Depth) | Blocks0],
    Candidates,
    none
) :- !.
structural_newline_state(
    0,
    [],
    _,
    _,
    _,
    false,
    [],
    [],
    none
) :- !.
structural_newline_state(_, Blocks, Candidates, Continued, _, _, Blocks, Candidates, Continued).

structural_non_newline_state(
    Kind,
    Next,
    Depth0,
    Blocks0,
    Candidates0,
    Continued0,
    Previous,
    Depth,
    Blocks,
    Candidates,
    Continued,
    HandleStarted
) :-
    token_delimiter_depth(Kind, Depth0, Depth1),
    structural_block_state(Kind, Next, Previous, Depth1, Blocks0, Blocks1),
    structural_handle_state(
        Kind,
        Next,
        Blocks1,
        Candidates0,
        Continued0,
        Previous,
        Candidates,
        Continued,
        HandleStarted
    ),
    Depth = Depth1,
    Blocks = Blocks1.

structural_block_state(end, _, _, Depth, [block(_, Depth) | Blocks], Blocks) :- !.
structural_block_state(begin, _, _, Depth, Blocks, [block(begin, Depth) | Blocks]) :- !.
structural_block_state(
    defer,
    t(nl, _),
    nl,
    Depth,
    [Parent | Blocks],
    [block(defer, Depth), Parent | Blocks]
) :- !.
structural_block_state(match, _, _, Depth, Blocks, [block(match, Depth) | Blocks]) :- !.
structural_block_state(if, _, else, _, Blocks, Blocks) :- !.
structural_block_state(if, _, _, Depth, Blocks, [block(if, Depth) | Blocks]) :- !.
structural_block_state(_, _, _, _, Blocks, Blocks).
structural_handle_state(
    handle,
    Next,
    Blocks,
    Candidates,
    Continued,
    Previous,
    [candidate(false, BlockDepth) | Candidates],
    Continued,
    true
) :-
    Previous \= dot,
    Previous \= double_colon,
    Next \= t(double_colon, _),
    length(Blocks, BlockDepth),
    !.
structural_handle_state(
    with,
    _,
    _,
    [candidate(Started, _) | Candidates],
    _,
    _,
    Candidates,
    Started,
    false
) :- !.
structural_handle_state(_, _, _, Candidates, Continued, _, Candidates, Continued, false).

token_delimiter_depth(Kind, Depth0, Depth) :-
    memberchk(Kind, [lparen, lbracket, lbrace]),
    !,
    Depth is Depth0 + 1.
token_delimiter_depth(Kind, Depth0, Depth) :-
    memberchk(Kind, [rparen, rbracket, rbrace]),
    !,
    Depth is max(0, Depth0 - 1).
token_delimiter_depth(_, Depth, Depth).

trivia --> trivia_char, !, trivia.
trivia --> comment, !, trivia.
trivia --> [].

trivia_char --> [Char], { memberchk(Char, [' ', '\t', '\r']) }.

comment --> ['#'], comment_tail.
comment_tail --> [Char], { Char \= '\n' }, !, comment_tail.
comment_tail --> [].

one_token(t(nl, "\n")) --> ['\n'].
one_token(Token) --> string_token(Token).
one_token(Token) --> number_token(Token).
one_token(Token) --> ident_token(Token).
one_token(Token) --> underscore_token(Token).
one_token(t(double_colon, "::")) --> [':', ':'].
one_token(t(arrow, "->")) --> ['-', '>'].
one_token(t(fat_arrow, "=>")) --> ['=', '>'].
one_token(t(equal_equal, "==")) --> ['=', '='].
one_token(t(bang_equal, "!=")) --> ['!', '='].
one_token(t(less_equal, "<=")) --> ['<', '='].
one_token(t(greater_equal, ">=")) --> ['>', '='].
one_token(t(pipe_greater, "|>")) --> ['|', '>'].
one_token(t(shift_left, "<<")) --> ['<', '<'].
one_token(t(lparen, "(")) --> ['('].
one_token(t(rparen, ")")) --> [')'].
one_token(t(lbracket, "[")) --> ['['].
one_token(t(rbracket, "]")) --> [']'].
one_token(t(lbrace, "{")) --> ['{'].
one_token(t(rbrace, "}")) --> ['}'].
one_token(t(comma, ",")) --> [','].
one_token(t(semicolon, ";")) --> [';'].
one_token(t(colon, ":")) --> [':'].
one_token(t(dot, ".")) --> ['.'].
one_token(t(question, "?")) --> ['?'].
one_token(t(equal, "=")) --> ['='].
one_token(t(less, "<")) --> ['<'].
one_token(t(greater, ">")) --> ['>'].
one_token(t(plus, "+")) --> ['+'].
one_token(t(minus, "-")) --> ['-'].
one_token(t(star, "*")) --> ['*'].
one_token(t(slash, "/")) --> ['/'].
one_token(t(percent, "%")) --> ['%'].
one_token(t(pipe, "|")) --> ['|'].
one_token(t(caret, "^")) --> ['^'].
one_token(t(ampersand, "&")) --> ['&'].
one_token(t(tilde, "~")) --> ['~'].
one_token(t(invalid, Text)) --> [Char], { string_chars(Text, [Char]) }.

string_token(t(string, Text)) -->
    ['"'],
    string_tail(Chars),
    { string_chars(Text, ['"' | Chars]) }.

string_tail(['"']) --> ['"'], !.
string_tail(['\\', Char | Rest]) --> ['\\', Char], !, string_tail(Rest).
string_tail([Char | Rest]) --> [Char], { Char \= '\n' }, !, string_tail(Rest).
string_tail([]) --> [].

number_token(t(int, Text)) -->
    ['0', 'b'],
    binary_digit(First),
    binary_digits(Rest),
    { string_chars(Text, ['0', 'b', First | Rest]) }.
number_token(t(float, Text)) -->
    ['0', 'x'],
    hexadecimal_significand(Significand),
    hexadecimal_exponent(Exponent),
    {
        append([['0', 'x'], Significand, Exponent], Chars),
        string_chars(Text, Chars)
    }.
number_token(t(invalid, Text)) -->
    ['0', 'x'],
    hexadecimal_digit(First),
    hexadecimal_digits(Rest),
    ['.'],
    ident_continue(Suffix),
    {
        append([['0', 'x', First | Rest], ['.'], Suffix], Chars),
        string_chars(Text, Chars)
    }.
number_token(t(int, Text)) -->
    ['0', 'x'],
    hexadecimal_digit(First),
    hexadecimal_digits(Rest),
    { string_chars(Text, ['0', 'x', First | Rest]) }.
number_token(t(invalid, Text)) -->
    digit(First),
    digits(Rest),
    ['.'],
    decimal_exponent_candidate(Exponent),
    {
        append([[First | Rest], ['.'], Exponent], Chars),
        string_chars(Text, Chars)
    }.
number_token(t(float, Text)) -->
    digit(First),
    digits(Rest),
    ['.'],
    digit(FloatFirst),
    digits(FloatRest),
    decimal_exponent(Exponent),
    {
        append([[First | Rest], ['.'], [FloatFirst | FloatRest], Exponent], Chars),
        string_chars(Text, Chars)
    }.
number_token(t(float, Text)) -->
    digit(First),
    digits(Rest),
    decimal_exponent_required(Exponent),
    {
        append([[First | Rest], Exponent], Chars),
        string_chars(Text, Chars)
    }.
number_token(t(int, Text)) -->
    digit(First),
    digits(Rest),
    { string_chars(Text, [First | Rest]) }.

digit(Char) --> [Char], { char_type(Char, digit) }.
digits([Char | Rest]) --> digit(Char), !, digits(Rest).
digits([]) --> [].

decimal_exponent(Exponent) --> decimal_exponent_required(Exponent), !.
decimal_exponent([]) --> [].

decimal_exponent_required([Marker | Rest]) -->
    [Marker],
    { memberchk(Marker, ['e', 'E']) },
    exponent_sign(Sign),
    digit(First),
    digits(Digits),
    { append(Sign, [First | Digits], Rest) }.

decimal_exponent_candidate([Marker | Rest]) -->
    [Marker],
    { memberchk(Marker, ['e', 'E']) },
    exponent_sign(Sign),
    ident_continue(Suffix),
    { append(Sign, Suffix, Rest) }.

hexadecimal_significand(Chars) -->
    hexadecimal_digit(First),
    hexadecimal_digits(Rest),
    hexadecimal_fraction(Fraction),
    { append([First | Rest], Fraction, Chars) }.
hexadecimal_significand(['.', First | Rest]) -->
    ['.'],
    hexadecimal_digit(First),
    hexadecimal_digits(Rest).

hexadecimal_fraction(['.' | Digits]) --> ['.'], hexadecimal_digits(Digits), !.
hexadecimal_fraction([]) --> [].

hexadecimal_exponent([Marker | Rest]) -->
    [Marker],
    { memberchk(Marker, ['p', 'P']) },
    exponent_sign(Sign),
    digit(First),
    digits(Digits),
    { append(Sign, [First | Digits], Rest) }.

exponent_sign([Sign]) --> [Sign], { memberchk(Sign, ['+', '-']) }, !.
exponent_sign([]) --> [].

binary_digit(Char) --> [Char], { memberchk(Char, ['0', '1']) }.
binary_digits([Char | Rest]) --> binary_digit(Char), !, binary_digits(Rest).
binary_digits([]) --> [].

hexadecimal_digit(Char) -->
    [Char],
    { char_type(Char, digit) ; memberchk(Char, ['a', 'b', 'c', 'd', 'e', 'f', 'A', 'B', 'C', 'D', 'E', 'F']) }.
hexadecimal_digits([Char | Rest]) --> hexadecimal_digit(Char), !, hexadecimal_digits(Rest).
hexadecimal_digits([]) --> [].

ident_token(t(Kind, Text)) -->
    [First],
    { char_type(First, alpha) },
    ident_continue(Rest),
    {
        string_chars(Text, [First | Rest]),
        keyword_kind(Text, Kind)
    }.

ident_continue([Char | Rest]) -->
    [Char],
    { ident_continue_char(Char) },
    !,
    ident_continue(Rest).
ident_continue([]) --> [].

ident_continue_char(Char) :-
    char_type(Char, alnum) ; Char = '_'.

keyword_kind("pub", pub).
keyword_kind("fn", fn).
keyword_kind("type", type).
keyword_kind("schema", schema).
keyword_kind("codec", codec).
keyword_kind("for", for).
keyword_kind("decode", decode).
keyword_kind("encode", encode).
keyword_kind("derive", derive).
keyword_kind("with", with).
keyword_kind("format", format).
keyword_kind("where", where).
keyword_kind("test", test).
keyword_kind("effect", effect).
keyword_kind("effects", effects).
keyword_kind("callsite", callsite).
keyword_kind("perform", perform).
keyword_kind("handler", handler).
keyword_kind("handle", handle).
keyword_kind("let", let).
keyword_kind("defer", defer).
keyword_kind("begin", begin).
keyword_kind("end", end).
keyword_kind("require", require).
keyword_kind("ensure", ensure).
keyword_kind("invariant", invariant).
keyword_kind("mod", mod).
keyword_kind("use", use).
keyword_kind("from", from).
keyword_kind("at", at).
keyword_kind("match", match).
keyword_kind("if", if).
keyword_kind("else", else).
keyword_kind("or", or).
keyword_kind("and", and).
keyword_kind("not", not).
keyword_kind(_, ident).

underscore_token(t(hole, Text)) -->
    ['_'],
    [First],
    { ident_continue_char(First) },
    !,
    ident_continue(Rest),
    { string_chars(Text, ['_', First | Rest]) }.
underscore_token(t(underscore, "_")) --> ['_'].

source_file --> nls, module_header, use_decls, items, nls.

module_header --> tok(mod), module_header_path, nl, !.
module_header --> [].

use_decls --> use_decl, !, nls, use_decls.
use_decls --> [].
use_decl --> tok(use), module_path, use_alias, import_source, nl.

use_alias --> ident_text("as"), alias_name, !.
use_alias --> [].
alias_name --> ident.
alias_name --> tok(hole).
alias_name --> tok(underscore).

import_source --> tok(from), tok(string), !.
import_source --> [].

items --> item, !, items.
items --> [].
item --> nls, function_decl.
item --> nls, test_decl.
item --> nls, effect_decl.
item --> nls, handler_decl.
item --> nls, type_decl.
item --> nls, schema_decl.
item --> nls, public_alias.
item --> nls, module_value_decl.

module_value_decl -->
    visibility,
    tok(let),
    module_binding_name,
    tok(colon),
    type_text_until([equal]),
    tok(equal),
    expr,
    declaration_end.

declaration_end --> nl, !.
declaration_end --> eof.

function_decl -->
    visibility,
    tok(fn),
    ident,
    function_binders_opt(Generic),
    tok(lparen),
    function_params_opt(Generic),
    tok(rparen),
    return_opt,
    effects_opt,
    function_callsite_modifier_opt(Generic),
    nl,
    contracts,
    body,
    tok(end),
    newline_opt.

function_binders_opt(Generic) --> function_binder_list(Generic), !.
function_binders_opt(no_types) --> [].
function_binder_list(has_types) -->
    tok(less),
    ordinary_identifier_text(Name),
    function_type_binder_rest([Name], ReversedNames),
    tok(greater),
    { reverse(ReversedNames, Names) },
    { all_unique(Names) }.
function_binder_list(no_types) -->
    tok(less),
    tok(effect),
    identifier_text(_),
    trailing_comma_opt,
    tok(greater).
function_type_binder_rest(ReversedNames, Names) -->
    tok(comma),
    tok(effect),
    identifier_text(EffectName),
    trailing_comma_opt,
    { Names = [EffectName | ReversedNames] },
    !.
function_type_binder_rest(ReversedNames, Names) -->
    tok(comma),
    ordinary_identifier_text(Name),
    !,
    function_type_binder_rest([Name | ReversedNames], Names).
function_type_binder_rest(Names, Names) --> tok(comma), !.
function_type_binder_rest(Names, Names) --> [].

all_unique(Names) :-
    sort(Names, Unique),
    length(Names, Count),
    length(Unique, Count).

test_decl -->
    tok(test),
    ident,
    tok(lparen),
    tok(rparen),
    return_clause,
    effects_opt,
    nl,
    contracts,
    body,
    tok(end),
    newline_opt.

effect_decl -->
    visibility,
    tok(effect),
    ident,
    nl,
    effect_operations,
    tok(end),
    newline_opt.

effect_operations --> effect_operation, !, effect_operations_tail.
effect_operations_tail --> effect_operation, !, effect_operations_tail.
effect_operations_tail --> [].
effect_operation -->
    ident,
    tok(lparen),
    effect_params_opt,
    tok(rparen),
    tok(arrow),
    type_text_until([nl]),
    nl.

handler_decl -->
    visibility,
    tok(handler),
    ident,
    tok(lparen),
    params_opt,
    tok(rparen),
    tok(for),
    member_path,
    effects_opt,
    nl,
    handler_operation_clauses,
    tok(end),
    newline_opt.

handler_operation_clauses --> handler_operation_clause, !, handler_operation_clauses_tail.
handler_operation_clauses_tail --> handler_operation_clause, !, handler_operation_clauses_tail.
handler_operation_clauses_tail --> [].
handler_operation_clause -->
    ident,
    tok(lparen),
    handler_operation_params_opt,
    tok(rparen),
    tok(fat_arrow),
    expr,
    nl.

handler_operation_params_opt --> ident, handler_operation_params_tail_no_trailing, !.
handler_operation_params_opt --> [].
handler_operation_params_tail_no_trailing --> tok(comma), ident, !, handler_operation_params_tail_no_trailing.
handler_operation_params_tail_no_trailing --> [].

effect_params_opt --> effect_param, effect_params_tail, trailing_comma_opt, !.
effect_params_opt --> [].
effect_params_tail --> tok(comma), effect_param, !, effect_params_tail.
effect_params_tail --> [].
effect_param --> ident, tok(colon), type_text_until([comma, rparen]).

type_decl -->
    visibility,
    tok(type),
    ident,
    type_params_opt,
    nl,
    type_variants,
    tok(end),
    newline_opt.

schema_decl -->
    visibility,
    tok(schema),
    ident,
    nl,
    schema_format_opt,
    nls,
    schema_fields,
    nls,
    schema_validation_opt,
    nls,
    tok(end),
    newline_opt.

schema_format -->
    tok(format),
    ident_text("binary"),
    nl.

schema_format_opt --> schema_format, !.
schema_format_opt --> [].

schema_fields --> schema_field, !, schema_fields_tail.
schema_fields_tail --> schema_field, !, schema_fields_tail.
schema_fields_tail --> [].

schema_field -->
    ident,
    tok(colon),
    schema_field_type_until([where, nl]),
    schema_field_where_opt,
    nl.

schema_field_where_opt -->
    tok(where),
    line_tokens(Tokens),
    { Tokens \= [], valid_schema_field_where_tokens(Tokens) },
    !.
schema_field_where_opt --> [].

schema_validation_opt -->
    ident_text("validate"),
    line_tokens(Tokens),
    { Tokens \= [], valid_schema_predicate_tokens(Tokens) },
    nl,
    !.
schema_validation_opt --> [].

public_alias -->
    tok(pub),
    alias_kind,
    ident,
    tok(equal),
    member_path,
    nl.

alias_kind --> tok(fn).
alias_kind --> tok(type).
alias_kind --> tok(schema).

type_params_opt --> tok(less), ident_list_opt, tok(greater), !.
type_params_opt --> [].
ident_list_opt --> ident, ident_tail, trailing_comma_opt, !.
ident_list_opt --> [].
ident_tail --> tok(comma), ident, !, ident_tail.
ident_tail --> [].

type_variants --> type_variant, !, type_variants_tail.
type_variants --> [].
type_variants_tail --> type_variant, !, type_variants_tail.
type_variants_tail --> [].
type_variant --> visibility, upper_name, type_variant_fields_opt, nl.
type_variant_fields_opt --> tok(lparen), type_variant_field_list, tok(rparen), !.
type_variant_fields_opt --> tok(lbrace), type_variant_record_field_list, tok(rbrace), !.
type_variant_fields_opt --> [].
type_variant_field_list --> type_variant_field, type_variant_field_tail, trailing_comma_opt, !.
type_variant_field_tail --> tok(comma), type_variant_field, !, type_variant_field_tail.
type_variant_field_tail --> [].
type_variant_field --> ident, tok(colon), type_text_until([comma, rparen]).
type_variant_field --> type_text_until([comma, rparen]).
type_variant_record_field_list --> type_variant_record_field, type_variant_record_field_tail, trailing_comma_opt, !.
type_variant_record_field_tail --> tok(comma), type_variant_record_field, !, type_variant_record_field_tail.
type_variant_record_field_tail --> [].
type_variant_record_field --> ident, tok(colon), type_text_until([comma, rbrace]).

visibility --> tok(pub), !.
visibility --> [].

params_opt --> param, params_tail, trailing_comma_opt, !.
params_opt --> [].
function_params_opt(has_types) --> fixed_params_opt.
function_params_opt(no_types) --> params_opt.
fixed_params_opt --> fixed_param, fixed_params_tail, trailing_comma_opt, !.
fixed_params_opt --> [].
fixed_params_tail --> tok(comma), fixed_param, !, fixed_params_tail.
fixed_params_tail --> [].
fixed_param --> ident, fixed_annotation_opt.
fixed_annotation_opt --> tok(colon), type_text_until([comma, rparen]), !.
fixed_annotation_opt --> [].
params_tail --> tok(comma), param, !, params_tail.
params_tail --> [].
trailing_comma_opt --> tok(comma), !.
trailing_comma_opt --> [].

param --> ident, annotation_opt.
annotation_opt --> tok(colon), variadic_marker, variadic_annotation_type_opt, !.
annotation_opt --> tok(colon), type_text_until([comma, rparen]), !.
annotation_opt --> [].

variadic_marker --> tok(dot), tok(dot), tok(dot).
variadic_annotation_type_opt --> type_text_until([comma, rparen]), !.
variadic_annotation_type_opt --> [].

return_opt --> return_clause, !.
return_opt --> [].
return_clause --> tok(arrow), result_binding_opt, type_text_until([effects, callsite, nl]).
result_binding_opt --> ident, tok(colon), !.
result_binding_opt --> [].

effects_opt --> effects_clause, !.
effects_opt --> [].
effects_clause --> tok(effects), tok(lbracket), effects_names_opt, tok(rbracket).
callsite_modifier_opt --> tok(callsite), !.
callsite_modifier_opt --> [].
function_callsite_modifier_opt(has_types) --> [].
function_callsite_modifier_opt(no_types) --> callsite_modifier_opt.
effects_names_opt --> effect_entry, effects_names_tail, trailing_comma_opt, !.
effects_names_opt --> [].
effects_names_tail --> tok(comma), effect_entry, !, effects_names_tail.
effects_names_tail --> [].
effect_entry --> row_tail, !.
effect_entry --> member_path.
row_tail --> tok(dot), tok(dot), tok(dot), ident.

contracts --> contract, !, contracts.
contracts --> [].
contract -->
    contract_keyword,
    line_tokens(Tokens),
    { Tokens \= [], valid_function_contract_predicate_tokens(Tokens) },
    nl.

contract_keyword --> tok(require).
contract_keyword --> tok(ensure).
contract_keyword --> tok(invariant).

valid_function_contract_predicate_tokens(Tokens) :-
    valid_remainder_predicate_tokens(Tokens).

valid_satisfy_predicate_tokens(Tokens) :-
    valid_remainder_predicate_tokens(Tokens).

valid_remainder_predicate_tokens(Tokens) :-
    \+ member(t(hole, _), Tokens),
    \+ member(t(underscore, _), Tokens),
    \+ member(t(lbracket, _), Tokens),
    remainder_parenthesis_nesting_within_limit(Tokens),
    phrase(expr, Tokens).

remainder_parenthesis_nesting_within_limit(Tokens) :-
    (   member(t(percent, _), Tokens)
    ->  parenthesis_nesting_within_limit(Tokens, 0, 128)
    ;   true
    ).

parenthesis_nesting_within_limit([], _, _).
parenthesis_nesting_within_limit([t(lparen, _) | Rest], Depth0, Limit) :-
    Depth is Depth0 + 1,
    Depth =< Limit,
    parenthesis_nesting_within_limit(Rest, Depth, Limit).
parenthesis_nesting_within_limit([t(rparen, _) | Rest], Depth0, Limit) :-
    Depth is max(0, Depth0 - 1),
    parenthesis_nesting_within_limit(Rest, Depth, Limit).
parenthesis_nesting_within_limit([t(Kind, _) | Rest], Depth, Limit) :-
    Kind \= lparen,
    Kind \= rparen,
    parenthesis_nesting_within_limit(Rest, Depth, Limit).

valid_schema_field_where_tokens(Tokens) :-
    valid_schema_predicate_tokens(Tokens).
valid_schema_field_where_tokens(Tokens) :-
    phrase(byte_view_multiple_predicate, Tokens).

valid_schema_predicate_tokens(Tokens) :-
    \+ member(t(percent, _), Tokens),
    valid_remainder_predicate_tokens(Tokens).

byte_view_multiple_predicate -->
    ident_text("payload_count"),
    ident_text("multiple"),
    ident_text("of"),
    byte_view_multiple_operand.

byte_view_multiple_operand --> ident.
byte_view_multiple_operand --> int_literal.

int_literal --> tok(int).

body(S0, S) :-
    nls(S0, S1),
    (   S1 = [t(end, _) | _]
    ->  S = S1
    ;   body_line(S1, S2),
        body(S2, S)
    ).

body_line --> let_line.
body_line --> defer_statement.
body_line --> expr_line.

defer_statement --> tok(defer), nl, body, tok(end), newline_opt.
defer_statement --> tok(defer), expr, expression_line_end.

let_line --> let_binding, expr_line.

let_binding -->
    tok(let),
    pattern_text_until([colon, equal], PatternTokens),
    { PatternTokens \= [], phrase(let_pattern, PatternTokens) },
    let_annotation_opt,
    tok(equal).

let_annotation_opt --> tok(colon), type_text_until([equal, nl]), !.
let_annotation_opt --> [].

expr_line --> expr, expression_line_end.

expression_line_end --> nl, !.
expression_line_end([], []).

line_tokens(Tokens, S0, S) :-
    collect_line(S0, S, [], Reversed),
    reverse(Reversed, Tokens).

collect_line([t(nl, _) | Rest], [t(nl, _) | Rest], Acc, Acc) :- !.
collect_line([], [], Acc, Acc) :- !.
collect_line([Token | Rest], S, Acc0, Acc) :-
    collect_line(Rest, S, [Token | Acc0], Acc).

pattern_text_until(Stop, Tokens, S0, S) :-
    collect_until_stop(Stop, S0, S, 0, [], Reversed),
    reverse(Reversed, Tokens).

type_text_until(Stop, S0, S) :-
    collect_type_until_stop(Stop, S0, S, 0, [], Reversed),
    Reversed \= [],
    reverse(Reversed, Tokens),
    valid_type_text_tokens(Tokens).

schema_field_type_until(Stop, S0, S) :-
    collect_type_until_stop(Stop, S0, S, 0, [], Reversed),
    Reversed \= [],
    reverse(Reversed, Tokens),
    valid_schema_field_type_tokens(Tokens).

valid_schema_field_type_tokens(Tokens) :-
    valid_type_text_tokens(Tokens),
    !.
valid_schema_field_type_tokens(Tokens) :-
    phrase(schema_field_special_type, Tokens).

schema_field_special_type -->
    ident,
    tok(lparen),
    schema_field_special_arguments,
    tok(rparen).
schema_field_special_type -->
    tok(lbracket),
    schema_field_type_tokens,
    tok(semicolon),
    count_expr,
    tok(rbracket).
schema_field_special_type -->
    ident,
    ident_text("reserves"),
    int_literal.

schema_field_special_arguments -->
    schema_field_special_argument,
    schema_field_special_argument_tail.
schema_field_special_argument_tail -->
    tok(comma),
    schema_field_special_argument,
    !,
    schema_field_special_argument_tail.
schema_field_special_argument_tail --> [].
schema_field_special_argument --> dispatch_case, !.
schema_field_special_argument --> count_expr, schema_field_special_argument_end, !.
schema_field_special_argument --> schema_field_type_tokens.

dispatch_case --> int_literal, tok(fat_arrow), schema_field_type_tokens.

schema_field_special_argument_end(S, S) :-
    S = [t(Kind, _) | _],
    memberchk(Kind, [comma, rparen]).

schema_field_type_tokens --> schema_field_special_type.
schema_field_type_tokens --> structural_type_text.

count_expr --> schema_field_reference, count_expr_tail.
count_expr --> int_literal.
count_expr_tail --> count_operator, schema_field_reference, !.
count_expr_tail --> [].
schema_field_reference --> ident, schema_field_reference_tail.
schema_field_reference_tail --> tok(dot), ident, !, schema_field_reference_tail.
schema_field_reference_tail --> [].
count_operator --> tok(minus).
count_operator --> tok(plus).
count_operator --> tok(star).
count_operator --> tok(slash).

valid_type_text_tokens(Tokens) :-
    phrase(structural_type_text, Tokens).

structural_type_text --> function_type.
structural_type_text --> record_type.
structural_type_text --> tok(lparen), tok(rparen).
structural_type_text --> variant_refinement_type.
structural_type_text --> generic_named_type.
structural_type_text --> bare_named_type.

function_type -->
    tok(fn),
    tok(lparen),
    function_type_params_opt,
    tok(rparen),
    tok(arrow),
    structural_type_text,
    function_type_effects_opt.

function_type_params_opt -->
    function_type_param,
    function_type_params_tail,
    trailing_comma_opt,
    !.
function_type_params_opt --> [].
function_type_params_tail -->
    tok(comma),
    function_type_param,
    !,
    function_type_params_tail.
function_type_params_tail --> [].
function_type_param --> ident, tok(colon), structural_type_text, !.
function_type_param --> tok(dot), tok(dot), tok(dot), variadic_type_opt, !.
function_type_param --> structural_type_text.

variadic_type_opt --> structural_type_text, !.
variadic_type_opt --> [].

function_type_effects_opt --> effects_clause, !.
function_type_effects_opt --> [].

record_type --> tok(lbrace), record_type_fields_opt, tok(rbrace).
record_type_fields_opt -->
    record_type_field,
    record_type_fields_tail,
    trailing_comma_opt,
    !.
record_type_fields_opt --> [].
record_type_fields_tail --> tok(comma), record_type_field, !, record_type_fields_tail.
record_type_fields_tail --> [].
record_type_field --> field_name, tok(colon), structural_type_text.

generic_named_type --> type_path, named_type_arguments.
type_path --> ident, type_path_tail.

type_path_tail --> tok(double_colon), ident, !, type_path_tail.
type_path_tail --> [].

bare_named_type -->
    type_path_segments(Segments),
    { valid_bare_named_type_segments(Segments) }.

type_path_segments([Segment | Rest]) --> identifier_text(Segment), type_path_segments_tail(Rest).
type_path_segments_tail([Segment | Rest]) -->
    tok(double_colon),
    identifier_text(Segment),
    !,
    type_path_segments_tail(Rest).
type_path_segments_tail([]) --> [].

valid_bare_named_type_segments([_]).
valid_bare_named_type_segments(Segments) :-
    append(_, [BaseLeaf, _], Segments),
    \+ ascii_upper_text(BaseLeaf).

top_level_type_token(Expected, Tokens) :-
    top_level_type_token(Expected, Tokens, 0).

top_level_type_token(Expected, [t(Expected, _) | _], 0) :- !.
top_level_type_token(Expected, [t(Kind, _) | Rest], Depth0) :-
    next_type_depth(Kind, Depth0, Depth),
    top_level_type_token(Expected, Rest, Depth).

variant_refinement_type -->
    variant_alternative,
    variant_refinement_tail.

variant_refinement_tail -->
    tok(pipe),
    variant_alternative,
    !,
    variant_refinement_tail.
variant_refinement_tail --> [].

variant_alternative -->
    named_adt_base,
    tok(double_colon),
    upper_name.
variant_alternative -->
    type_path,
    variant_type_arguments,
    tok(double_colon),
    upper_name.

named_adt_base -->
    ascii_upper_name.
named_adt_base -->
    ident,
    tok(double_colon),
    named_adt_base.

ascii_upper_name --> identifier_text(Text), { ascii_upper_text(Text) }.
module_binding_name --> [t(ident, Text)], { ordinary_module_binding_text(Text) }.

ordinary_module_binding_text(Text) :-
    ascii_lower_text(Text),
    Text \= "true",
    Text \= "false".

variant_type_arguments -->
    tok(less),
    variant_type_argument,
    variant_type_argument_tail,
    tok(greater).

named_type_arguments -->
    tok(less),
    variant_type_argument,
    variant_type_argument_tail,
    trailing_comma_opt,
    tok(greater).

variant_type_argument_tail -->
    tok(comma),
    variant_type_argument,
    !,
    variant_type_argument_tail.
variant_type_argument_tail --> [].

variant_type_argument --> type_text_until([comma, greater]).

ascii_upper_text(Text) :-
    string_chars(Text, [First | _]),
    char_code(First, Code),
    Code >= 0'A,
    Code =< 0'Z.

ascii_lower_text(Text) :-
    string_chars(Text, [First | _]),
    char_code(First, Code),
    Code >= 0'a,
    Code =< 0'z.

collect_until_stop(Stop, S, S, 0, Acc, Acc) :-
    S = [t(Kind, _) | _],
    memberchk(Kind, Stop),
    !.
collect_until_stop(_, [], [], 0, Acc, Acc) :- !.
collect_until_stop(Stop, [Token | Rest], S, Depth0, Acc0, Acc) :-
    Token = t(Kind, _),
    next_depth(Kind, Depth0, Depth),
    collect_until_stop(Stop, Rest, S, Depth, [Token | Acc0], Acc).

collect_type_until_stop(Stop, S, S, 0, Acc, Acc) :-
    S = [t(Kind, _) | Rest],
    memberchk(Kind, Stop),
    \+ contextual_type_token(Kind, Rest, Acc),
    !.
collect_type_until_stop(_, [], [], 0, Acc, Acc) :- !.
collect_type_until_stop(Stop, [Token | Rest], S, Depth0, Acc0, Acc) :-
    Token = t(Kind, _),
    next_type_depth(Kind, Depth0, Depth),
    collect_type_until_stop(Stop, Rest, S, Depth, [Token | Acc0], Acc).

% A returned function type owns the first top-level effects clause. A second
% clause belongs to the declaration; effects inside type delimiters do not count.
contextual_type_token(effects, _, Acc) :-
    reverse(Acc, [t(fn, _) | Tokens]),
    \+ top_level_type_token(effects, Tokens).
contextual_type_token(callsite, [t(double_colon, _) | _], _).
contextual_type_token(callsite, _, []).
contextual_type_token(callsite, _, [t(arrow, _) | _]).

next_type_depth(less, Depth0, Depth) :- !, Depth is Depth0 + 1.
next_type_depth(greater, Depth0, Depth) :- !, Depth is max(0, Depth0 - 1).
next_type_depth(Kind, Depth0, Depth) :- next_depth(Kind, Depth0, Depth).

next_depth(lparen, Depth0, Depth) :- !, Depth is Depth0 + 1.
next_depth(lbracket, Depth0, Depth) :- !, Depth is Depth0 + 1.
next_depth(lbrace, Depth0, Depth) :- !, Depth is Depth0 + 1.
next_depth(rparen, Depth0, Depth) :- !, Depth is max(0, Depth0 - 1).
next_depth(rbracket, Depth0, Depth) :- !, Depth is max(0, Depth0 - 1).
next_depth(rbrace, Depth0, Depth) :- !, Depth is max(0, Depth0 - 1).
next_depth(_, Depth, Depth).

expr --> prefix_expr, binary_tail.
binary_tail --> binary_op, prefix_expr, !, binary_tail.
binary_tail --> [].

prefix_expr --> tok(not), !, prefix_expr.
prefix_expr --> tok(minus), !, prefix_expr.
prefix_expr --> tok(tilde), !, prefix_expr.
prefix_expr --> postfix_expr.

postfix_expr --> primary_expr, postfix_tail.
postfix_tail --> call_suffix, !, postfix_tail.
postfix_tail --> type_args_suffix, !, postfix_tail.
postfix_tail --> field_suffix, !, postfix_tail.
postfix_tail --> tok(question), !, postfix_tail.
postfix_tail --> [].

primary_expr --> tok(hole), satisfy_opt.
primary_expr --> tok(underscore), satisfy_opt.
primary_expr --> literal.
primary_expr --> perform_expr.
primary_expr --> handle_expr.
primary_expr --> schema_decode_expr.
primary_expr --> schema_encode_expr.
primary_expr --> schema_validate_expr.
primary_expr --> name_path.
primary_expr --> tok(lparen), nls, tok(rparen).
primary_expr --> tok(lparen), nls, expr, nls, tok(rparen).
primary_expr --> record_or_dict.
primary_expr --> list_expr.
primary_expr --> match_expr.
primary_expr --> if_expr.
primary_expr --> begin_expr.

begin_expr --> tok(begin), nl, cleanup_body, tok(end).

cleanup_body(S0, S) :-
    nls(S0, S1),
    (   S1 = [t(end, _) | _]
    ->  S = S1
    ;   cleanup_body_line(S1, S2),
        cleanup_body(S2, S)
    ).

cleanup_body_line --> tok(defer), nl, cleanup_body, tok(end), newline_opt.
cleanup_body_line --> tok(defer), expr, cleanup_line_end.
cleanup_body_line --> let_binding, cleanup_expr_line.
cleanup_body_line --> cleanup_expr_line.

cleanup_expr_line --> expr, cleanup_line_end.
cleanup_line_end --> nl, !.
cleanup_line_end(S, S) :- S = [t(end, _) | _].

satisfy_opt(S0, S) :-
    phrase(satisfy_clause, S0, S),
    !.
satisfy_opt --> [].

satisfy_clause -->
    ident_text("satisfy"),
    ident,
    tok(fat_arrow),
    satisfy_predicate_tokens(Tokens),
    { Tokens \= [], valid_satisfy_predicate_tokens(Tokens) }.

satisfy_predicate_tokens(Tokens, S0, S) :-
    append(Tokens, S, S0),
    Tokens \= [],
    satisfy_predicate_boundary(S),
    phrase(expr, Tokens).

satisfy_predicate_boundary([]).
satisfy_predicate_boundary([t(Kind, _) | _]) :-
    memberchk(Kind, [comma, rparen, rbracket, rbrace, nl]).

schema_decode_expr -->
    tok(decode),
    member_path,
    tok(from),
    expr,
    tok(at),
    expr.

schema_encode_expr -->
    tok(encode),
    member_path,
    tok(from),
    expr.

schema_validate_expr -->
    ident_text("validate"),
    member_path,
    tok(from),
    expr,
    tok(at),
    expr.

perform_expr -->
    tok(perform),
    effect_path_before_operation,
    tok(double_colon),
    ident,
    tok(lparen),
    nls,
    args_opt,
    nls,
    tok(rparen).

handle_expr --> expression_handle, !.
handle_expr --> block_handle, !.
handle_expr --> single_handle.

single_handle -->
    tok(handle),
    expr,
    short_handle_with,
    handler_application.

short_handle_with --> tok(with).
short_handle_with --> tok(delimited_nl), nls, tok(with).

expression_handle -->
    tok(handle),
    expr,
    short_handle_with,
    nl,
    nls,
    handler_entries,
    tok(end).

block_handle -->
    tok(handle),
    nl,
    nls,
    handle_body,
    tok(with),
    nl,
    nls,
    handler_entries,
    tok(end).

handle_body(S0, S) :-
    nls(S0, S1),
    (   S1 = [t(with, _) | _]
    ->  S = S1
    ;   body_line(S1, S2),
        handle_body(S2, S)
    ).

handler_entries --> handler_application, handler_entries_tail.
handler_entries_tail --> tok(comma), nl, nls, handler_application, !, handler_entries_tail.
handler_entries_tail --> trailing_comma_opt, nl, nls.

handler_application -->
    member_path,
    delimited_nls,
    tok(lparen),
    nls,
    args_opt,
    nls,
    tok(rparen).

effect_path_before_operation --> ident, effect_path_before_operation_tail.
effect_path_before_operation_tail -->
    [t(double_colon, _), t(ident, _)],
    peek_double_colon,
    !,
    effect_path_before_operation_tail.
effect_path_before_operation_tail --> [].

peek_double_colon([t(double_colon, _) | Rest], [t(double_colon, _) | Rest]).

call_suffix --> tok(lparen), nls, args_opt, nls, tok(rparen).
args_opt --> expr, nls, args_tail, trailing_comma_opt, !.
args_opt --> [].
args_tail --> tok(comma), nls, expr, nls, !, args_tail.
args_tail --> [].

type_args_suffix --> tok(less), type_arg, type_arg_tail, trailing_comma_opt, tok(greater).
type_arg_tail --> tok(comma), type_arg, !, type_arg_tail.
type_arg_tail --> [].
type_arg --> type_text_until([comma, greater]).

field_suffix --> tok(dot), ident.

record_or_dict --> tok(lbrace), nls, tok(rbrace).
record_or_dict --> tok(lbrace), nls, entry, nls, entries_tail, trailing_comma_opt, nls, tok(rbrace).
entries_tail --> tok(comma), nls, entry, nls, !, entries_tail.
entries_tail --> [].
entry --> field_name, tok(colon), expr.
entry --> expr, tok(colon), expr.

field_name --> ident.
field_name --> tok(effect).

list_expr --> tok(lbracket), nls, args_opt, nls, tok(rbracket).

match_expr --> tok(match), expr, nls, match_arms, tok(end).
match_arms --> match_arm, !, match_arms_tail.
match_arms_tail --> match_arm, !, match_arms_tail.
match_arms_tail --> [].
match_arm -->
    pattern,
    tok(fat_arrow),
    expr_line,
    nls.

if_expr --> tok(if), expr, nl, nls, branch_body, else_if_tail, final_else, tok(end).
branch_body --> branch_body_line, !, branch_body_tail.
branch_body_tail --> branch_body_line, !, branch_body_tail.
branch_body_tail --> [].
branch_body_line --> let_binding, expr, branch_line_end.
branch_body_line --> tok(defer), nl, cleanup_body, tok(end), newline_opt.
branch_body_line --> tok(defer), expr, branch_line_end.
branch_body_line --> expr, branch_line_end.
branch_line_end --> nl, nls, !.
branch_line_end(S, S) :- S = [t(Kind, _) | _], memberchk(Kind, [else, end]).
final_else --> tok(else), nl, nls, branch_body.
final_else --> [].
else_if_tail --> tok(else), tok(if), expr, nl, nls, branch_body, !, else_if_tail.
else_if_tail --> [].

let_pattern --> tok(underscore).
let_pattern --> binding_name.
let_pattern --> record_pattern.
let_pattern --> constructor_pattern.

pattern --> tok(underscore).
pattern --> literal.
pattern --> record_pattern.
pattern --> constructor_pattern.
pattern --> binding_name.

constructor_pattern -->
    constructor_name,
    constructor_args_opt.

constructor_args_opt --> tok(lparen), pattern_list_opt, tok(rparen), !.
constructor_args_opt --> [].
pattern_list_opt --> pattern, pattern_tail, trailing_comma_opt, !.
pattern_list_opt --> [].
pattern_tail --> tok(comma), pattern, !, pattern_tail.
pattern_tail --> [].

record_pattern --> tok(lbrace), nls, pattern_fields_opt, nls, tok(rbrace).
pattern_fields_opt --> pattern_field, pattern_fields_tail, trailing_comma_opt, !.
pattern_fields_opt --> [].
pattern_fields_tail --> tok(comma), pattern_field, !, pattern_fields_tail.
pattern_fields_tail --> [].
pattern_field --> ident, tok(colon), pattern.

constructor_name --> upper_name.
constructor_name --> ident, tok(double_colon), ident, constructor_tail.
constructor_tail --> tok(double_colon), ident, !, constructor_tail.
constructor_tail --> [].

literal --> tok(string).
literal --> tok(int).
literal --> tok(float).
literal --> ident_text("true").
literal --> ident_text("false").

name_path --> ident, name_path_tail.
name_path_tail --> tok(double_colon), path_segment, !, name_path_tail.
name_path_tail --> [].

member_path --> path_segment, member_path_tail.
member_path_tail --> tok(double_colon), path_segment, !, member_path_tail.
member_path_tail --> [].

module_path --> path_segment, module_path_tail.
module_path_tail --> tok(double_colon), path_segment, !, module_path_tail.
module_path_tail --> [].

module_header_path --> module_header_segment, module_header_path_tail.
module_header_path_tail --> tok(double_colon), module_header_segment, !, module_header_path_tail.
module_header_path_tail --> [].
module_header_segment --> path_segment.
module_header_segment --> tok(hole).

binary_op --> tok(pipe_greater).
binary_op --> tok(or).
binary_op --> tok(and).
binary_op --> tok(pipe).
binary_op --> tok(caret).
binary_op --> tok(ampersand).
binary_op --> tok(equal_equal).
binary_op --> tok(bang_equal).
binary_op --> tok(less).
binary_op --> tok(less_equal).
binary_op --> tok(greater).
binary_op --> tok(greater_equal).
binary_op --> tok(shift_left).
binary_op --> tok(greater), tok(greater), tok(greater), !.
binary_op --> tok(greater), tok(greater), !.
binary_op --> tok(plus).
binary_op --> tok(minus).
binary_op --> tok(star).
binary_op --> tok(slash).
binary_op --> tok(percent).

binding_name --> identifier_text(Text), { string_chars(Text, [First | _]), \+ char_type(First, upper) }.
upper_name --> identifier_text(Text), { string_chars(Text, [First | _]), char_type(First, upper) }.
ident --> identifier_text(_).
identifier_text(Text) --> [t(ident, Text)].
identifier_text(Text) --> [t(callsite, Text)].
identifier_text(Text) --> [t(handle, Text)].
identifier_text(Text) --> [t(handler, Text)].
ordinary_identifier_text(Text) --> [t(ident, Text)].
path_segment --> ident.
path_segment --> tok(decode).
path_segment --> tok(encode).
ident_text(Text) --> [t(ident, Text)].
ident_text(Expected) --> [t(ident, Expected)].

delimited_nls --> tok(delimited_nl), !, delimited_nls.
delimited_nls --> [].

nls --> nl, !, nls.
nls --> [].
nl --> tok(delimited_nl).
nl --> tok(nl).
newline_opt --> nl, !.
newline_opt --> [].
eof([], []).

tok(Kind) --> [t(Kind, _)].
