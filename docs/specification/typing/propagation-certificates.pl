:- module(propagation_certificates, [check_try/7, mark_scope/2]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% The wire visits each parent before its children. Only marked parents
% propagate the restriction, so a sibling after a cleanup stays ordinary.
mark_scope(Index,deferred(N)) :- trie_update(Index,deferred(N),true).
mark_scope(Index,node(_,N,_,Children,_,_,_)) :-
    ( trie_lookup(Index,deferred(N),true) ->
        forall(member(C,Children),trie_update(Index,deferred(C),true))
    ; true ).

check_try(Rules,Index,Path,node(F,Id,try,Children,E,A,Effects),Return,Failed,Status) :-
    ( trie_lookup(Index,deferred(Id),true) -> Scope = deferred ; Scope = ordinary ),
    derive(Rules,propagation_scope(Scope,Decision),_),
    ( Decision == forbidden ->
        ( Failed == true -> Status = forbidden_propagation
        ; invalid(Path,Id,deferred_propagation) )
    ; E == none, Effects == [], Children = [Literal],
      trie_lookup(Index,node(Literal),value(F,K,none,Raw)), Raw \== none,
      once(derive(Rules,propagation_operand(literal(K),refused),_)) ->
        ( \+ observed_type(Raw,K) -> invalid(Path,Id,literal_operand(K,Raw))
        ; Failed == true, A == none -> Status = incompatible_propagation
        ; invalid(Path,Id,non_result_literal(K,Failed,A)) )
    ; A == none -> Status = missing
    ; Children = [Child], Effects == [], trie_lookup(Index,node(Child),value(F,_,Hint,Actual)) ->
        ( observed_type(Actual,R), type_term(R), once(derive(Rules,synth([],try(R),T,row([],[])),_)) ->
            projection(Rules,Index,Path,Id,Return,Failed,R,T,E,Hint,A,Status)
        ; Status = unsupported )
    ; invalid(Path,Id,operand(Children,Effects)) ).

projection(Rules,I,Path,N,Return,Failed,R,T,E,Hint,A,Status) :-
    ( observed_type(Return,Outer), derive(Rules,result_parts(Outer,_,Target),_) ->
        ( E == none -> true
        ; observed_type(E,Expected), observed_type(Hint,adt(builtin,'Result',[Expected,Target])) -> true
        ; invalid(Path,N,operand_context(E,Target,Hint)) ),
        ( Failed == true, A == E, \+ observed_type(A,T) -> Status = unsupported
        ; \+ observed_type(A,T) -> invalid(Path,N,payload(T,A))
        ; once(derive(Rules,result_parts(R,T,Err),_)), scoped_comparable(I,Err,Target) ->
            ( once(derive_scoped(Rules,I,synth(propagate(Target),try(R),T,row([],[])),_)) -> Status = synthesized
            ; Failed == true -> Status = incompatible_propagation
            ; invalid(Path,N,propagation_error(Err,Target)) )
        ; Status = unsupported )
    ; Failed == true, E \== none, A == E, \+ observed_type(A,T) -> Status = unsupported
    ; observed_type(A,T) -> Status = synthesized
    ; invalid(Path,N,payload(T,A)) ).

invalid(Path,Id,Detail) :-
    throw(error(invalid_certificate(Path,Id,Detail),
        'Compare the Result payload and enclosing error type with Result propagation before relying on this projection')).
