:- module(source_variance, [index_source_classes/2]).
:- use_module('type-terms.pl').
:- use_module(library(assoc)).
:- use_module(library(pairs)).

% Solve the simultaneous equations from the least element. An absent or
% unsupported constructor is not evidence of its compiler classification.
% Drop incomplete declarations and their dependents instead of issuing a
% refusal based on a guessed invariant. Nullary types contribute no variables.
index_source_classes(Index,Facts) :-
    findall(Id-decl(N,Fields),
        ( member(source_adt(Id,Names,Variants),Facts), Names = [_|_],
          length(Names,N), findall(T,(member(variant(_,Fs),Variants),member(T,Fs)),Fields) ),
        Declarations),
    maplist(initial,Declarations,Pairs), list_to_assoc(Pairs,Bottom),
    fixed_point(Declarations,Bottom,Classes),
    forall(gen_assoc(Id,Classes,Vs),trie_insert(Index,source_classes(Id),Vs)).

initial(Id-decl(N,_),Id-Vs) :- length(Vs,N), maplist(=(irrelevant),Vs).

fixed_point(Declarations,Before,After) :-
    findall(Id-Vs, (member(Id-decl(N,Fields),Declarations),
        get_assoc(Id,Before,Old),
        maplist(occurrences(Before,Old,covariant),Fields,Occurrences),
        length(Zero,N), maplist(=(irrelevant),Zero), foldl(union,Occurrences,Zero,Vs)), Pairs),
    list_to_assoc(Pairs,Next),
    ( Before == Next -> After = Next ; fixed_point(Declarations,Next,After) ).

occurrences(_,Vs,Position,parameter(I),Result) :- !,
    same_length(Vs,Result), nth0(I,Result,Position,Others), maplist(=(irrelevant),Others).
occurrences(_,Vs,Position,self_type,Result) :- !,
    maplist(compose(Position),Vs,Result).
occurrences(C,Vs,Position,fn(Ps,Rest,T,_),Result) :- !,
    compose(Position,contravariant,Input),
    ( Rest = some(V) -> Inputs = [V|Ps] ; Inputs = Ps ),
    maplist(occurrences(C,Vs,Input),Inputs,Arguments),
    occurrences(C,Vs,Position,T,Return), foldl(union,Arguments,Return,Result).
occurrences(C,Vs,Position,record(Fs),Result) :- !,
    pairs_values(Fs,Types), many(C,Vs,Position,Types,Result).
occurrences(C,Vs,Position,singleton(B,_),Result) :- !,
    occurrences(C,Vs,Position,B,Result).
occurrences(C,Vs,Position,finite_set(B,_),Result) :- !,
    occurrences(C,Vs,Position,B,Result).
occurrences(C,Vs,Position,adt(Owner,Name,As),Result) :- !,
    ( As == [] -> empty(Vs,Result)
    ; classes(C,Owner,Name,As,Classes),
      maplist(compose(Position),Classes,Positions),
      maplist(occurrences(C,Vs),Positions,As,Found),
      empty(Vs,Zero), foldl(union,Found,Zero,Result) ).
occurrences(_,Vs,_,T,Result) :-
    ( modeled_feature(literal(T)) ; T = rigid(_,_) ), empty(Vs,Result).

classes(_,builtin,Name,As,Vs) :-
    length(As,N), modeled_feature(immutable(Name,N)), length(Vs,N), maplist(=(covariant),Vs).
classes(C,resolved(Id),_,As,Vs) :- get_assoc(Id,C,Vs), same_length(As,Vs).

many(C,Vs,P,Ts,Result) :-
    maplist(occurrences(C,Vs,P),Ts,Found),
    empty(Vs,Zero), foldl(union,Found,Zero,Result).
empty(Vs,Zero) :- same_length(Vs,Zero), maplist(=(irrelevant),Zero).
union(A,B,C) :- maplist(combine,A,B,C).
combine(A,B,C) :-
    ( A == B -> C = A ; A == irrelevant -> C = B ; B == irrelevant -> C = A ; C = invariant ).

% Composition is in traversal order, so an already invariant position
% remains invariant even beneath an irrelevant constructor parameter.
compose(covariant,V,V).
compose(contravariant,covariant,contravariant).
compose(contravariant,contravariant,covariant).
compose(contravariant,invariant,invariant).
compose(contravariant,irrelevant,irrelevant).
compose(invariant,_,invariant).
compose(irrelevant,_,irrelevant).
