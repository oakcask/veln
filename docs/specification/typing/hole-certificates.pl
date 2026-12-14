:- module(hole_certificates,[index_hole_roots/2,check_hole/7]).
:- use_module('direct-calls.pl',[explicit/2]).
:- use_module('typing-model.pl').
:- use_module('observed-types.pl',[observed_type/2]).
:- use_module('type-terms.pl',[type_term/1]).

% A root is not necessarily a tail. Root order includes deferred body
% lines, which can rule out the previous expression as the final line.
index_hole_roots(I,Facts) :-
    ( memberchk(node(_,_,hole,_,_,_,_),Facts) ->
        maplist(index_root(I),Facts), maplist(index_parent(I),Facts)
    ; true ).

index_root(I,root(F,Kind,N)) :- !,
    trie_update(I,last_root(F),N), trie_insert(I,written_root(F,N),Kind).
index_root(_,_).

index_parent(I,node(F,N,K,Children,_,_,_)) :-
    ( K == call, Children = [_|Args], trie_lookup(I,decision(N),_),
      \+ trie_lookup(I,pipeline_rhs(N),true) -> index_children(I,F,Args,argument(N,Args))
    ; K = record(Keys), Keys = [_|_], trie_lookup(I,written_root(F,N),expr) ->
      index_children(I,F,Children,field(N,Keys,Children))
    ; true ), !.
index_parent(_,_).

index_children(I,F,Children,Context) :-
    forall((member(Id,Children),trie_lookup(I,node(Id),value(F,hole,_,_))),
           trie_insert(I,hole_parent(Id),Context)).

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

% A rejected argument can still have a declared requirement. Do not use the
% argument evidence, the call result, or a provisional generic instance to
% recover it. An applied, local, or unresolved target is a different witness.
hole_input(I,none,_,N,_,required(T)) :-
    trie_lookup(I,hole_parent(N),argument(Parent,Args)),
    trie_lookup(I,decision(Parent),decision(_,some(Key),true,_,_)),
    \+ trie_lookup(I,binders(Key),_),
    \+ trie_lookup(I,local_target(Parent),_),
    trie_lookup(I,signature(Key),signature(_,Params,_,_)),
    same_length(Args,Params), nth1(Position,Args,N),
    nth1(Position,Params,param(_,_,_,T)),
    observed_type(T,Type), type_term(Type).

% Record literal labels select fields of the declared result, not of the
% compiler's reported record type. A discarded literal has no such context.
hole_input(I,none,F,N,record(Fs),required(T)) :-
    trie_lookup(I,hole_parent(N),field(Parent,Keys,Children)),
    trie_lookup(I,last_root(F),Parent),
    \+ trie_lookup(I,defer_line(Parent),true),
    \+ trie_lookup(I,inferred_result(F),true),
    same_length(Keys,Children), sort(Keys,Unique), same_length(Unique,Keys),
    nth1(Position,Children,N), nth1(Position,Keys,Field),
    memberchk(Field-T,Fs), observed_type(T,Type), type_term(Type).
