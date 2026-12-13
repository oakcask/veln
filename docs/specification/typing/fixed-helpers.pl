:- module(fixed_helpers, [check_helper/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_helper(Rules,Index,Path,H,node(F,Id,call,[_|Args],_,Actual,Effects),Status) :-
    ( modeled_feature(fixed_helpers),
      once(derive(Rules,synth(prelude,helper(H,Ps),T,row([],[])),_)),
      maplist(child(Index,F),Args,Ps,Contexts) ->
        ( Actual == none -> Status = missing
        ; maplist(observed_type,Contexts,Ps), observed_type(Actual,T), Effects == [] -> Status = contextual
        ; throw(error(invalid_certificate(Path,Id,helper(H,Ps,Contexts,T,Actual,Effects)),
                'Compare parameter contexts, result and invocation effects with Helper Signatures in prelude-helpers.md')) )
    ; Status = unsupported ).

child(Index,F,Id,T,Context) :-
    trie_lookup(Index,node(Id),value(F,_,Context,A)), observed_type(A,T).
