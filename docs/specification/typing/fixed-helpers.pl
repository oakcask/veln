:- module(fixed_helpers, [check_helper/6, check_selected_query/9]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_helper(Rules,Index,Path,H,node(F,Id,call,[_|Args],_,Actual,Effects),Status) :-
    ( maplist(child(Index,F),Args,Ps,Contexts),
      once(signature(Rules,H,Ps,Expected,T)),
      \+ ( sub_term(adt(owner(resolved,Nominal),_,_),[T|Ps]), trie_lookup(Index,source_adt(Nominal),_) ) ->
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

% The selected declaration identifies the standard contract. The first
% argument, not a declaration placeholder or the scalar result, picks its
% collection shape. An excess argument is examined without a context.
check_selected_query(Rules,I,Path,F,N,H,Ids,invocation(Actual,Effects,Decision),Status) :-
    ( Ids = [C|_], child(I,F,C,T,_), modeled_feature(collection_queries),
      once(derive(Rules,unary_query_call(H,T,Ids,Arity,R),_)) ->
        ( Actual == none -> Status = missing
        ; Decision = decision(_,_,Arity,Arity,[evidence(C,accepted)]),
          maplist(unconstrained(I,F),Ids), observed_type(Actual,R), Effects == [] ->
            ( Arity == true -> Status = admitted ; Status = refused )
        ; throw(error(invalid_certificate(Path,N,selected_query(H,Ids,R,Actual,Effects,Decision)),
                'Compare the selected query with the contextual collection rules in prelude-helpers.md')) )
    ; Status = unsupported ).

unconstrained(I,F,N) :- trie_lookup(I,node(N),value(F,_,none,_)).
