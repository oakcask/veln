:- module(observed_types, [observed_type/2, observed_row/2, refinable/1, declaration_binders/3]).
:- use_module('type-terms.pl').

% Translate versioned observations, without resolving any names. The opaque
% resolved token contains the full identity, not a module path to parse.
observed_type(T,T) :- modeled_feature(literal(T)).
observed_type(rigid(Id,N),rigid(ref(owner(resolved,Id),N),N)).
observed_type(adt(builtin,N,Args),adt(builtin,N,Types)) :-
    maplist(observed_type,Args,Types).
% A resolved token identifies the declaration, including its owner. The
% separate displayed name may be an alias, even inside a refinement.
observed_type(adt(resolved(Id),_,Args),adt(owner(resolved,Id),Id,Types)) :-
    maplist(observed_type,Args,Types).
observed_type(singleton(B,V),singleton(Base,V)) :- observed_type(B,Base).
observed_type(finite_set(B,Vs),finite_set(Base,Variants)) :-
    observed_type(B,Base), sort(Vs,Variants), same_length(Vs,Variants).
observed_type(record(Fs),record(Fields)) :-
    maplist(observed_field,Fs,Pairs), keysort(Pairs,Fields).
observed_type(fn(Ps,R,T,effects(Labels)),fn(Params,Rest,Result,Row)) :-
    observed_row(Labels,Row), maplist(observed_type,Ps,Params),
    observed_rest(R,Rest), observed_type(T,Result).

observed_field(Name-T,Name-Type) :- observed_type(T,Type).
observed_rest(none,none).
observed_rest(some(T),some(Type)) :- observed_type(T,Type).
observed_row(Names,row(Labels,[])) :-
    sort(Names,Sorted), maplist(effect_ref,Sorted,Labels),
    modeled_feature(invocation_row(row(Labels,[]))).
effect_ref(Name,ref(builtin,Name)).

refinable(rest(_)).
refinable(adt(_,_,_)).
refinable(singleton(_,_)).
refinable(finite_set(_,_)).

% Recover opaque identities in declaration order, not traversal order.
declaration_binders(Names,Types,Bs) :-
    setof(rigid(K,N),sub_term(rigid(K,N),Types),Rigids),
    same_length(Names,Rigids), maplist(identity_for(Rigids),Names,Bs).
identity_for(Rigids,N,rigid(K,N)) :- memberchk(rigid(K,N),Rigids).
