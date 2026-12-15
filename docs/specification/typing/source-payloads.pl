:- module(source_payloads, [index_variants/4, runtime_payload_descriptor/5, variant_payloads/5, selected_payloads/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module(library(terms)).

% Convert parameter positions to scoped rigids once per declaration, before
% any pattern is examined. Keep self distinct from every source parameter.
index_variants(Index,Id,Names,Variants) :-
    maplist(binder(Id),Names,Bs), binder(Id,'$self',Self),
    maplist(index_variant(Index,Id,Names,Bs,Self),Variants).

index_variant(Index,Id,Names,Bs,Self,variant(V,Fields)) :-
    ( maplist(template(Id,Names,Self),Fields,Ts) ->
        trie_insert(Index,payloads(Id,V),descriptor(Id,V,Self,Bs,Ts))
    ; true ).

% The arity is declared, independent of which parameters occur in the
% selected variant. Private binder names encode positions only.
runtime_payload_descriptor(Id,V,Arity,Fields,descriptor(Id,V,Self,Bs,Ts)) :-
    Last is Arity - 1, numlist(0,Last,Positions),
    maplist(atom_concat('$runtime_parameter_'),Positions,Names),
    maplist(binder(Id),Names,Bs), binder(Id,'$self',Self),
    maplist(template(Id,Names,Self),Fields,Ts).

binder(Id,N,rigid(ref(owner(resolved,Id),N),N)).
template(_,_,Self,self_type,Self).
template(Id,Names,_,Wire,T) :-
    mapsubterms(parameter(Id,Names),Wire,Marked), observed_type(Marked,T).
parameter(Id,Names,parameter(I),rigid(Id,N)) :- nth0(I,Names,N).

variant_payloads(Rules,Index,Type,Names,Ts) :-
    base(Type,B,V), B = adt(owner(resolved,Id),Id,_),
    ( Names = [V] ; Names = [Id,V] ),
    selected_payloads(Rules,Index,Type,Id,V,Ts).

selected_payloads(Rules,I,T,Id,V,Ts) :-
    base(T,B,V), B = adt(owner(resolved,Id),Id,_),
    trie_lookup(I,payloads(Id,V),D), modeled_feature(source_payloads(B,D)),
    once(derive(Rules,source_payloads(T,V,D,Ts),_)).

base(adt(O,N,Args),adt(O,N,Args),_).
base(singleton(B,V),B,V).
base(finite_set(B,_),B,_).
