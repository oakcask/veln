:- module(constructor_certificates, [constructor_node/5,inferred_declaration/4,payload_contribution/4,check_constructor/7,check_inferred_constructor/7,check_projected_some/6,check_selected_nullary/6,selected_fixed_nullary/4,selected_payload_types/8]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('source-payloads.pl',[runtime_payload_descriptor/5]).

% Declaration selection is not inferred from the written qualifier or the
% observed singleton. A complete matching context supplies its arguments.
constructor_node(I,node(F,N,call,[C|Args],E,_,_),Base,V,Args) :-
    \+ trie_lookup(I,decision(N),_), trie_lookup(I,node(C),value(F,name(_),_,_)),
    trie_lookup(I,selected_constructor(N),Selected),
    observed_type(E,Expected), variant_base(Expected,Base), type_term(Base),
    selected_base(Selected,Base,V).

selected_base(selected(builtin,Name,V),adt(builtin,Name,_),V).
selected_base(selected(resolved(Id),_,V),adt(owner(resolved,Id),Id,_),V).

% The caller derives Expected from an independent enclosing context. Do not
% use the constructor's observed hint, payload or singleton to project it.
selected_payload_types(Rules,I,F,N,C,Expected,Arity,Types) :-
    \+ trie_lookup(I,decision(N),_), trie_lookup(I,node(C),value(F,name(_),_,_)),
    trie_lookup(I,selected_constructor(N),Selection),
    variant_base(Expected,Base), selected_base(Selection,Base,V),
    environment(I,N,Base,V,Env), length(Types,Arity),
    once(derive(Rules,synth(Env,construct(V,Types),_,row([],[])),_)).

% An exact selection supplies its own payload, not a variant universe or
% variance. A declaration at the selected identity takes precedence.
selected_fixed_descriptor(I,N,Base,V,D) :-
    trie_lookup(I,selected_constructor(N),selected(resolved(Id),_,V)),
    Base = adt(owner(resolved,Id),Id,[]),
    Self = rigid(ref(owner(resolved,Id),'$self'),'$self'),
    ( trie_lookup(I,runtime_constructor(N),Wire), maplist(observed_type,Wire,Payloads)
    ; \+ trie_lookup(I,payloads(Id,V),_),
      trie_lookup(I,selected_constructor_alias(N),Terminal), Terminal \== Id,
      trie_lookup(I,payloads(Terminal,V),descriptor(Terminal,V,_,[],Declared)),
      alias_payloads(I,N,Declared,Payloads) ),
    D = descriptor(Id,V,Self,[],Payloads).

% Copying a terminal descriptor is sufficient only for scalar payloads.
% Take the other types from the selected exposure, not from the expression.
alias_payloads(_,_,Declared,Declared) :- maplist(modeled_scalar,Declared), !.
alias_payloads(I,N,Declared,Payloads) :-
    trie_lookup(I,exposed_constructor_payloads(N),Raw),
    same_length(Declared,Raw), maplist(observed_type,Raw,Payloads).

modeled_scalar(T) :- modeled_feature(literal(T)).

environment(I,N,B,V,source(B,D)) :-
    selected_fixed_descriptor(I,N,B,V,D), !,
    modeled_feature(source_payloads(B,D)).
environment(_,_,B,_,base(B)) :- B = adt(builtin,_,_).
environment(I,N,B,V,source(B,D)) :-
    B = adt(owner(resolved,Id),Id,Args),
    trie_lookup(I,selected_constructor(N),selected(resolved(Id),_,V)),
    \+ trie_lookup(I,payloads(Id,V),_),
    trie_lookup(I,runtime_constructor_template(N),template(Arity,Fields)),
    length(Args,Arity),
    runtime_payload_descriptor(Id,V,Arity,Fields,D),
    modeled_feature(source_payloads(B,D)), !.
environment(Index,_,B,V,source(B,D)) :-
    B = adt(owner(resolved,Id),Id,_), trie_lookup(Index,payloads(Id,V),D),
    modeled_feature(source_payloads(B,D)).

check_constructor(Rules,Index,Path,node(F,Id,_,_,_,A,Effects),ctor(Base,V,Args),Failed,Status) :-
    ( environment(Index,Id,Base,V,Env), derive(Rules,synth(Env,construct(V,Ts),T,row([],[])),_),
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

% Selection precedes synthesis. The declaration fixes the arity; a complete
% matching context may fix type parameters but never selects the owner here.
check_selected_nullary(Rules,I,Path,node(_,N,name(_),[],E,A,Effects),Failed,Status) :-
    ( trie_lookup(I,selected_constructor(N),Selection),
      ( selected_fixed_descriptor(I,N,B,V,D) -> Env = source(B,D)
      ; nullary_environment(I,Selection,E,Env,V) ),
      once(derive(Rules,synth(Env,construct(V,[]),Result,row([],[])),_)) ->
        ( observed_type(A,Result), Effects == [] ->
            ( E == none -> Status = synthesized ; Status = contextual )
        ; A == none, Failed == true -> Status = missing
        ; invalid(Path,N,nullary_constructor(Selection,Result,A,Effects)) )
    ; Status = unsupported ).

% For an enclosing proof, require the source declaration alone to fix the
% constructor's type. The occurrence's hint and synthesized type are not inputs.
selected_fixed_nullary(Rules,I,N,Result) :-
    trie_lookup(I,selected_constructor(N),Selection),
    nullary_environment(I,Selection,none,Env,V),
    once(derive(Rules,synth(Env,construct(V,[]),Result,row([],[])),_)).

nullary_environment(_,selected(builtin,Name,V),E,base(Base),V) :-
    observed_type(E,Expected), variant_base(Expected,Base),
    Base = adt(builtin,Name,_), type_term(Base).
nullary_environment(I,selected(resolved(Id),_,V),E,source(Base,D),V) :-
    trie_lookup(I,payloads(Id,V),D), D = descriptor(Id,V,_,Bs,[]),
    ( Bs == [] -> Base = adt(owner(resolved,Id),Id,[])
    ; observed_type(E,Expected), variant_base(Expected,Base),
      Base = adt(owner(resolved,Id),Id,_), type_term(Base) ),
    modeled_feature(source_payloads(Base,D)).

% A complete projected context supplies the retained type argument when the
% payload fits. Never use a rolled-back or recovered singleton.
check_projected_some(Rules,I,Path,node(F,N,call,[C|Args],E,A,Effects),Committed,Status) :-
    ( Committed == true, Args = [Arg],
      observed_type(E,Base), Base = adt(builtin,'Option',[Expected]),
      trie_lookup(I,node(C),value(F,name(_),_,_)),
      argument(I,F,Arg,Hint,T), T \== none,
      scoped_comparable(I,T,Expected),
      once(derive_scoped(Rules,I,projected_some(Base,T,Result),_)) ->
        ( context(Expected,Hint), observed_type(A,Result), Effects == [] -> Status = contextual
        ; invalid(Path,N,projected_some(Result,Hint,A,Effects)) )
    ; Status = unsupported ).

% A nongeneric source declaration fixes its base and payload types without
% a result expectation. The resolved descriptor, not the call path or its
% synthesized singleton, identifies the constructor.
check_inferred_constructor(Rules,I,Path,Node,Failed,selected_variant(V),Status) :-
    Node = node(F,N,call,[C|Args],none,_,_),
    trie_lookup(I,node(C),value(F,name(_),_,_)),
    selected_fixed_descriptor(I,N,Base,V,_), !,
    check_constructor(Rules,I,Path,Node,ctor(Base,V,Args),Failed,Status).
check_inferred_constructor(Rules,I,Path,Node,Failed,selected_variant(V),Status) :-
    Node = node(F,N,call,[C|Args],none,_,_),
    trie_lookup(I,selected_constructor(N),selected(resolved(Id),_,V)),
    trie_lookup(I,node(C),value(F,name(_),_,_)),
    trie_lookup(I,payloads(Id,V),descriptor(Id,V,_,[],_)), !,
    check_constructor(Rules,I,Path,Node,ctor(adt(owner(resolved,Id),Id,[]),V,Args),Failed,Status).
% No expected type or observed result supplies a parameter. A source variant
% in this fragment uses each declaration parameter once as an entire payload.
% Multiple bounds, partial hints and nested templates are separate judgements.
check_inferred_constructor(Rules,I,Path,node(F,N,call,[C|Args],none,A,Effects),Failed,Role,Status) :-
    ( trie_lookup(I,selected_constructor(N),Selected),
      inferred_declaration(I,Selected,Declaration,Role),
      trie_lookup(I,node(C),value(F,name(_),_,_)),
      maplist(inferred_operand(I,F,Failed),Args,Inputs),
      maplist(payload_contribution(I,Rules),Inputs,Ts),
      once(derive(Rules,inferred_constructor(Declaration,Ts,T),_)) ->
        ( observed_type(A,T), Effects == [] -> Status = contextual
        ; A == none, Failed == true -> Status = missing
        ; invalid(Path,N,inferred_constructor(Declaration,Ts,T,A,Effects)) )
    ; Status = unsupported ).

% A singleton expression stays a singleton. As a generic contribution, its
% refinement exhausts a one-variant declaration and the join uses the base.
payload_contribution(I,Rules,Type,T) :-
    ( Type = singleton(Base,V), Base = adt(owner(resolved,Id),Id,Args),
      trie_lookup(I,source_adt(Id),universe(Arity,[V])), length(Args,Arity) ->
        once(derive(Rules,source_join(Base,[V],[[yes]],T),_))
    ; T = Type ).

inferred_declaration(_,selected(builtin,'Option','Some'),builtin('Some'),variant('Option','Some')).
inferred_declaration(I,selected(resolved(Id),_,V),source(Id,V,Bs,Ps),selected_variant(V)) :-
    trie_lookup(I,payloads(Id,V),descriptor(Id,V,_,Bs,Ps)),
    modeled_feature(inferred_declaration(source(Id,V,Bs,Ps))).

inferred_operand(I,F,Failed,N,T) :-
    trie_lookup(I,node(N),value(F,K,none,Actual)),
    ( Failed == false ; modeled_feature(literal(K)) ; K = local(_,_), modeled_feature(literal(Actual)) ),
    observed_type(Actual,T), type_term(T).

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
% A head may narrow the context of the tail, but not the retained result.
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
