:- module(pattern_certificates, [pattern_bindings/4, committed_arm_bindings/3, completed_decomposition/3]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('source-payloads.pl').
:- use_module('arm-read-certificates.pl', [residual_binding_type/6]).

% Scope and shadowing have already been resolved to distinct declaration
% keys. Never use an arm's result as a premise for its own bindings.
pattern_bindings(Rules,Index,node(F,Id,K,Children,E,A,_),Bindings) :-
    ( K == match, Children = [Input|Arms],
      trie_lookup(Index,node(Input),value(F,_,_,Wire)), observed_type(Wire,T), type_term(T) ->
        findall(B,(member(Arm,Arms),arm_binding(Rules,Index,F,Id,Arm,T,B)),Here)
    ; Here = [] ),
    ( trie_lookup(Index,decompose(Id),let(Annotated,Pattern)),
      initializer(Annotated,E,A,Value), observed_type(Value,Type), type_term(Type) ->
        findall(B,binding(Rules,Index,unselected,Type,Pattern,B),There), append(Here,There,Bindings)
    ; Bindings = Here ).

% A qualified pattern selects an owner in the source resolver. Its type
% comes from the scrutinee and selected payload templates, not the name path
% or the type retained for the subsequent binding read.
arm_binding(Rules,I,F,M,Arm,T,B) :-
    trie_lookup(I,arm(M,Arm),P),
    ( P = binding(Key,_), residual_binding_type(Rules,I,F,Arm,Key,U) -> true ; U = T ),
    binding(Rules,I,arm_path(M,Arm,[]),U,P,B).

% A retained declaration supplies a read environment, not proof of pattern
% admission or of the projection from the scrutinee. Use the resolved key and
% the owning arm's binding name, never an observation of the read itself.
committed_arm_bindings(Index,node(F,N,match,[_|Arms],_,_,_),Bindings) :- !,
    findall(binding(Key,Name,T),
        ( member(Arm,Arms), trie_lookup(Index,arm(N,Arm),Pattern),
          binding_key(Pattern,Key,Name), trie_lookup(Index,match_binding(F,Key),Wire),
          observed_type(Wire,T), type_term(T) ), Bindings).
committed_arm_bindings(_,_,[]).

% Scope and order still come from the binding pattern of this initializer.
completed_decomposition(Index,node(F,Id,_,_,_,_,_),Bindings) :-
    ( trie_lookup(Index,decompose(Id),let(false,Pattern)) ->
        findall(binding(Key,Name,T),
            ( binding_key(Pattern,Key,Name), trie_lookup(Index,completed_local(F,Key),T) ),
            Bindings)
    ; Bindings = [] ).

binding_key(binding(Key,Name),Key,Name).
binding_key(fields(Fs),Key,Name) :- member(_-P,Fs), binding_key(P,Key,Name).
binding_key(variant(_,Args),Key,Name) :- member(P,Args), binding_key(P,Key,Name).

initializer(true,E,_,E).
initializer(false,_,A,A) :- A \== record([]), A \= fn(_,_,_,_).

binding(Rules,_,_,T,binding(Key,Name),binding(Key,Name,U)) :-
    step(Rules,T,[],U).
binding(Rules,I,Scope,T,fields(Fs),B) :-
    member(K-P,Fs), step(Rules,T,[field(K)],U),
    descend(Scope,field(K),Child), binding(Rules,I,Child,U,P,B).
binding(Rules,I,Scope,T,variant(Names,Args),B) :-
    ( selected_at(I,Scope,Owner,V) ->
        Names = [_,_|_], selected_payloads(Rules,I,T,Owner,V,Ts), payload_member(Args,Ts,N,P,U)
    ; variant_payloads(Rules,I,T,Names,Ts) ->
        payload_member(Args,Ts,N,P,U)
    ; ( Names = [V] ; Names = [Base,V], qualifier(Base,V) ),
      position(Args,N,Slot,P), step(Rules,T,[payload(V,Slot)],U) ),
    descend(Scope,payload(N),Child), binding(Rules,I,Child,U,P,B).

selected_at(I,arm_path(M,Arm,Reversed),Owner,V) :-
    trie_lookup(I,selected_pattern(M,Arm,Reversed),selected(Owner,V)).

descend(unselected,_,unselected).
descend(arm_path(M,Arm,Reversed),Step,arm_path(M,Arm,[Step|Reversed])).

step(Rules,T,Steps,U) :-
    modeled_feature(binding_path(T,Steps)), once(derive(Rules,binding_type(T,Steps,U),_)).

payload_member(Args,Ts,N,P,U) :-
    same_length(Args,Ts), payload_member(Args,Ts,0,N,P,U).

payload_member([P|_],[U|_],N,N,P,U).
payload_member([_|Ps],[_|Us],I,N,P,U) :-
    J is I + 1, payload_member(Ps,Us,J,N,P,U).

qualifier('Option','Some').
qualifier('Result','Ok').
qualifier('Result','Err').
qualifier('List','Cons').
position([P],0,only,P).
position([P,_],0,head,P).
position([_,P],1,tail,P).
