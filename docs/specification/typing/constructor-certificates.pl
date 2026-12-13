:- module(constructor_certificates, [constructor_node/5,check_constructor/6]).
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

check_constructor(Rules,Index,Path,node(F,Id,_,_,_,A,Effects),ctor(Base,V,Args),Status) :-
    ( derive(Rules,synth(base(Base),construct(V,Ts),T,row([],[])),_),
      same_length(Ts,Args), maplist(argument(Index,F),Args,Hints,Actuals) ->
        ( \+ maplist(exact_payload,Ts,Actuals) -> Status = unsupported
        ; Effects == [], observed_type(A,T), maplist(context,Ts,Hints) -> Status = contextual
        ; invalid(Path,Id,constructor(T,Hints,A)) )
    ; Status = unsupported ).

% A List tail can retain its exact Nil or Cons variant.
exact_payload(T,T).
exact_payload(adt(builtin,'List',Ts),singleton(adt(builtin,'List',Ts),V)) :-
    memberchk(V,['Nil','Cons']).

context(_,none).
context(T,Hint) :- observed_type(Hint,T).

argument(Index,F,Id,Hint,A) :-
    trie_lookup(Index,node(Id),value(F,_,Hint,Actual)),
    ( observed_type(Actual,Type) -> A = Type ; A = none ).

invalid(Path,Id,Problem) :-
    throw(error(invalid_certificate(Path,Id,Problem),
          'Compare the constructor singleton and payload contexts with Inference rules before relying on the variant')).
