:- module(pattern_certificates, [pattern_bindings/4]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% Scope and shadowing have already been resolved to distinct declaration
% keys. Never use an arm's result as a premise for its own bindings.
pattern_bindings(Rules,Index,node(F,Id,K,Children,E,A,_),Bindings) :-
    ( K == match, Children = [Input|Arms],
      trie_lookup(Index,node(Input),value(F,_,_,Wire)), observed_type(Wire,T), type_term(T) ->
        findall(B,(member(Arm,Arms),trie_lookup(Index,arm(Id,Arm),P),binding(Rules,T,P,B)),Here)
    ; Here = [] ),
    ( trie_lookup(Index,decompose(Id),let(Annotated,Pattern)),
      initializer(Annotated,E,A,Value), observed_type(Value,Type), type_term(Type) ->
        findall(B,binding(Rules,Type,Pattern,B),There), append(Here,There,Bindings)
    ; Bindings = Here ).

initializer(true,E,_,E).
initializer(false,_,A,A) :- A \== record([]), A \= fn(_,_,_,_).

binding(Rules,T,P,binding(Key,Name,U)) :-
    path(P,Key,Name,Steps), modeled_feature(binding_path(T,Steps)),
    once(derive(Rules,binding_type(T,Steps,U),_)).

path(binding(Key,Name),Key,Name,[]).
path(fields(Fs),Key,Name,[field(K)|Ps]) :- member(K-P,Fs), path(P,Key,Name,Ps).
path(variant(Names,Args),Key,Name,[payload(V,I)|Ps]) :-
    ( Names = [V] ; Names = [Base,V], qualifier(Base,V) ),
    position(Args,I,P), path(P,Key,Name,Ps).

qualifier('Option','Some').
qualifier('Result','Ok').
qualifier('Result','Err').
qualifier('List','Cons').
position([P],only,P).
position([P,_],head,P).
position([_,P],tail,P).
