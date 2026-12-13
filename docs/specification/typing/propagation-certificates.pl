:- module(propagation_certificates, [check_try/7]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_try(Rules,Index,Path,node(F,Id,try,Children,E,A,Effects),Return,Failed,Status) :-
    ( A == none -> Status = missing
    ; Children = [Child], Effects == [], trie_lookup(Index,node(Child),value(F,_,Hint,Actual)) ->
        ( observed_type(Actual,R), type_term(R), derive(Rules,result_parts(R,T,Err),_),
          observed_type(Return,Outer), derive(Rules,result_parts(Outer,_,Target),_) ->
            ( E == none -> true
            ; observed_type(E,Expected), observed_type(Hint,adt(builtin,'Result',[Expected,Target])) -> true
            ; invalid(Path,Id,operand_context(E,Target,Hint)) ),
            ( Failed == true, A == E, \+ observed_type(A,T) -> Status = unsupported
            ; \+ observed_type(A,T) -> invalid(Path,Id,payload(T,A))
            ; \+ modeled_feature(propagate(Err,Target)) -> Status = unsupported
            ; derive(Rules,synth(propagate(Target),try(R),T,row([],[])),_) -> Status = synthesized
            ; Failed == true -> Status = incompatible_propagation
            ; invalid(Path,Id,propagation_error(Err,Target)) )
        ; Status = unsupported )
    ; invalid(Path,Id,operand(Children,Effects)) ).

invalid(Path,Id,Detail) :-
    throw(error(invalid_certificate(Path,Id,Detail),
        'Compare the Result payload and enclosing error type with Result propagation before relying on this projection')).
