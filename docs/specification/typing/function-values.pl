:- module(function_values, [check_reference/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_reference(Rules,Index,Path,Key,node(_,Id,_,Children,Expected,Actual,Effects),Status) :-
    ( trie_lookup(Index,signature(Key),signature(_,Params,R,Labels)),
      maplist(fixed,Params,Ps), observed_type(fn(Ps,none,R,effects(Labels)),Fn),
      modeled_feature(declared(Fn)),
      selection(Index,Id,Key,Fn,Expected,Goal,ExpectedType,Result) ->
        ( Actual == none -> Status = missing
        ; Children == [], Effects == [], observed_type(Actual,ExpectedType),
          outcome(Rules,Goal,accepted) -> Status = Result
        ; throw(error(invalid_certificate(Path,Id,reference(Key,Goal,Actual)),
              'Compare the declaration, selection and callable against Generic declarations as monomorphic function values in types.md')) )
    ; Status = unsupported ).

fixed(param(_,_,false,T),T).

selection(Index,Id,D,Fn,_,synth(declared(D,Fn),reference(D),Fn,row([],[])),Fn,synthesized) :-
    \+ trie_lookup(Index,value_instance(Id),_), \+ sub_term(rigid(_,_),Fn).
selection(Index,Id,D,Fn,Expected,check(scheme(D,B,Ps,R,Row),reference(D,X),T,row([],[])),T,contextual) :-
    trie_lookup(Index,value_instance(Id),selection([Arg],Selected)),
    Fn = fn(Ps,none,R,Row), setof(rigid(K,N),sub_term(rigid(K,N),Fn),[B]),
    modeled_feature(scheme(B,[R|Ps],Row)), observed_type(Arg,X),
    observed_type(Expected,T), T = fn(_,none,_,_), observed_type(Selected,T).
