:- module(direct_calls, [index_calls/3, check_call/5]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').

% A local callable can shadow a same-named function. Use the selected
% declaration identity, never a lookup by spelling.
index_calls(Index,Path,Facts) :- maplist(index(Index,Path),Facts).

index(Index,Path,Fact) :-
    ( Fact = signature(Id,Name,Params,T,Effects,_) ->
        store(Index,Path,signature(Id),signature(Name,Params,T,Effects))
    ; Fact = node(F,Id,K,_,E,A,_) -> store(Index,Path,node(Id),value(F,K,E,A))
    ; Fact = decision(Id,Name,Declaration,Arity,Admitted,Args) ->
        store(Index,Path,decision(Id),decision(Name,Declaration,Arity,Admitted,Args))
    ; Fact = instance(Id,_,_,_) -> store(Index,Path,instance(Id),true)
    ; true ).

store(Index,Path,Key,Value) :-
    ( trie_lookup(Index,Key,_) -> invalid(Path,Key,duplicate_fact)
    ; trie_insert(Index,Key,Value) ).

check_call(Rules,Index,Path,node(F,Id,call,Children,_,Actual,Effects),Status) :-
    ( trie_lookup(Index,decision(Id),decision(Name,some(Key),Arity,Admitted,Evidence)),
      trie_lookup(Index,signature(Key),signature(Name,Params,Return,[])),
      modeled_feature(literal(Return)), parameters(Params,Types),
      Children = [Callee|Ids],
      trie_lookup(Index,node(Callee),value(F,name([Name]),_,_)),
      \+ trie_lookup(Index,instance(Callee),_) ->
        ( matches_arity(Types,Ids) -> Count = true ; Count = false ),
        ( Count == Arity -> true ; invalid(Path,Id,arity(Count,Arity)) ),
        ( arguments(Index,F,Ids,Types,Evidence,Args) -> true
        ; invalid(Path,Id,arguments(Name,Ids,Types,Evidence)) ),
        ( Actual == none -> Status = missing
        ; Actual \== Return -> invalid(Path,Id,result(Return,Actual))
        ; Effects \== [] -> invalid(Path,Id,direct_effects(Effects))
        ; \+ modeled_feature(direct(Types,Return,Args)) -> Status = unsupported
        ; Goal = synth(direct(Key,Types,Return),call(Key,Args),Return,row([],[])),
          outcome(Rules,Goal,Decision),
          ( Decision == accepted, Admitted == true -> Status = admitted
          ; Decision == rejected, Admitted == false -> Status = refused
          ; invalid(Path,Id,admission(Goal,Decision,Admitted)) ) )
    ; Status = unsupported ).

% A misplaced or duplicate variadic marker is outside this comparison.
parameters([],[]).
parameters([param(_,_,true,T)],[rest(T)]) :- modeled_feature(literal(T)).
parameters([param(_,_,false,T)|Ps],[T|Ts]) :-
    modeled_feature(literal(T)), parameters(Ps,Ts).

matches_arity([],[]).
matches_arity([rest(_)],_).
matches_arity([_|Ps],[_|Ids]) :- matches_arity(Ps,Ids).

% Only an excess argument of a fixed-arity call lacks a parameter context.
% A final variadic parameter supplies the same context at every position.
arguments(_,_,[],_,[],[]).
arguments(Index,F,[Id|Ids],[P|Ps],[evidence(Id,S)|Evidence],[arg(A,S)|Args]) :-
    ( P = rest(T) -> Types = [P] ; T = P, Types = Ps ),
    trie_lookup(Index,node(Id),value(F,_,T,A)),
    arguments(Index,F,Ids,Types,Evidence,Args).
arguments(Index,F,[Id|Ids],[],[],[arg(A,extra)|Args]) :-
    trie_lookup(Index,node(Id),value(F,_,none,A)),
    arguments(Index,F,Ids,[],[],Args).

invalid(Path,Id,Reason) :-
    throw(error(invalid_certificate(Path,Id,Reason),
        'Compare this call and its ordered arguments with Inference rules in types.md; correct the model or compiler observation before trusting admission')).
