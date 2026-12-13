:- module(certificates, [check_certificates/2]).
:- use_module('typing-facts-v1.pl').
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module(library(assoc)).

check_certificates(Rules, Stream) :-
    % The closed literal domain is much smaller than the corpus. Derive each
    % possible judgement once, independently of the compiler observations.
    findall(K-T, (modeled_feature(literal(K)), modeled_feature(literal(T)),
                  outcome(Rules,synth([],literal(K),T,row([],[])),accepted)), Synthesis),
    findall(K-T-Result, (modeled_feature(literal(K)), modeled_feature(literal(T)),
                         outcome(Rules,check([],literal(K),T,row([],[])),Result)), Checks),
    empty_assoc(Counts),
    fold_corpus(Stream, step(literals(Synthesis,Checks)), state(none,none,none,Counts), state(_,_,_,Final), Totals),
    report(Totals,Final).

% Version 1 emits a root immediately before its node. A child cannot inherit
% the root's obligation, nor can an initializer inherit an earlier signature.
step(Model, Fact, state(Path,Sig,Pending,C), state(P,S,R,Updated)) :-
    ( Pending = root(F,_,Id), Fact \= node(F,Id,_,_,_,_,_) ->
        mismatch(Path,Id,missing_root_node)
    ; Fact = source(P,_) -> S = none, R = none, Updated = C
    ; Fact = signature(F,_,_,Return,_,Failed) ->
        P = Path, S = body(F,Return,Failed), R = none, Updated = C
    ; Fact = root(F,_,Id) ->
        ( Sig = body(F,_,_) -> true ; mismatch(Path,Id,missing_signature) ),
        P = Path, S = Sig, R = Fact, Updated = C
    ; Fact = node(_,Id,Kind,_,_,_,_) ->
        P = Path, S = Sig, R = none,
        classify(Model,Path,Id,Fact,Sig,Pending,Status),
        functor(Kind,Form,_), count(Status,Form,C,Updated)
    ; P = Path, S = Sig, R = none, Updated = C ).

classify(literals(Synthesis,Checks),Path,Id,node(F,Id,K,Children,Expected,Actual,Effects),Sig,Root,Status) :-
    ( modeled_feature(literal(K)) ->
        ( Children == [], Effects == [] -> true
        ; mismatch(Path,Id,invalid_literal(K,Children,Effects)) ),
        ( Actual == none -> Status = missing
        ; memberchk(K-Actual,Synthesis) ->
            ( Root = root(F,Form,Id), Sig = body(F,Return,Failed),
              obligation(Form,Return,Expected,Target) ->
                memberchk(K-Target-Result,Checks),
                ( Result == accepted -> Status = compatible
                ; Result == rejected, Failed == true -> Status = incompatible
                ; mismatch(Path,Id,root(K,Target,Result,failed(Failed))) )
            ; Status = synthesized )
        ; mismatch(Path,Id,synthesis(K,Actual)) )
    ; Status = unsupported ).

% A root can also be a discarded expression or part of a deferred body.
% Only use a result expectation that agrees with the enclosing signature.
obligation(expr,T,T,T) :- modeled_feature(literal(T)).
obligation(let(binding(_),some(_)),_,T,T) :- modeled_feature(literal(T)).

mismatch(Path,Id,Failure) :-
    throw(error(invalid_certificate(Path,Id,Failure),
        'Compare this node with Inference rules in types.md; correct the model or the compiler observation before relying on its type')).

count(Status,Kind,C,Updated) :-
    ( get_assoc(Status-Kind,C,N) -> M is N+1 ; M = 1 ),
    put_assoc(Status-Kind,C,M,Updated).

total(Pairs,Status,N) :- findall(V,member((Status-_)-V,Pairs),Vs), sum_list(Vs,N).

report(totals(Cases,Sources,Nodes),Counts) :-
    assoc_to_list(Counts,Pairs),
    maplist(total(Pairs),[synthesized,compatible,incompatible,missing,unsupported], [S,A,R,M,U]),
    Checked is S+A+R, Percent is 100*Checked/Nodes,
    format('### Local typing certificates~n~n~d cases, ~d sources; ~d/~d expressions checked (~2f%).~n~n',
           [Cases,Sources,Checked,Nodes,Percent]),
    format('Synthesis only: ~d; compatible roots: ~d; incompatible roots in failed bodies: ~d.~n~n',[S,A,R]),
    format('Unmodeled: ~d unsupported, ~d without a synthesized type.~n~n',[U,M]),
    forall(member((Status-Kind)-Count,Pairs),format('- ~w ~w: ~d~n',[Status,Kind,Count])),
    ( Checked+M+U =:= Nodes, A > 0, R > 0 -> true
    ; throw(error(incomplete_certificates,
        'Check corpus counts and retain both compatible and incompatible roots to exercise both outcomes')) ).
