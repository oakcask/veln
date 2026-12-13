:- module(fixed_helpers, [check_helper/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_helper(Rules,Index,Path,H,node(F,Id,call,[_|Args],_,Actual,Effects),Status) :-
    ( maplist(child(Index,F),Args,Ps,Contexts),
      once(signature(Rules,H,Ps,Expected,T)) ->
        ( Actual == none -> Status = missing
        ; maplist(context,Contexts,Expected), observed_type(Actual,T), Effects == [] -> Status = contextual
        ; throw(error(invalid_certificate(Path,Id,helper(H,Ps,Contexts,T,Actual,Effects)),
                'Compare parameter contexts, result and invocation effects with Helper Signatures in prelude-helpers.md')) )
    ; Status = unsupported ).

signature(Rules,H,Ps,Ps,T) :-
    modeled_feature(fixed_helpers), derive(Rules,synth(prelude,helper(H,Ps),T,row([],[])),_).
signature(Rules,H,Ps,Contexts,T) :-
    modeled_feature(collection_queries), derive(Rules,query(H,Ps,Contexts,T),_).

context(none,none).
context(Observed,Expected) :- observed_type(Observed,Expected).

child(Index,F,Id,T,Context) :-
    trie_lookup(Index,node(Id),value(F,_,Context,A)), observed_type(A,T).
