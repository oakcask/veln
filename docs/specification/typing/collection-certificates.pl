:- module(collection_certificates, [check_vector/6, check_dictionary/6, columns/3]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('source-joins.pl').

check_vector(Rules,Index,Path,node(F,Id,vec,Ids,E,A,Effects),Failed,Status) :-
    ( vector_context(E,Expected) ->
        ( Effects == [], maplist(element(Index,F,Expected),Ids,Ts) ->
            ( memberchk(none,Ts) -> Status = unsupported
            ; checked(Rules,Index,vec(Ts),E,A,Failed,Result) -> Status = Result
            ; invalid(Path,Id,result(E,A,Ts)) )
        ; invalid(Path,Id,children(Ids,E,Effects)) )
    ; Status = unsupported ).

vector_context(none,none).
vector_context(adt(builtin,'Vec',[T]),T) :- observed_type(T,Type), type_term(Type).

element(Index,F,E,Id,Type) :-
    trie_lookup(Index,node(Id),value(F,_,Expected,A)),
    ( E == none -> true ; E == Expected ),
    ( observed_type(A,T), type_term(T) -> Type = T ; Type = none ).

checked(Rules,Index,Expr,E,A,Failed,Result) :-
    ( E == none ->
        ( A == none -> Result = missing
        ; Failed == true, sub_term(singleton(_,_),Expr) -> Result = unsupported
        ; Failed == false, source_inference(Index,Expr,Goal,T) ->
            derive(Rules,Goal,_), observed_type(A,T), Result = synthesized
        ; observed_type(A,T), type_term(T),
          outcome(Rules,synth([],Expr,T,row([],[])),Decision),
          synthesis(Decision,Rules,Expr,Failed,Result) )
    ; observed_type(E,T), obligations(Expr,Distinct),
      outcome(Rules,check([],Distinct,T,row([],[])),Decision),
      ( Decision == unmodeled -> Result = unsupported
      ; Decision == rejected -> Failed == true, Result = incompatible_collection
      ; A == none -> Result = missing
      ; observed_type(A,T), Result = contextual ) ).

% Validate every child first. Repeated contributions to a complete target
% have identical obligations. Keep dictionary entries paired for check/4.
obligations(vec(Ts),vec(Unique)) :- sort(Ts,Unique).
obligations(dict(Ks,Vs),dict(Keys,Values)) :-
    pairs_keys_values(Entries,Ks,Vs), sort(Entries,Unique), pairs_keys_values(Unique,Keys,Values).

% A fabricated result is not evidence that the children conflict.
synthesis(accepted,_,_,_,synthesized).
synthesis(unmodeled,_,_,_,unsupported).
synthesis(rejected,Rules,Expr,true,incompatible_collection) :-
    \+ derive(Rules,synth([],Expr,_,row([],[])),_).

invalid(Path,Id,Detail) :-
    throw(error(invalid_certificate(Path,Id,Detail),
        'Compare collection elements and expectations with Inference rules before relying on the result')).

check_dictionary(Rules,Index,Path,node(F,Id,Kind,Ids,E,A,Effects),Failed,Status) :-
    ( dictionary_context(Kind,E,Key,Value) ->
        ( Effects == [], columns(Ids,Keys,Values),
          maplist(element(Index,F,Key),Keys,Ks), maplist(element(Index,F,Value),Values,Vs) ->
            ( ( memberchk(none,Ks) ; memberchk(none,Vs) ) -> Status = unsupported
            ; checked(Rules,Index,dict(Ks,Vs),E,A,Failed,Result) -> Status = Result
            ; invalid(Path,Id,result(E,A,dict(Ks,Vs))) )
        ; invalid(Path,Id,children(Ids,E,Effects)) )
    ; Status = unsupported ).

dictionary_context(dict,none,none,none).
dictionary_context(_,adt(builtin,'Dict',[K,V]),K,V) :-
    observed_type(K,Key), type_term(Key), observed_type(V,Value), type_term(Value).

columns([],[],[]).
columns([K,V|Ids],[K|Ks],[V|Vs]) :- columns(Ids,Ks,Vs).
