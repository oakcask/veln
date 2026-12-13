:- module(row_comparison, [row_results/2, check_row_laws/1, caller_row/1, sample_row/1]).
:- use_module('typing-model.pl').

% Enumeration is independent of the row_bits relation and of the Rust batch.
prefix(Labels) :-
    L = ref(owner(left,io),'Log'), R = ref(owner(right,io),'Log'),
    member(Labels,[[],[L],[R],[L,R]]).
caller_row(row(L,T)) :- prefix(L), member(T,[[],[effect_var(ref(owner(demo,calls),caller),'E')]]).
sample_row(R) :- caller_row(R).
sample_row(row(L,[effect_var(ref(owner(demo,calls),apply),'E')])) :- prefix(L).

row_results(Rules,Rows) :-
    findall(K-V, row_result(Rules,K,V), Rows),
    length(Rows,N), (N =:= 2356 -> true ; throw(error(unexpected_row_count(N),_))).

row_result(R,includes_row(A,B),D) :-
    sample_row(A), sample_row(B),
    (derive(R,includes_row(A,B),_) -> D=accepted ; D=rejected).
row_result(R,compose(A,B),C) :-
    caller_row(A), caller_row(B), derive(R,compose(A,B,C),_).
row_result(R,substitute_row(A,B),C) :-
    sample_row(A), caller_row(B), derive(R,substitute_row(A,B,C),_).
row_result(R,result_only(row(L,[])),checked(S,I)) :-
    prefix(L), derive(R,result_only(L,S,I),_).
row_result(R,solve_row(P,A,B,U),D) :-
    prefix(L), P=row(L,[]), caller_row(A), caller_row(B), caller_row(U),
    findall(checked(S,I), derive(R,solve_row(P,A,B,U,S,I),_), Decisions),
    ( Decisions=[] -> D=rejected
    ; Decisions=[D] -> true
    ; throw(error(ambiguous_solution(P,A,B,U,Decisions),_)) ).

check_row_laws(R) :-
    forall(sample_row(A), must(included(R,A,A), non_reflexive_row(A))),
    forall((sample_row(A),sample_row(B),included(R,A,B)),
        ( forall((sample_row(C),included(R,B,C)), must(included(R,A,C),non_transitive_row(A,B,C))),
          forall(caller_row(S),
              must((trie_lookup(R,substitute_row(A,S),X),trie_lookup(R,substitute_row(B,S),Y),
                    included(R,X,Y)), non_monotone_substitution(A,B,S))) )),
    forall((caller_row(A),caller_row(B),caller_row(C)),
        must((trie_lookup(R,compose(A,B),X),trie_lookup(R,compose(B,C),Y),
              trie_lookup(R,compose(X,C),V),trie_lookup(R,compose(A,Y),V)),
             non_associative_composition(A,B,C))).

included(R,A,B) :- trie_lookup(R,includes_row(A,B),accepted).
must(Goal,Failure) :- (call(Goal) -> true ; throw(error(Failure,_))).
