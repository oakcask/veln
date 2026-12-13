:- module(source_joins, [source_inference/4]).
:- use_module('type-terms.pl').
:- use_module(library(ordsets)).

% Translate each contribution independently. Never infer the declaration's
% universe from the observed tags or consult the parent's reported result.
source_inference(I,vec(Ts),Goal,adt(builtin,'Vec',[T])) :- source_column(I,Ts,Goal,T).
source_inference(I,arms(Ts),Goal,T) :- source_column(I,Ts,Goal,T).
source_inference(I,conditional(Cs,Ts,B),joined_conditional(Cs,Input),T) :-
    modeled_feature(guards(Cs)), source_column(I,[B|Ts],Input,T).
source_inference(I,dict(Ks,Vs),joined_dictionary(K,V),adt(builtin,'Dict',[Key,Value])) :-
    column(I,Ks,K,Key), column(I,Vs,V,Value),
    ( K = source_join(_,_,_,_) -> true ; V = source_join(_,_,_,_) ).

column(I,Ts,Goal,T) :-
    ( source_column(I,Ts,Source,T) -> Goal = Source
    ; Ts = [A|Rest], modeled_feature(elements(Ts)), Goal = contributions(Rest,A,T) ).

source_column(I,Ts,source_join(B,Tags,Ms,T),T) :-
    Ts = [First|_], base(First,B), B = adt(owner(resolved,Id),Id,Args),
    trie_lookup(I,source_adt(Id),universe(Arity,Tags)), Tags = [_,_|_], length(Args,Arity),
    maplist(contribution(B,Tags),Ts,Ms), modeled_feature(source_masks(B,Tags,Ms)).

base(singleton(B,_),B).
base(finite_set(B,_),B).
base(adt(O,N,Args),adt(O,N,Args)).

contribution(B,Tags,T,Mask) :-
    ( T == B -> Included = Tags
    ; T = singleton(B,V) -> Included = [V]
    ; T = finite_set(B,Included) ),
    ord_subset(Included,Tags), bits(Tags,Included,Mask).

bits([],[],[]).
bits([Tag|Tags],Vs,[Bit|Ms]) :-
    ( Vs = [Tag|Rest] -> Bit = yes ; Rest = Vs, Bit = no ),
    bits(Tags,Rest,Ms).
