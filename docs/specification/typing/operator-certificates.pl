:- module(operator_certificates,[check_operator/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% The judgement is about completed operand types, not the compiler's
% operand expectations, numeric shape discovery or constant evaluation.
check_operator(Rules,I,Path,node(F,N,Op,Ids,Expected,Actual,_),Failed,Status) :-
    ( maplist(operand(I,F),Ids,Operands), hint(Expected,Hint),
      modeled_feature(operator(Op,Operands,Hint)) ->
        ( once(derive(Rules,operator(Op,Operands,Hint,Result),_)) ->
            ( refused_operand(I,Ids) -> mismatch(Path,N,operator_refusal(Op,Operands))
            ; Actual == none -> Status = missing
            ; Actual == Result -> Status = synthesized
            ; mismatch(Path,N,operator_result(Op,Operands,Result,Actual)) )
        ; refused_operand(I,Ids) ->
            ( Failed == true -> Status = refused ; mismatch(Path,N,operator_refusal_in_checked_body(Op)) )
        ; Status = unsupported )
    ; Status = unsupported ).

refused_operand(I,Ids) :- member(Id,Ids), trie_lookup(I,refused_operator_operand(Id),true).

mismatch(Path,N,Detail) :-
    throw(error(invalid_certificate(Path,N,Detail),
                'Compare the operand admission and result with the operator rules in types.md')).

operand(I,F,Id,T) :- trie_lookup(I,node(Id),value(F,_,_,Wire)), once(observed_type(Wire,T)).
hint(float,float) :- !.
hint(_,ordinary).
