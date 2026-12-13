:- module(conditional_certificates, [check_conditional/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_conditional(Rules,Index,Path,node(F,Id,if,Ids,E,A,Effects),Failed,Status) :-
    ( A == none -> Status = missing
    ; Ids = [_,_|_], Effects == [], length(Ids,N),
      ( 0 is N mod 2 -> Context = unit ; Context = E ),
      alternatives(Ids,Index,F,Context,Cs,Ts,B) ->
        Expr = conditional(Cs,Ts,B),
        ( result(Rules,Expr,E,A,Failed,Result) -> Status = Result
        ; invalid(Path,Id,result(Expr,E,A)) )
    ; invalid(Path,Id,branches(Ids,E,Effects)) ).

check_conditional(Rules,Index,Path,node(F,Id,match,Ids,E,A,Effects),Failed,Status) :-
    ( A == none -> Status = missing
    ; Ids = [Scrutinee,First|Rest], Effects == [],
      trie_lookup(Index,node(Scrutinee),value(F,_,_,_)),
      maplist(arm(Index,F,E),[First|Rest],Types) ->
        ( result(Rules,arms(Types),E,A,Failed,Result) -> Status = Result
        ; invalid(Path,Id,result(arms(Types),E,A)) )
    ; invalid(Path,Id,arms(Ids,E,Effects)) ).

arm(Index,F,E,Id,T) :-
    trie_lookup(Index,node(Id),value(F,_,Expected,Actual)),
    ( E == none -> true ; E == Expected ), observed(Actual,T).

alternatives([],_,_,_,[],[],unit).
alternatives([Last],Index,F,E,[],[],B) :- branch(Index,F,E,Last,B).
alternatives([C,T|Rest],Index,F,E,[Cond|Cs],[Type|Ts],B) :-
    trie_lookup(Index,node(C),value(F,_,bool,Actual)),
    observed(Actual,Cond), branch(Index,F,E,T,Type),
    alternatives(Rest,Index,F,E,Cs,Ts,B).

branch(Index,F,E,Id,T) :-
    trie_lookup(Index,node(Id),value(F,branch,Expected,Actual)),
    ( E == none -> true ; E == Expected ), observed(Actual,T).
observed(A,T) :- ( observed_type(A,Type), type_term(Type) -> T = Type ; T = none ).

result(Rules,Expr,E,A,Failed,Status) :-
    contributions(Expr,Inputs,Feature),
    ( memberchk(none,Inputs) -> Status = unsupported
    ; E == none ->
        ( modeled_feature(Feature) ->
            ( derive(Rules,synth([],Expr,T,row([],[])),_) -> require_result(T,A,synthesized,Status)
            ; Failed == true, Status = incompatible_conditional )
        ; Status = unsupported )
    ; observed(E,T), T \== none ->
        contextual_goal(Expr,Goal),
        outcome(Rules,check([],Goal,T,row([],[])),Decision),
        ( Decision == accepted -> require_result(T,A,contextual,Status)
        ; Decision == rejected -> Failed == true, Status = incompatible_conditional
        ; Status = unsupported )
    ; Status = unsupported ).

% All arm contexts were checked individually. Assignment to a known target
% is independent of multiplicity and order; inference still sees every arm.
contextual_goal(arms(Ts),arms(Unique)) :- sort(Ts,Unique).
contextual_goal(conditional(Cs,Ts,B),conditional(Cs,Ts,B)).

contributions(conditional(Cs,Ts,B),Inputs,conditional(Cs,[B|Ts])) :- append(Cs,[B|Ts],Inputs).
contributions(arms(Ts),Ts,elements(Ts)).

require_result(T,A,Kind,Status) :-
    ( A == none -> Status = missing ; observed_type(A,T), Status = Kind ).

invalid(Path,Id,Detail) :-
    throw(error(invalid_certificate(Path,Id,Detail),
        'Compare every condition and branch result with Inference rules before relying on this conditional')).
