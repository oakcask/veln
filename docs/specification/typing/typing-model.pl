:- module(typing_model, [outcome/3, derive/3]).
:- use_module('type-terms.pl').

% Fresh variables per application, including recursive uses of the same
% clause. Never call a term from the rule file or a fixture as Prolog code.
derive(Rules, Goal, proof(Id, Children)) :-
    functor(Goal, Name, Arity),
    member(rule(Id, Head, Premises), Rules),
    functor(Head, Name, Arity),
    copy_term(Head-Premises, FreshHead-FreshPremises),
    unify_with_occurs_check(Goal, FreshHead),
    maplist(derive(Rules), FreshPremises, Children).

outcome(Rules, Goal, Outcome) :-
    ( ground(Goal), operands(Goal, Types), maplist(type_term, Types) ->
        ( maplist(modeled_type, Types) -> decide(Rules, Goal, Outcome)
        ; Outcome = unmodeled )
    ; throw(error(invalid_typing_input(Goal), _)) ).

decide(Rules, Goal, Outcome) :-
    ( call_with_depth_limit(once(derive(Rules, Goal, _)), 512, Result) ->
        ( Result == depth_limit_exceeded -> throw(error(typing_depth_exceeded(Goal), _))
        ; Outcome = accepted )
    ; Outcome = rejected ).

operands(exact(A,B), [A,B]).
operands(assignable(A,B), [A,B]).
operands(join(A,B,C), [A,B,C]).
operands(meet(A,B,C), [A,B,C]).
