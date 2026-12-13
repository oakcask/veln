:- use_module('typing-rules-export.pl').
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('typing-coverage.pl').
:- begin_tests(typing_rules).

exercise_proofs(Rules) :-
    index_rules(Rules,Index),
    forall(between(1,2,_),once(derive(Index,assignable(int,int),_))),
    \+ derive(Index,assignable(int,string),_).

no_proofs(_).

test(index_preserves_proof_order) :-
    Rules = [rule(first,assignable(T,T),[]),rule(other,exact(int,int),[]),
             rule(second,assignable(int,int),[])],
    forall(member(Source,[[],Rules]),
        ( index_rules(Source,Index),
          findall(P,derive(Source,assignable(int,int),P),Raw),
          findall(P,derive(Index,assignable(int,int),P),Indexed),
          assertion(Raw == Indexed) )).

test(completed_proofs_only) :-
    Rules = [rule(failed,assignable(A,B),[exact(int,int),exact(A,B),exact(string,int)]),
             rule(outer,assignable(T,T),[exact(string,string)]),
             rule(partial,exact(int,int),[]),rule(inner,exact(string,string),[])],
    measure(Rules,exercise_proofs,Used,Missing),
    assertion(Used == [inner,outer]), assertion(Missing == [failed,partial]),
    measure(Rules,no_proofs,Again,All),
    assertion(Again == []), assertion(All == [failed,inner,outer,partial]).

project(Source, Text) :-
    setup_call_cleanup(tmp_file_stream(text, Path, Stream),
        ( write(Stream, Source), close(Stream),
          with_output_to(string(Text), export_rules(Path, current_output)) ),
        ( catch(close(Stream), _, true), delete_file(Path) )).

test(add_then_remove_rule) :-
    One = "rule(refl, assignable(T,T), []).\n",
    string_concat(One, "rule(second, assignable(a,b), []).\n", Two),
    project(One, Before), project(Two, After), project(One, Removed),
    assertion(sub_string(After, _, _, _, "## second\n")),
    assertion(sub_string(After, _, _, _, "assignable(a,b)")),
    assertion(\+ sub_string(Removed, _, _, _, "## second")),
    assertion(Before == Removed).

test(premises_preserve_variable_sharing_and_direction) :-
    project("rule(pair, assignable(X,Y), [assignable(X,Z),assignable(Z,Y)]).", Forward),
    project("rule(pair, assignable(X,Y), [assignable(X,Z),assignable(Y,Z)]).", Reversed),
    assertion(sub_string(Forward, _, _, _,
        "assignable(A,C)\nassignable(C,B)\n---------------\nassignable(A,B)\n")),
    assertion(sub_string(Reversed, _, _, _, "assignable(B,C)")),
    assertion(Forward \== Reversed).

test(layout_and_renaming_do_not_matter) :-
    project("rule(refl,assignable(X,X),[]).", A),
    project("% comment\nrule(refl, assignable(T, T), []).", B),
    assertion(A == B).

test(duplicate_id, [throws(error(duplicate_rule_id(refl), _))]) :-
    project("rule(refl,assignable(X,X),[]). rule(refl,assignable(a,b),[]).", _).

test(directive_never_executed, [throws(error(unsupported_spec_directive(_, _), _))]) :-
    project(":- throw(must_not_run).", _).

test(no_expansion, [throws(error(unsupported_spec_expansion(_, term_expansion), _))]) :-
    project("term_expansion(A,A).", _).

test(no_quotation_handlers, [throws(error(unsupported_spec_quotation(_), _))]) :-
    project("rule(id,assignable({|unknown||x|},X),[]).", _).

test(invalid_rule, [forall(member(Source, [
    "rule('Bad Id', assignable(X,X), []).",
    "rule(_, assignable(X,X), []).",
    "rule(id, assignable(X,X), []) :- !.",
    "rule(id, assignable(X,X), [!]).",
    "rule(id, assignable(X,Y), [\\+ assignable(Y,X)]).",
    "rule(id, assignable(X,Y), [X is Y+1]).",
    "rule(id, assignable(X,Y), [assertz(assignable(Y,X))]).",
    "rule(id, assignable(X,Y), [call(X)]).",
    "rule(id, assignable(X,Y), [Goal]).",
    "rule(id, assignable(X,Y), [unknown(X,Y)])."
])), throws(error(invalid_typing_rule(_, _), _))]) :- project(Source, _).

test(recursive_rule_ids_and_fresh_variables) :-
    source_file(typing_model:outcome(_, _, _), File), file_directory_name(File, Dir),
    directory_file_path(Dir, 'type-relations.pl', Path), read_rules(Path, Rules),
    Base = adt(owner(demo, states), 'State', []),
    Actual = adt(builtin, 'Option', [adt(builtin, 'Option', [singleton(Base, 'Ready')])]),
    Expected = adt(builtin, 'Option', [adt(builtin, 'Option', [Base])]),
    findall(Proof, derive(Rules, assignable(Actual, Expected), Proof), Proofs),
    assertion(Proofs == [proof(assign_option, [proof(assign_option, [proof(assign_state_widen, [])])])]).

test(occurs_check, [fail]) :-
    derive([rule(refl, assignable(T,T), [])], assignable(X, adt(builtin, 'Option', [X])), _).

test(exhaustion_is_not_rejection, [throws(error(typing_depth_exceeded(_), _))]) :-
    outcome([rule(loop, assignable(X,Y), [assignable(X,Y)])], assignable(int,string), _).

test(non_ground_input, [throws(error(invalid_typing_input(_), _))]) :-
    outcome([], assignable(_,string), _).

test(resolved_terms_not_modeled_by_reflexivity) :-
    Binder = ref(owner(demo, test), f),
    Label = ref(owner(demo, effects), log),
    Result = finite_set(adt(owner(demo, states), 'State', []), ['Closed','Ready']),
    Type = fn([record([field-rigid(Binder, 'T')])], some(int), Result,
              row([Label], [effect_var(Binder, 'E')])),
    outcome([rule(refl, assignable(T,T), [])], assignable(Type, Type), Decision),
    assertion(Decision == unmodeled).

test(noncanonical_sets) :-
    assertion(\+ type_term(record([x-int,x-string]))),
    assertion(\+ type_term(fn([], none, int, row([ref(builtin,x),ref(builtin,x)], [])))).

:- end_tests(typing_rules).
