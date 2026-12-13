:- module(certificates, [check_certificates/2]).
:- use_module('typing-facts-v3.pl').
:- use_module('typing-model.pl').
:- use_module('direct-calls.pl').
:- use_module('type-terms.pl').
:- use_module(library(assoc)).

check_certificates(Rules, Stream) :-
    % Scalar literals and reads have a finite domain. The actual declaration
    % key is resolved before this lookup, so one representative key suffices.
    findall(Form-T, (leaf(Form,Env,E), modeled_feature(literal(T)),
                     outcome(Rules,synth(Env,E,T,row([],[])),accepted)), Synthesis),
    findall(Form-T-Result, (leaf(Form,Env,E), modeled_feature(literal(T)),
                            outcome(Rules,check(Env,E,T,row([],[])),Result)), Checks),
    empty_assoc(Counts),
    fold_corpus(Stream, check_source(Rules,model(Synthesis,Checks)), Counts, Final, Totals),
    report(Totals,Final).

leaf(literal(K),[],literal(K)) :- modeled_feature(literal(K)).
leaf(local(T),bound(key,T),local(key)) :- modeled_feature(local(T)).

check_source(Rules,Model,source(Path,Facts),Counts,Final) :-
    setup_call_cleanup(trie_new(Index),
        ( index_calls(Index,Path,Facts),
          foldl(step(Path,Rules,Index,Model),Facts,state(none,none,Counts),state(_,Pending,Final)),
          ( Pending == none -> true
          ; Pending = root(_,_,Id), mismatch(Path,Id,missing_root_node) ) ),
        trie_destroy(Index)).

% A root immediately precedes its node. Add a let key only after checking
% its initializer. Reset the declaration index at every signature.
step(Path, Rules, Index, Model, Fact, state(Sig,Pending,C), state(S,R,Updated)) :-
    ( Pending = root(F,_,Id), Fact \= node(F,Id,_,_,_,_,_) ->
        mismatch(Path,Id,missing_root_node)
    ; Fact = signature(F,_,Params,Return,_,Failed) ->
        empty_assoc(Empty), foldl(parameter(Path),Params,Empty,Bindings),
        S = body(F,Return,Failed,Bindings), R = none, Updated = C
    ; Fact = root(F,_,Id) ->
        ( Sig = body(F,_,_,_) -> true ; mismatch(Path,Id,missing_signature) ),
        S = Sig, R = Fact, Updated = C
    ; Fact = node(_,Id,Kind,_,_,_,_) ->
        R = none,
        ( Kind == call -> check_call(Rules,Index,Path,Fact,Status)
        ; classify(Model,Path,Id,Fact,Sig,Pending,Status) ),
        extend(Path,Pending,Fact,Sig,S),
        functor(Kind,Form,_), count(Status,Form,C,Updated)
    ; S = Sig, R = none, Updated = C ).

parameter(Path,param(Key,Name,Rest,T),Before,After) :-
    ( Rest == false -> Value = T ; Value = variadic ),
    declare(Path,Key,Name,Value,Before,After).

declare(Path,Key,Name,T,Before,After) :-
    ( get_assoc(Key,Before,_) -> mismatch(Path,Key,duplicate_declaration)
    ; put_assoc(Key,Before,binding(Name,T),After) ).

extend(Path,Root,node(_,_,_,_,Expected,Actual,_),Sig,Next) :-
    ( Root = root(F,let(binding(Key,Name),Annotation),_), Sig = body(F,T,Failed,Before) ->
        ( Annotation == none -> Value = Actual ; Value = Expected ),
        declare(Path,Key,Name,Value,Before,After), Next = body(F,T,Failed,After)
    ; Next = Sig ).

resolve(_,_,_,K,_,literal(K)) :- modeled_feature(literal(K)).
resolve(Path,Id,F,local(Key,Name),body(F,_,_,Bindings),local(T)) :-
    ( get_assoc(Key,Bindings,binding(Declared,T)) ->
        ( Name == Declared -> true ; mismatch(Path,Id,wrong_name(Key,Name,Declared)) )
    ; T = absent ).

classify(model(Synthesis,Checks),Path,Id,node(F,Id,K,Children,Expected,Actual,Effects),Sig,Root,Status) :-
    ( resolve(Path,Id,F,K,Sig,Form) ->
        ( Form == local(absent) -> Status = no_declaration
        ; Form == local(none) -> Status = no_binding_type
        ; \+ modeled_feature(Form) -> Status = unsupported
        ; ( Children \== [] ; Effects \== [] ) -> mismatch(Path,Id,invalid_leaf(K,Children,Effects))
        ; Actual == none -> Status = missing
        ; \+ memberchk(Form-Actual,Synthesis) -> mismatch(Path,Id,synthesis(K,Actual))
        ; Root = root(F,RootKind,Id), Sig = body(F,Return,Failed,_),
          obligation(RootKind,Return,Expected,Target) ->
            memberchk(Form-Target-Result,Checks),
            ( Result == accepted -> Status = compatible
            ; Result == rejected, Failed == true -> Status = incompatible
            ; mismatch(Path,Id,root(K,Target,Result,failed(Failed))) )
        ; Status = synthesized )
    ; Status = unsupported ).

% A root can also be a discarded expression or part of a deferred body.
% Only use a result expectation that agrees with the enclosing signature.
obligation(expr,T,T,T) :- modeled_feature(literal(T)).
obligation(let(binding(_,_),some(_)),_,T,T) :- modeled_feature(literal(T)).

mismatch(Path,Id,Failure) :-
    throw(error(invalid_certificate(Path,Id,Failure),
        'Compare this node with Inference rules in types.md; correct the model or the compiler observation before relying on its type')).

count(Status,Kind,C,Updated) :-
    ( get_assoc(Status-Kind,C,N) -> M is N+1 ; M = 1 ),
    put_assoc(Status-Kind,C,M,Updated).

total(Pairs,Status,N) :- findall(V,member((Status-_)-V,Pairs),Vs), sum_list(Vs,N).

report(totals(Cases,Sources,Nodes),Counts) :-
    assoc_to_list(Counts,Pairs),
    maplist(total(Pairs),[synthesized,compatible,incompatible,missing,unsupported,
                          no_declaration,no_binding_type,admitted,refused], [S,A,R,M,U,D,B,Y,N]),
    Checked is S+A+R+Y+N, Percent is 100*Checked/Nodes,
    format('### Local typing certificates~n~n~d cases, ~d sources; ~d/~d expressions checked (~2f%).~n~n',
           [Cases,Sources,Checked,Nodes,Percent]),
    format('Synthesis only: ~d; compatible roots: ~d; incompatible roots in failed bodies: ~d.~n~n',[S,A,R]),
    format('Scalar direct calls: ~d admitted, ~d refused.~n~n',[Y,N]),
    format('Unmodeled: ~d unsupported, ~d without a synthesized type, ~d without a declaration, ~d without a binding type.~n~n',[U,M,D,B]),
    forall(member((Status-Kind)-Count,Pairs),format('- ~w ~w: ~d~n',[Status,Kind,Count])),
    ( Checked+M+U+D+B =:= Nodes, A > 0, R > 0 -> true
    ; throw(error(incomplete_certificates,
        'Check corpus counts and retain both compatible and incompatible roots to exercise both outcomes')) ).
