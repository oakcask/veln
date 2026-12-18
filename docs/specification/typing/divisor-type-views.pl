:- module(divisor_type_views, [written_type_view/4, modeled_type_view/4, index_model_type/3,
                              view_shape/3, view_field/4, view_call_result/3, view_nominal/3]).
:- use_module('observed-types.pl',[observed_type/2]).

:- meta_predicate written_type_view(+,+,1,-), modeled_type_view(+,+,1,-).

% The source trie owns these views. Declaration keys are stable across
% independent reads and aliases. Keep record nodes small: a lookup returns
% only one child reference, never a copy of the containing record.
written_type_view(I,Key,Load,View) :-
    ( trie_lookup(I,divisor_type_view(written,Key),Cached) -> View = Cached
    ; ( call(Load,Wire) -> index_written_type(I,Wire,View) ; View = absent ),
      trie_insert(I,divisor_type_view(written,Key),View) ).

modeled_type_view(I,Key,Load,View) :-
    ( trie_lookup(I,divisor_type_view(modeled,Key),Cached) -> View = Cached
    ; ( call(Load,T) -> index_model_type(I,T,View) ; View = unsupported ),
      trie_insert(I,divisor_type_view(modeled,Key),View) ).

view_shape(I,View,Shape) :- trie_lookup(I,divisor_type_shape(View),Shape).
view_field(I,View,Label,Child) :- trie_lookup(I,divisor_type_field(View,Label),Child).
view_call_result(I,View,Result) :- trie_lookup(I,divisor_type_call_result(View),Result).
view_nominal(I,View,T) :- trie_lookup(I,divisor_type_nominal(View),T).

index_written_type(I,record(Fields),View) :- !,
    index_record(I,Fields,written,View).
index_written_type(I,Wire,View) :-
    ( once(observed_type(Wire,T)) -> index_model_type(I,T,View)
    ; Wire = fn(_,_,Return,_) ->
        % Only the written result needs to be modeled for a callable read.
        new_view(I,View), index_written_type(I,Return,Result),
        store_call_result(I,View,Result)
    ; View = unsupported ).

index_model_type(I,record(Fields),View) :- !,
    index_record(I,Fields,modeled,View).
index_model_type(I,fn(_,_,Return,_),View) :- !,
    new_view(I,View), trie_insert(I,divisor_type_shape(View),function),
    index_model_type(I,Return,Result), store_call_result(I,View,Result).
index_model_type(I,T,View) :-
    nominal_type(T), !,
    % A nominal argument can itself contain a wide record. Fetch the full
    % type only to derive its payloads, not to follow an indexed path.
    new_view(I,View), trie_insert(I,divisor_type_shape(View),nominal),
    trie_insert(I,divisor_type_nominal(View),T).
index_model_type(I,T,View) :-
    new_view(I,View), trie_insert(I,divisor_type_shape(View),type(T)).

nominal_type(adt(_,_,_)).
nominal_type(singleton(_,_)).
nominal_type(finite_set(_,_)).

store_call_result(I,View,Result) :-
    ( view_shape(I,Result,_) -> trie_insert(I,divisor_type_call_result(View),Result) ; true ).

index_record(I,Fields,Mode,View) :-
    new_view(I,View), foldl(index_field(I,View,Mode),Fields,true,Complete),
    % Whole-type decoding still requires every field. A written callable
    % projection can follow its own field even if a sibling is unmodeled.
    ( Complete == true -> trie_insert(I,divisor_type_shape(View),record) ; true ).

index_field(I,View,Mode,Label-T,Before,Complete) :-
    ( Mode == written -> index_written_type(I,T,Child) ; index_model_type(I,T,Child) ),
    ( view_field(I,View,Label,_) -> true
    ; trie_insert(I,divisor_type_field(View,Label),Child) ),
    ( Before == true, view_shape(I,Child,_) -> Complete = true ; Complete = false ).

new_view(I,View) :-
    ( trie_lookup(I,divisor_type_counter,View) -> true ; View = 0 ),
    Next is View + 1, trie_update(I,divisor_type_counter,Next).
