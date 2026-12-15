:- module(operator_certificates,[check_operator/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% The judgement is about completed operand types, not the compiler's
% operand expectations, numeric shape discovery or constant evaluation.
check_operator(Rules,I,Path,node(F,N,Op,Ids,Expected,Actual,_),Failed,Status) :-
    ( maplist(operand(I,F),Ids,Operands), hint(Expected,Hint),
      modeled_feature(operator(Op,Operands,Hint)) ->
        ( once(derive_scoped(Rules,I,operator(Op,Operands,Hint,Result),_)) ->
            ( refused_operand(I,Ids) -> mismatch(Path,N,operator_refusal(Op,Operands))
            ; literal_gate(Rules,I,F,Path,Op,Ids,Gate),
              operator_status(Gate,Path,N,Op,Operands,Failed,Result,Actual,Status) )
        ; refused_operand(I,Ids) ->
            ( Failed == true -> Status = refused ; mismatch(Path,N,operator_refusal_in_checked_body(Op)) )
        ; Failed == false, strict_operand_operator(Rules,Op) ->
            mismatch(Path,N,operator_admission(Op,Operands))
        ; Status = unsupported )
    ; Status = unsupported ).

strict_operand_operator(_,prefix('Negate')).
strict_operand_operator(Rules,binary(Op)) :-
    member(Family,[arithmetic,ordering,equality]), once(derive(Rules,operator_family(Op,Family),_)).

% The literal restriction is a second judgment. In particular a recovered
% Int at the operator node is not evidence of literal admission.
operator_status(refused,_,_,_,_,true,_,_,refused) :- !.
operator_status(refused,Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,literal_operator_refusal_in_checked_body(Op)).
operator_status(gap,_,_,_,_,_,_,_,unsupported) :- !.
operator_status(invalid(Value),Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,literal_operator_admission(Op,Value)).
operator_status(invalid(_),_,_,_,_,true,_,_,unsupported) :- !.
operator_status(admitted,Path,N,Op,Operands,_,Result,Actual,Status) :-
    ( Actual == none -> Status = missing
    ; Actual == Result -> Status = synthesized
    ; mismatch(Path,N,operator_result(Op,Operands,Result,Actual)) ).

literal_gate(Rules,I,F,Path,binary(Op),[_,Right],Gate) :-
    modeled_feature(literal_operator(Op)), !,
    literal_value(I,F,Right,Op,[],Value),
    ( trie_lookup(I,refused_literal_operand(Right),Reason) ->
        ( literal_reason(Op,Reason), Value = integer(N),
          \+ derive(Rules,literal_operator_operand(Op,N),_) -> Gate = refused
        ; mismatch(Path,Right,literal_operator_refusal(Op,Value,Reason)) )
    ; Value == missing -> Gate = gap
    ; Value = integer(N), \+ derive(Rules,literal_operator_operand(Op,N),_) -> Gate = invalid(N)
    ; Gate = admitted ).
literal_gate(_,_,_,_,_,_,admitted).

literal_reason('Remainder',zero_divisor).
literal_reason(Op,shift_out_of_range) :- Op \== 'Remainder'.

literal_value(I,F,Id,Op,Seen,Value) :-
    ( trie_lookup(I,node(Id),value(F,int,_,_)) ->
        ( trie_lookup(I,operator_integer_token(Id),N) -> Value = integer(N) ; Value = missing )
    ; ( Op == 'Remainder' ; Seen == [] ), \+ memberchk(Id,Seen),
      trie_lookup(I,negated_operand(Id),Child), trie_lookup(I,node(Id),value(F,_,_,_)) ->
        literal_value(I,F,Child,Op,[Id|Seen],Inner),
        ( Inner = integer(N) -> Signed is -N, Value = integer(Signed) ; Value = Inner )
    ; Value = computed ).

refused_operand(I,Ids) :- member(Id,Ids), trie_lookup(I,refused_operator_operand(Id),true).

mismatch(Path,N,Detail) :-
    throw(error(invalid_certificate(Path,N,Detail),
                'Compare the operand admission and result with the operator rules in types.md')).

operand(I,F,Id,T) :- trie_lookup(I,node(Id),value(F,_,_,Wire)), once(observed_type(Wire,T)).
hint(float,float) :- !.
hint(_,ordinary).
