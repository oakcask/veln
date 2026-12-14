:- module(hole_certificates,[index_hole_roots/2,check_hole/7]).
:- use_module('direct-calls.pl',[explicit/2]).
:- use_module('typing-model.pl').

% A root is not necessarily a tail. Root order includes deferred body
% lines, which can rule out the previous expression as the final line.
index_hole_roots(I,Facts) :-
    ( memberchk(node(_,_,hole,_,_,_,_),Facts) -> maplist(index_root(I),Facts)
    ; true ).

index_root(I,root(F,_,N)) :- !, trie_update(I,last_root(F),N).
index_root(_,_).

check_hole(Rules,I,Path,node(F,N,hole,_,Expected,Actual,Effects),Body,Root,Status) :-
    ( Body = body(F,Return,false,_), hole_input(I,Root,F,N,Return,Input),
      once(derive(Rules,hole_context(Input,Type),_)) ->
        ( Expected == Type, Actual == Type, Effects == [] -> Status = contextual
        ; throw(error(invalid_certificate(Path,N,hole_type(Type,Expected,Actual,Effects)),
                     'Compare the hole expectation with its enclosing declared context')) )
    ; Status = unsupported ).

hole_input(I,root(F,expr,N),F,N,Return,Input) :-
    \+ trie_lookup(I,defer_line(N),true), trie_lookup(I,last_root(F),Last),
    ( N \== Last -> Input = discarded
    ; Return \== none, \+ trie_lookup(I,inferred_result(F),true), Input = required(Return) ).
hole_input(_,root(F,let(binding(_,_),some(Text)),N),F,N,_,required(T)) :- explicit(Text,T).
