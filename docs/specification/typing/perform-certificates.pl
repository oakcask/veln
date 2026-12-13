:- module(perform_certificates,[check_perform/6,mark_effect_children/2]).
:- use_module('typing-model.pl').
:- use_module('observed-types.pl').
:- use_module('type-terms.pl').

mark_effect_children(I,node(_,N,K,Children,_,_,_)) :-
    ( effect_boundary(K) ; trie_lookup(I,conditional_effect(N),true) ), !,
    forall(member(C,Children),trie_update(I,conditional_effect(C),true)).
mark_effect_children(_,_).

% The final per-node effects can be removed by an enclosing handler or a
% rejected argument transaction; those effects are not an operation's row.
effect_boundary(handle(_)).
effect_boundary(call).
effect_boundary(perform(_,_)).
effect_boundary(binary('PipeGreater')).

check_perform(Rules,I,Path,node(F,N,perform(_,Name),Ids,_,Actual,Effects),Failed,Status) :-
    ( \+ trie_lookup(I,conditional_effect(N),true),
      trie_lookup(I,performed(N),operation(Effect,Selected,Params,Return,Admitted)),
      maplist(observed_type,Params,Ps), observed_type(Return,T),
      maplist(operand(I,F,Failed),Ids,Args), modeled_feature(scoped_direct(I,Ps,T,Args)) ->
        ( Name == Selected -> true ; invalid(Path,N,operation_name(Selected,Name)) ),
        Env = operation(Effect,Selected,Ps,T),
        once(derive(Rules,perform_result(Env,T,Row),_)),
        ( once(derive_scoped(Rules,I,synth(Env,perform(Selected,Args),T,Row),_)) ->
            Admit = true, Status = admitted
        ; Admit = false, Status = refused ),
        ( Admit == Admitted -> true ; invalid(Path,N,operation_admission(Admit,Admitted)) ),
        sort(Effects,Labels),
        ( observed_type(Actual,T), Row == row([ref(nominal,Effect)],[]), Labels == [Effect] -> true
        ; invalid(Path,N,operation_result(T,Actual,Row,Labels)) )
    ; Status = unsupported ).

operand(I,F,Failed,N,arg(T,accepted)) :-
    trie_lookup(I,node(N),value(F,K,_,Wire)), observed_type(Wire,T),
    ( Failed == false ; simple(K) ).

simple(local(_,_)).
simple(K) :- modeled_feature(literal(K)).

invalid(Path,N,Fact) :-
    throw(error(invalid_certificate(Path,N,Fact),
        'Compare the operation signature, arguments and nominal row with effects.md')).
