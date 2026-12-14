:- module(function_values, [check_reference/7, callable_parameters/3]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_reference(Rules,Index,Path,Key,Mode,node(_,Id,_,Children,Expected,Actual,Effects),Status) :-
    ( trie_lookup(Index,signature(Key),signature(_,Params,R,Labels)),
      callable_parameters(Params,Ps,Rest), observed_type(fn(Ps,Rest,R,effects(Labels)),Fn),
      modeled_feature(declared(Fn)),
      selection(Index,Id,Key,Mode,Fn,Expected,Goal,Selected,Result) ->
        ( Actual == none -> Status = missing
        ; Children == [], Effects == [], observed_type(Actual,Selected),
          once(derive_scoped(Rules,Index,Goal,_)) -> Status = Result
        ; throw(error(invalid_certificate(Path,Id,reference(Key,Goal,Actual)),
              'Compare the declaration, selection and callable against Generic declarations as monomorphic function values in types.md')) )
    ; Status = unsupported ).

callable_parameters([],[],none).
callable_parameters([param(_,_,true,T)],[],some(T)).
callable_parameters([param(_,_,false,T)|Params],[T|Ps],Rest) :- callable_parameters(Params,Ps,Rest).

selection(Index,Id,D,_,Fn,_,synth(declared(D,Fn),reference(D),Fn,row([],[])),Fn,synthesized) :-
    \+ trie_lookup(Index,binders(D),_), \+ trie_lookup(Index,value_instance(Id),_),
    \+ sub_term(rigid(_,_),Fn).
selection(Index,Id,D,completed,Fn,Expected,Goal,Selected,contextual) :-
    Goal = check(selected(scheme(D,Bs,Ps,R,Row),Selected),reference(D,Xs),T,row([],[])),
    trie_lookup(Index,value_instance(Id),selection(Args,Wire)),
    trie_lookup(Index,binders(D),binders(Names,none)),
    Fn = fn(Ps,none,R,Row), declaration_binders(Names,[R|Ps],Bs),
    maplist(observed_type,Args,Xs), maplist(type_term,Xs),
    modeled_feature(scheme(Bs,[R|Ps],Row)),
    observed_type(Expected,T), T = fn(_,none,_,_), observed_type(Wire,Selected),
    modeled_feature(declared(Selected)), modeled_feature(declared(T)),
    scoped_comparable(Index,Selected,T).
