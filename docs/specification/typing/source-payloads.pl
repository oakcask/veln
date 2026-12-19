:- module(source_payloads, [index_variants/4, runtime_payload_descriptor/5, variant_payloads/5, variant_payload_types/5, selected_payloads/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module(library(terms)).

% Convert parameter positions to scoped rigids once per declaration, before
% any pattern is examined. Keep self distinct from every source parameter.
index_variants(Index,Id,Names,Variants) :-
    maplist(binder(Id),Names,Bs), binder(Id,'$self',Self),
    setup_call_cleanup(trie_new(Positions),
        ( index_values(Positions,0,Names),
          maplist(index_variant(Index,Id,Positions,Bs,Self),Variants) ),
        trie_destroy(Positions)).

index_values(_,_,[]) :- !.
index_values(I,N,[V|Vs]) :-
    trie_insert(I,N,V), Next is N+1, index_values(I,Next,Vs).

index_variant(Index,Id,Positions,Bs,Self,variant(V,Fields)) :-
    ( maplist(template(Id,Positions,Self),Fields,Ts) ->
        trie_insert(Index,payloads(Id,V),descriptor(Id,V,Self,Bs,Ts))
    ; true ).

% The arity is declared, independent of which parameters occur in the
% selected variant. Private binder names encode positions only.
runtime_payload_descriptor(Id,V,Arity,Fields,descriptor(Id,V,Self,Bs,Ts)) :-
    Last is Arity - 1, numlist(0,Last,Positions),
    maplist(atom_concat('$runtime_parameter_'),Positions,Names),
    maplist(binder(Id),Names,Bs), binder(Id,'$self',Self),
    setup_call_cleanup(trie_new(PositionsIndex),
        ( index_values(PositionsIndex,0,Names),
          maplist(template(Id,PositionsIndex,Self),Fields,Ts) ),
        trie_destroy(PositionsIndex)).

binder(Id,N,rigid(ref(owner(resolved,Id),N),N)).
template(_,_,Self,self_type,Self).
template(Id,Positions,_,Wire,T) :-
    mapsubterms(parameter(Id,Positions),Wire,Marked), observed_type(Marked,T).
parameter(Id,Positions,parameter(I),rigid(Id,N)) :- trie_lookup(Positions,I,N).

variant_payloads(Rules,Index,Type,Names,Ts) :-
    variant_path(Type,Names,Id,V), selected_payloads(Rules,Index,Type,Id,V,Ts).

variant_path(Type,Names,Id,V) :-
    base(Type,adt(owner(resolved,Id),Id,_),V), ( Names = [V] ; Names = [Id,V] ).

% Prove owner, tag and the ordered substitution once for this selection.
% A template can only observe the distinct binders it mentions. Narrow the
% substitution before applying the existing instantiate judgement: passing
% the full lists at each proof copies/checks unrelated type arguments and
% performs a linear binder search even for a bare parameter.
variant_payload_types(Rules,I,T,Names,Types) :-
    variant_path(T,Names,Id,V),
    base(T,B,V), B = adt(owner(resolved,Id),Id,Xs),
    trie_lookup(I,payloads(Id,V),descriptor(Id,V,S,Bs,Ts)),
    Empty = descriptor(Id,V,S,Bs,[]),
    modeled_feature(source_payloads(B,Empty)),
    once(derive(Rules,source_payloads(T,V,Empty,[]),_)),
    setup_call_cleanup(trie_new(Substitution),
        ( index_substitution(Substitution,[S|Bs],[B|Xs]),
          maplist(instantiate_payload(Rules,Substitution),Ts,Types) ),
        trie_destroy(Substitution)).

index_substitution(_,[],[]).
index_substitution(I,[B|Bs],[X|Xs]) :-
    trie_insert(I,B,X), index_substitution(I,Bs,Xs).

instantiate_payload(Rules,Substitution,T,Type) :-
    type_term(T),
    findall(Rigid, (sub_term(Rigid,T), Rigid = rigid(_,_)), Uses), sort(Uses,Bs),
    maplist(trie_lookup(Substitution),Bs,Xs),
    modeled_template(Bs,T),
    once(derive(Rules,instantiate(Bs,Xs,T,Type),_)).

selected_payloads(Rules,I,T,Id,V,Ts) :-
    base(T,B,V), B = adt(owner(resolved,Id),Id,_),
    trie_lookup(I,payloads(Id,V),D), modeled_feature(source_payloads(B,D)),
    once(derive(Rules,source_payloads(T,V,D,Ts),_)).

base(adt(O,N,Args),adt(O,N,Args),_).
base(singleton(B,V),B,V).
base(finite_set(B,_),B,_).
