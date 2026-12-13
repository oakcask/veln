:- module(constructor_certificates, [constructor_node/5,check_constructor/7]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% The context must identify the declaration independently of the observed
% singleton. Never classify an ordinary invocation or reference by spelling.
constructor_node(Index,node(F,Id,K,Children,E,A,_),Base,V,Args) :-
    E = adt(_,_,_),
    ( K == call, Children = [C|Args], \+ trie_lookup(Index,decision(Id),_),
      trie_lookup(Index,node(C),value(F,name(Path),_,_))
    ; K = name(Path), Children = [], Args = [], \+ trie_lookup(Index,reference(Id),_) ),
    observed_type(E,Base), type_term(Base),
    constructor_path(Index,Base,Path,A,V).

constructor_path(_,B,Path,A,V) :-
    B = adt(builtin,N,_), modeled_feature(constructor(B)),
    ( A = singleton(adt(builtin,_,_),_) ; A = adt(builtin,_,_) ),
    ( Path = [V] ; Path = [N,V] ), memberchk(V,['Some','None','Nil','Cons','Ok','Err']).
constructor_path(I,B,Path,_,V) :-
    B = adt(owner(resolved,Id),Id,_), ( Path = [V] ; Path = [Id,V] ),
    trie_lookup(I,payloads(Id,V),_).

environment(_,B,_,base(B)) :- B = adt(builtin,_,_).
environment(Index,B,V,source(B,D)) :-
    B = adt(owner(resolved,Id),Id,_), trie_lookup(Index,payloads(Id,V),D),
    modeled_feature(source_payloads(B,D)).

check_constructor(Rules,Index,Path,node(F,Id,_,_,_,A,Effects),ctor(Base,V,Args),Failed,Status) :-
    ( environment(Index,Base,V,Env), derive(Rules,synth(Env,construct(V,Ts),T,row([],[])),_),
      same_length(Ts,Args), maplist(argument(Index,F),Args,Hints,Actuals),
      fixed_context(Env,Hints) ->
        ( memberchk(none,Actuals) -> Status = unsupported
        ; \+ comparable_payloads(Index,Env,Actuals,Ts) -> Status = unsupported
        ; once(derive_scoped(Rules,Index,check(Env,construct(V,Actuals),Base,row([],[])),_)) ->
            ( Effects == [], retained(Rules,T,Ts,Actuals,Hints,A) -> Status = contextual
            ; invalid(Path,Id,constructor(T,Hints,A)) )
        ; Failed == true -> Status = incompatible_payload
        ; invalid(Path,Id,payloads(V,Ts,Actuals)) )
    ; Status = unsupported ).

% A nullary source declaration fixes its payload types. For a generic
% constructor the contextual base might be only a sibling hint; comparing
% widened payloads alone cannot establish the selected type arguments.
comparable_payloads(Index,source(adt(_,_,[]),_),Actual,Expected) :- !,
    maplist(scoped_comparable(Index),Actual,Expected).
comparable_payloads(_,_,Actual,Expected) :- modeled_feature(payloads(Actual,Expected)).

% Sibling hints can fill unknown arguments without fixing the whole
% instance. A complete payload may then be inferred without a hint.
fixed_context(base(_),_).
fixed_context(source(adt(_,_,Args),_),Hints) :-
    ( Args == [] -> true ; \+ memberchk(none,Hints) ).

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
