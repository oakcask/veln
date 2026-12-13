:- module(operator_certificates,[check_operator/5]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% The judgement is about completed operand types, not the compiler's
% operand expectations, numeric shape discovery or constant evaluation.
check_operator(Rules,I,Path,node(F,N,Op,Ids,Expected,Actual,_),Status) :-
    ( maplist(operand(I,F),Ids,Operands), hint(Expected,Hint),
      modeled_feature(operator(Op,Operands,Hint)),
      once(derive(Rules,operator(Op,Operands,Hint,Result),_)) ->
        ( Actual == none -> Status = missing
        ; Actual == Result -> Status = synthesized
        ; throw(error(invalid_certificate(Path,N,operator_result(Op,Operands,Result,Actual)),
                      'Compare the operator result with the operator rules in types.md')) )
    ; Status = unsupported ).

operand(I,F,Id,T) :- trie_lookup(I,node(Id),value(F,_,_,Wire)), once(observed_type(Wire,T)).
hint(float,float) :- !.
hint(_,ordinary).
