:- use_module('source-surface-grammar-export.pl').
:- begin_tests(grammar_export).

export_text(Source, Text) :-
    setup_call_cleanup(
        tmp_file_stream(text, Path, Stream),
        ( write(Stream, Source), close(Stream),
          with_output_to(string(Text), export_grammar(Path, current_output)) ),
        ( catch(close(Stream), _, true), delete_file(Path) )).

fixture(Rules, Source) :-
    string_concat("parse_source_text(Text) :- phrase(source_file, Text).\n", Rules, Source).

test(sequence_choice_and_empty, [nondet]) :-
    fixture("source_file --> ([a], child; []).\nchild --> [b].\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "([a] child | epsilon)"),
    sub_string(Text, _, _, _, "child ::= [b]").

test(parameters_guards_and_commit, [nondet]) :-
    fixture("source_file --> child(X), { X = yes }, !.\nchild(yes) --> [a].\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "child(A) guard{A=yes} commit"),
    sub_string(Text, _, _, _, "child(yes) => [a]").

test(explicit_dcg_clauses_keep_order, [nondet]) :-
    fixture("source_file --> line.\nline(S,S) :- S = [end|_], !.\nline --> [a].\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "line ::= native{line(A,A):-A=[end|B],!}\n    | [a]").

test(transitive_constraints_are_included, [nondet]) :-
    fixture("source_file --> [X], { allowed(X) }.\nallowed(X) :- category(X).\ncategory(a).\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "predicate_allowed_1 ::= allowed(A) :- category(A)"),
    sub_string(Text, _, _, _, "predicate_category_1 ::= category(a) :- true").

test(source_changes_change_output, [nondet]) :-
    fixture("source_file --> [a].\n", Before),
    fixture("source_file --> [b].\n", After),
    export_text(Before, A), export_text(After, B),
    A \== B,
    sub_string(B, _, _, _, "[b]").

test(deterministic_variable_names) :-
    fixture("source_file --> [X], { X = yes }.\n", Source),
    export_text(Source, A), export_text(Source, B), A == B.

test(unknown_nonterminal_fails, [throws(error(missing_grammar_rule(_), _))]) :-
    fixture("source_file --> absent.\n", Source), export_text(Source, _).

test(unknown_constraint_fails, [throws(error(grammar_rule_at(_, _, _), _))]) :-
    fixture("source_file --> [X], { unsupported(X) }.\n", Source), export_text(Source, _).

test(dynamic_call_fails, [throws(error(grammar_rule_at(_, _, _), _))]) :-
    fixture("source_file --> [X], { call(X) }.\n", Source), export_text(Source, _).

test(unreachable_orchestration_is_excluded) :-
    fixture("source_file --> [a].\nmain :- unavailable_command.\n", Source),
    export_text(Source, Text), \+ sub_string(Text, _, _, _, "unavailable_command").

test(lexical_spellings_come_from_recognition_rules, [nondet]) :-
    fixture("source_file --> tok(plus).\ntok(K) --> [t(K,_)].\none_token(t(plus,\"+\")) --> ['+'].\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "source_file ::= \"+\"").

test(explicit_helper_calls_keep_their_definitions, [nondet]) :-
    fixture("source_file --> body.\nbody(S,S) :- S = [end|_].\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "source_file ::= predicate_body_2"),
    sub_string(Text, _, _, _, "predicate_body_2 ::= body(A,A) :- A=[end|B]").

test(conditions_are_not_erased, [nondet]) :-
    fixture("source_file --> [X], { \\+ forbidden(X) }.\nforbidden(a).\n", Source),
    export_text(Source, Text),
    sub_string(Text, _, _, _, "guard{\\+forbidden(A)}"),
    sub_string(Text, _, _, _, "predicate_forbidden_1").

test(source_is_not_executed) :-
    fixture(":- initialization(throw(must_not_execute), main).\nsource_file --> [].\n", Source),
    export_text(Source, _).

test(expansion_hooks_are_rejected, [throws(error(unsupported_grammar_expansion(_, _), _))]) :-
    fixture("term_expansion(X,X) :- true.\nsource_file --> [].\n", Source),
    export_text(Source, _).

test(unhandled_directives_are_rejected, [throws(error(unsupported_grammar_directive(_, _), _))]) :-
    fixture(":- op(100, fx, custom).\nsource_file --> [].\n", Source),
    export_text(Source, _).

test(renamed_variables_and_layout_do_not_change_output) :-
    fixture("source_file --> [X], { X = yes }.\n", Before),
    fixture("% layout only\nsource_file --> [ Renamed ], { Renamed = yes }.\n", After),
    export_text(Before, A), export_text(After, B), A == B.

test(expansion_facts_are_rejected, [throws(error(unsupported_grammar_expansion(_, _), _))]) :-
    fixture("term_expansion(a,b).\nsource_file --> [].\n", Source), export_text(Source, _).

:- end_tests(grammar_export).
