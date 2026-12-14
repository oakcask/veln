:- module(schema_certificates, [check_schema/6, schema_comparable/3]).
:- use_module('typing-model.pl').
:- use_module('observed-types.pl').
:- use_module('type-terms.pl').

check_schema(Rules,I,Path,node(F,N,Kind,Children,_,Actual,_),Failed,Status) :-
    ( trie_lookup(I,schema_operation(N),resolved(_,Wire,Admitted)),
      schema_shape(Wire,Shape),
      once(derive(Rules,schema_signature(Shape,Op,Params,Result),_)) ->
        ( Op == Kind, same_length(Children,Params) -> true
        ; invalid(Path,N,schema_operands(Kind,Children,Op,Params)) ),
        ( maplist(operand(I,F,Failed),Children,Hints,Args),
          maplist(schema_comparable(I),Args,Params) ->
            compare(Rules,I,Path,N,Shape,Params,Hints,Args,Result,Actual,Admitted,Status)
        ; Status = unsupported )
    ; Status = unsupported ).

compare(Rules,I,Path,N,Shape,Params,Hints,Args,Result,Actual,Admitted,Status) :-
    ( maplist(observed_type,Hints,Params), observed_type(Actual,Result) -> true
    ; invalid(Path,N,schema_types(Params,Hints,Result,Actual)) ),
    ( once(derive_scoped(Rules,I,schema_admission(Shape,Args,Result),_)) ->
        Expected = true, Status = admitted
    ; Expected = false, Status = refused ),
    ( Expected == Admitted -> true
    ; invalid(Path,N,schema_admission(Expected,Admitted)) ).

schema_shape(binary_decode(Wire),binary_decode(T)) :- record_shape(Wire,T).
schema_shape(binary_encode(Wire),binary_encode(T)) :- record_shape(Wire,T).
schema_shape(neutral_encode(Wire),neutral_encode(T)) :- record_shape(Wire,T).
schema_shape(refined_validate(A,B),refined_validate(T,U)) :- record_shape(A,T), record_shape(B,U).

record_shape(Wire,T) :- observed_type(Wire,T), T = record(_), type_term(T).

operand(I,F,Failed,N,Hint,T) :-
    trie_lookup(I,node(N),value(F,K,Hint,Wire)), observed_type(Wire,T), type_term(T),
    ( Failed == false ; K = local(_,_) ; modeled_feature(literal(K)) ).

schema_comparable(I,A,B) :- scoped_comparable(I,A,B), !.
% A clash of primitive and composite forms is a refusal, not a need for
% source variance. Also distinguish such a clash below a required field.
schema_comparable(_,A,B) :- disjoint_forms(A,B).
schema_comparable(I,record(Fs),record(Rs)) :-
    forall((member(K-T,Rs),memberchk(K-A,Fs)),schema_comparable(I,A,T)).

disjoint_forms(A,B) :- modeled_feature(literal(A)), composite(B).
disjoint_forms(A,B) :- composite(A), modeled_feature(literal(B)).
composite(adt(_,_,_)).
composite(record(_)).

invalid(Path,N,Detail) :-
    throw(error(invalid_certificate(Path,N,Detail),
        'Compare the schema operand contexts, admission and wrapped result with Schema operations in source-surface.md')).
