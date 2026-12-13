:- module(constructor_certificates, [constructor_node/5,check_constructor/7]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% Facts do not name the constructor declaration separately. Require the
% builtin owner and exclude ordinary calls, even for a matching spelling.
constructor_node(Index,node(F,Id,K,Children,E,A,_),Base,V,Args) :-
    E = adt(builtin,N,_), modeled_feature(constructor(E)),
    ( A = singleton(adt(builtin,_,_),_) ; A = adt(builtin,_,_) ),
    ( K == call, Children = [C|Args], \+ trie_lookup(Index,decision(Id),_),
      trie_lookup(Index,node(C),value(F,name(Path),_,_))
    ; K = name(Path), Children = [], Args = [] ),
    ( Path = [V] ; Path = [N,V] ), memberchk(V,['Some','None','Nil','Cons','Ok','Err']),
    observed_type(E,Base), type_term(Base).

check_constructor(Rules,Index,Path,node(F,Id,_,_,_,A,Effects),ctor(Base,V,Args),Failed,Status) :-
    ( derive(Rules,synth(base(Base),construct(V,Ts),T,row([],[])),_),
      same_length(Ts,Args), maplist(argument(Index,F),Args,Hints,Actuals) ->
        ( memberchk(none,Actuals) -> Status = unsupported
        ; outcome(Rules,check(base(Base),construct(V,Actuals),Base,row([],[])),Decision),
          ( Decision == unmodeled -> Status = unsupported
          ; Decision == rejected ->
              ( Failed == true -> Status = incompatible_payload
              ; invalid(Path,Id,payloads(V,Ts,Actuals)) )
          ; Effects == [], retained(Rules,T,Ts,Actuals,Hints,A) -> Status = contextual
          ; invalid(Path,Id,constructor(T,Hints,A)) ) )
    ; Status = unsupported ).

retained(_,T,Ts,_,Hints,A) :- observed_type(A,T), maplist(context,Ts,Hints).
% A head can determine a more specific context for the remaining list.
retained(Rules,singleton(Base,'Cons'),[Expected,_],[Head,Tail],[H,K],A) :-
    context(Expected,H), observed_type(K,adt(builtin,'List',[Head])),
    observed_type(A,Result),
    derive(Rules,synth(list_tail(Base),construct('Cons',[Head,Tail]),Result,row([],[])),_).

context(_,none).
context(T,Hint) :- observed_type(Hint,T).

argument(Index,F,Id,Hint,A) :-
    trie_lookup(Index,node(Id),value(F,_,Hint,Actual)),
    ( observed_type(Actual,Type) -> A = Type ; A = none ).

invalid(Path,Id,Problem) :-
    throw(error(invalid_certificate(Path,Id,Problem),
          'Compare the constructor singleton and payload contexts with Inference rules before relying on the variant')).
