:- module(source_surface_grammar_export, [export_grammar/2, grammar_rules/2]).
:- use_module(library(lists)).

% Read source terms before DCG expansion. Never execute the inspected file.
export_grammar(Path, Output) :-
    grammar_rules(Path, Rules),
    reachable_rules([predicate(parse_source_text/1)], Rules, [], Reachable),
    sort(Reachable, Ordered),
    maplist(write_rule(Rules, Output), Ordered).

grammar_rules(Path, Rules) :-
    setup_call_cleanup(open(Path, read, Stream), read_rules(Stream, SourceRules), close(Stream)),
    maplist(merge_explicit_dcg_clause(SourceRules), SourceRules, Rules).

% Explicit difference-list clauses can extend a DCG predicate. Keep their
% original position among its alternatives, including commitment semantics.
merge_explicit_dcg_clause(Rules, rule(predicate(Name/Arity), Head, Body, Line),
        rule(dcg(Name/DcgArity), DcgHead, native(Head, Body), Line)) :-
    DcgArity is Arity - 2, DcgArity >= 0,
    member(rule(dcg(Name/DcgArity), _, _, _), Rules), !,
    Head =.. [Name | Args], length(DcgArgs, DcgArity),
    append(DcgArgs, [_, _], Args), DcgHead =.. [Name | DcgArgs].
merge_explicit_dcg_clause(_, Rule, Rule).

read_rules(Stream, Rules) :-
    stream_property(Stream, position(Position)),
    stream_position_data(line_count, Position, Line),
    read_term(Stream, Term, [syntax_errors(error)]),
    validate_source_term(Term, Line),
    ( Term == end_of_file -> Rules = []
    ; source_rule(Term, Line, Rule) -> Rules = [Rule | Rest], read_rules(Stream, Rest)
    ; read_rules(Stream, Rules)
    ).

validate_source_term((:- Directive), Line) :- !,
    ( supported_directive(Directive) -> true
    ; throw(error(unsupported_grammar_directive(Line, Directive), _)) ).
validate_source_term((Head :- _), Line) :- !, validate_source_head(Head, Line).
validate_source_term((Head --> _), Line) :- !, validate_source_head(Head, Line).
validate_source_term(Head, Line) :- callable(Head), validate_source_head(Head, Line).

supported_directive(use_module(library(filesex))).
supported_directive(use_module(library(readutil))).
supported_directive(use_module('source-surface-grammar-export.pl')).
supported_directive(initialization(_, main)).

validate_source_head(Head, Line) :-
    functor(Head, Name, _),
    ( memberchk(Name, [term_expansion, goal_expansion])
      -> throw(error(unsupported_grammar_expansion(Line, Name), _))
    ; true ).

source_rule((Head --> Body), Line, rule(dcg(Name/Arity), Head, Body, Line)) :-
    !, functor(Head, Name, Arity).
source_rule((Head :- Body), Line, rule(predicate(Name/Arity), Head, Body, Line)) :-
    !, functor(Head, Name, Arity).
source_rule(Head, Line, rule(predicate(Name/Arity), Head, true, Line)) :-
    callable(Head), Head \= (:- _), functor(Head, Name, Arity).

reachable_rules([], _, Seen, Seen).
reachable_rules([Id | Pending], Rules, Seen, Reachable) :-
    ( memberchk(Id, Seen) -> reachable_rules(Pending, Rules, Seen, Reachable)
    ; findall(rule(Id, H, B, L), member(rule(Id, H, B, L), Rules), Clauses),
      ( Clauses == [] -> throw(error(missing_grammar_rule(Id), _)) ; true ),
      findall(Dependency,
          ( member(rule(Id, _, Body, Line), Clauses),
            catch(rule_dependency(Id, Body, Rules, Dependency), Error,
                throw(error(grammar_rule_at(Id, Line, Error), _))) ), Dependencies),
      append(Dependencies, Pending, Next),
      reachable_rules(Next, Rules, [Id | Seen], Reachable)
    ).

rule_dependency(dcg(_), Body, Rules, Id) :- dcg_dependency(Body, Rules, Id).
rule_dependency(predicate(_), Body, Rules, Id) :- goal_dependency(Body, Rules, Id).

dcg_dependency(Body, _, _) :- var(Body), !, throw(error(dynamic_dcg_call, _)).
dcg_dependency((A, B), Rules, Id) :- !,
    ( dcg_dependency(A, Rules, Id) ; dcg_dependency(B, Rules, Id) ).
dcg_dependency((A; B), Rules, Id) :- !,
    ( dcg_dependency(A, Rules, Id) ; dcg_dependency(B, Rules, Id) ).
dcg_dependency((A -> B), Rules, Id) :- !,
    ( dcg_dependency(A, Rules, Id) ; dcg_dependency(B, Rules, Id) ).
dcg_dependency({Goal}, Rules, Id) :- !, goal_dependency(Goal, Rules, Id).
dcg_dependency(native(_, Body), Rules, Id) :- !, goal_dependency(Body, Rules, Id).
dcg_dependency(!, _, _) :- !, fail.
dcg_dependency(List, _, _) :- is_list(List), !, fail.
dcg_dependency(Goal, Rules, Id) :-
    functor(Goal, Name, Arity),
    ( member(rule(dcg(Name/Arity), _, _, _), Rules) -> Id = dcg(Name/Arity)
    ; ExpandedArity is Arity + 2, Id = predicate(Name/ExpandedArity)
    ).

goal_dependency(Goal, _, _) :- var(Goal), !, throw(error(dynamic_predicate_call, _)).
goal_dependency((A, B), Rules, Id) :- !,
    ( goal_dependency(A, Rules, Id) ; goal_dependency(B, Rules, Id) ).
