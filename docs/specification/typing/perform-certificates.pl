:- module(perform_certificates,[check_perform/6,mark_effect_children/2]).
:- use_module('typing-model.pl').
:- use_module('handler-certificates.pl',[residual_call_effects/4]).
:- use_module('observed-types.pl').
:- use_module('type-terms.pl').

mark_effect_children(I,node(_,N,K,Children,_,_,_)) :-
    ( effect_boundary(K) ; trie_lookup(I,conditional_effect(N),true) ), !,
    ( committed_call_arguments(I,N,K,Children,Args) ->
        mark_accepted_argument_effects(I,N,Args)
    ; transparent_argument_form(K), \+ trie_lookup(I,deferred(N),true),
      trie_lookup(I,committed_argument_effect(N),true) ->
        forall(member(C,Children), trie_update(I,committed_argument_effect(C),true))
    ; true ),
    forall(member(C,Children),trie_update(I,conditional_effect(C),true)).
mark_effect_children(_,_).

% The direct argument of an admitted deferred call outside another effect
% boundary retains its contribution. This witness does not propagate further
% or authorize a handler or another deferred computation in that argument.
mark_accepted_argument_effects(I,N,Args) :-
    ( trie_lookup(I,deferred(N),true) ->
        forall(member(A,Args), trie_update(I,committed_deferred_argument_effect(A),true))
    ; forall(member(A,Args), trie_update(I,committed_argument_effect(A),true)) ).

% An ordinary admitted invocation does not remove argument effects. Do not
% cross an enclosing handler, pipeline, or uncommitted invocation here.
committed_call_arguments(I,N,call,[_|Args],Args) :-
    \+ trie_lookup(I,pipeline_rhs(N),true),
    ( \+ trie_lookup(I,conditional_effect(N),true)
    ; \+ trie_lookup(I,deferred(N),true), trie_lookup(I,committed_argument_effect(N),true) ),
    trie_lookup(I,decision(N),decision(_,some(_),true,true,Evidence)),
    maplist(accepted_argument,Args,Evidence).

accepted_argument(Id,evidence(Id,accepted)).

transparent_argument_form(begin).
transparent_argument_form(branch).
transparent_argument_form(if).
transparent_argument_form(match).

% The final per-node effects can be removed by an enclosing handler or a
% rejected argument transaction; those effects are not an operation's row.
effect_boundary(handle(_)).
effect_boundary(call).
effect_boundary(perform(_,_)).
effect_boundary(binary('PipeGreater')).

check_perform(Rules,I,Path,node(F,N,perform(_,Name),Ids,_,Actual,Effects),Failed,Status) :-
    ( operation_scope(I,N,Failed,Removed),
      trie_lookup(I,performed(N),operation(Effect,Selected,Admitted)),
      trie_lookup(I,operation_signature(Effect,Selected),signature(Params,Return)),
      maplist(observed_type,Params,Ps), observed_type(Return,T),
      maplist(operand(I,F,Failed),Ids,Args), modeled_feature(scoped_direct(I,Ps,T,Args)) ->
        ( Name == Selected -> true ; invalid(Path,N,operation_name(Selected,Name)) ),
        Env = operation(Effect,Selected,Ps,T),
        once(derive(Rules,perform_result(Env,T,Row),_)),
        ( once(derive_scoped(Rules,I,synth(Env,perform(Selected,Args),T,Row),_)) ->
            Admit = true, Status = admitted
        ; Admit = false, Status = refused ),
        ( Admit == Admitted -> true ; invalid(Path,N,operation_admission(Admit,Admitted)) ),
        Row = row([ref(nominal,Effect)],[]),
        retained_operation_effects(Rules,Effect,Removed,Retained),
        sort(Effects,Labels),
        ( observed_type(Actual,T) -> true ; invalid(Path,N,operation_result(T,Actual)) ),
        ( Labels == Retained -> true ; invalid(Path,N,operation_effects(Retained,Labels)) )
    ; Status = unsupported ).

% Only resolved handled bodies and direct construction arguments supply a
% mask. For unmasked deferred code, use only the immediate accepted operand
% of an ordinary call: broader deferred subtrees may cross another boundary.
operation_scope(I,N,Failed,Removed) :-
    ( trie_lookup(I,conditional_effect(N),true) ->
        Failed == false,
        ( trie_lookup(I,deferred(N),true) ->
            trie_lookup(I,committed_deferred_argument_effect(N),true), Removed = []
        ; trie_lookup(I,handler_body_scope(N),Removed) -> true
        ; trie_lookup(I,handler_argument_scope(N),Removed) -> true
        ; trie_lookup(I,committed_argument_effect(N),true), Removed = [] )
    ; Removed = [] ).

retained_operation_effects(_,Effect,[],[Effect]) :- !.
retained_operation_effects(Rules,Effect,Removed,Retained) :-
    residual_call_effects(Rules,[Effect],Removed,Retained).

operand(I,F,Failed,N,arg(T,accepted)) :-
    trie_lookup(I,node(N),value(F,K,_,Wire)), observed_type(Wire,T),
    ( Failed == false ; simple(K) ).

simple(local(_,_)).
simple(K) :- modeled_feature(literal(K)).

invalid(Path,N,Fact) :-
    throw(error(invalid_certificate(Path,N,Fact),
        'Compare the operation signature, arguments and nominal row with effects.md')).