goal_dependency((A; B), Rules, Id) :- !,
    ( goal_dependency(A, Rules, Id) ; goal_dependency(B, Rules, Id) ).
goal_dependency((A -> B), Rules, Id) :- !,
    ( goal_dependency(A, Rules, Id) ; goal_dependency(B, Rules, Id) ).
goal_dependency(\+ A, Rules, Id) :- !, goal_dependency(A, Rules, Id).
goal_dependency(phrase(Body, _), Rules, Id) :- !, dcg_dependency(Body, Rules, Id).
goal_dependency(phrase(Body, _, _), Rules, Id) :- !, dcg_dependency(Body, Rules, Id).
goal_dependency(Goal, Rules, Id) :-
    functor(Goal, Name, Arity),
    ( member(rule(predicate(Name/Arity), _, _, _), Rules) -> Id = predicate(Name/Arity)
    ; member(rule(dcg(Name/DcgArity), _, _, _), Rules), Arity =:= DcgArity + 2
      -> Id = dcg(Name/DcgArity)
    ; primitive(Name/Arity) -> fail
    ; throw(error(unsupported_grammar_goal(Name/Arity), _))
    ).

% Closed vocabulary: a newly introduced goal requires an explicit review.
primitive(!/0).
primitive(true/0).
primitive(fail/0).
primitive((=)/2).
primitive((\=)/2).
primitive((==)/2).
primitive((\==)/2).
primitive((=:=)/2).
primitive((=<)/2).
primitive((>=)/2).
primitive((<)/2).
primitive((>)/2).
primitive(is/2).
primitive(member/2).
primitive(memberchk/2).
primitive(append/3).
primitive(append/2).
primitive(reverse/2).
primitive(length/2).
primitive(sort/2).
primitive(string_chars/2).
primitive(string_codes/2).
primitive(string_concat/3).
primitive(string_length/2).
primitive(sub_string/5).
primitive(char_type/2).
primitive(char_code/2).
primitive(atom_string/2).
primitive(atom_chars/2).
primitive(number_string/2).

write_rule(Rules, Output, Id) :-
    findall(Head-Body, member(rule(Id, Head, Body, _), Rules), Clauses),
    rule_name(Id, Name),
    format(Output, '~w ::= ', [Name]),
    write_alternatives(Clauses, Id, Rules, Output),
    nl(Output).

rule_name(dcg(Name/_), Name).
rule_name(predicate(Name/Arity), Symbol) :- format(atom(Symbol), 'predicate_~w_~d', [Name, Arity]).

write_alternatives([Head-Body | Rest], Id, Rules, Output) :-
    copy_term(Head-Body, H-B), numbervars(H-B, 0, _),
    ( Id = dcg(_/0) -> write_dcg(B, Rules, Output)
    ; Id = dcg(_) ->
        write_term(Output, H, [quoted(true), numbervars(true)]),
        write(Output, ' => '), write_dcg(B, Rules, Output)
    ; write_term(Output, H, [quoted(true), numbervars(true)]),
      write(Output, ' :- '), write_term(Output, B, [quoted(true), numbervars(true)])
    ),
    ( Rest == [] -> true
    ; write(Output, '\n    | '), write_alternatives(Rest, Id, Rules, Output)
    ).

write_dcg((A, B), Rules, Output) :- !,
    write_dcg(A, Rules, Output), write(Output, ' '), write_dcg(B, Rules, Output).
write_dcg((A; B), Rules, Output) :- !,
    write(Output, '('), write_dcg(A, Rules, Output), write(Output, ' | '),
    write_dcg(B, Rules, Output), write(Output, ')').
write_dcg((A -> B), Rules, Output) :- !,
    write(Output, 'if('), write_dcg(A, Rules, Output), write(Output, ', '),
    write_dcg(B, Rules, Output), write(Output, ')').
write_dcg(native(Head, Body), _, Output) :- !,
    write(Output, 'native{'),
    write_term(Output, (Head :- Body), [quoted(true), numbervars(true)]),
    write(Output, '}').
write_dcg({Goal}, _, Output) :- !,
    write(Output, 'guard{'), write_term(Output, Goal, [quoted(true), numbervars(true)]),
    write(Output, '}').
write_dcg([], _, Output) :- !, write(Output, 'epsilon').
write_dcg(!, _, Output) :- !, write(Output, 'commit').
write_dcg(tok(Kind), Rules, Output) :-
    atom(Kind), token_spelling(Rules, Kind, Spelling), !,
    write_term(Output, Spelling, [quoted(true)]).
write_dcg(Body, Rules, Output) :-
    callable(Body), functor(Body, Name, Arity),
    \+ member(rule(dcg(Name/Arity), _, _, _), Rules),
    ExpandedArity is Arity + 2,
    member(rule(predicate(Name/ExpandedArity), _, _, _), Rules), !,
    rule_name(predicate(Name/ExpandedArity), Symbol),
    Body =.. [_ | Args], Reference =.. [Symbol | Args],
    write_term(Output, Reference, [quoted(true), numbervars(true)]).
write_dcg(Body, _, Output) :- write_term(Output, Body, [quoted(true), numbervars(true)]).

% Spellings are taken from the recognizer's lexer rules, never a second table.
token_spelling(Rules, Kind, Spelling) :-
    member(rule(dcg(one_token/1), one_token(t(Kind, Spelling)), _, _), Rules),
    string(Spelling), !.
token_spelling(Rules, Kind, Spelling) :-
    member(rule(predicate(keyword_kind/2), keyword_kind(Spelling, Kind), _, _), Rules),
    string(Spelling), atom(Kind), !.
