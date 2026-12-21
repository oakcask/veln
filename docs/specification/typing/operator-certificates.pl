:- module(operator_certificates,[check_operator/6, check_divisor_observations/4, divisor_site/7, direct_divisor_refusal/5, static_value_refusal/5]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('divisor-type-evidence.pl').

% Only explicit peer witnesses supply context to an omitted call. The
% ordinary operator judgement still works from completed operand types.
check_operator(Rules,I,Path,node(F,N,Op,Ids,Expected,Actual,_),Failed,Status) :-
    ( Op = binary(Divisor), Ids = [_,Right], modeled_feature(divisor(Divisor,dynamic)),
      divisor_site(Rules,I,Path,F,Divisor,Right,Gate), Gate \== admitted ->
        operator_status(Gate,Path,N,Op,[],Failed,none,Actual,Status)
    ; contextual_operand_refusal(Rules,I,F,Op,Ids,Call,Callee,Arg,Context,Decision) ->
        ( Failed == true, Decision == decision(true,false,[evidence(Arg,rejected)],[]),
          trie_lookup(I,node(Call),value(F,call,Context,none)),
          \+ trie_lookup(I,instance(Callee),_) -> Status = refused
        ; mismatch(Path,N,contextual_operand_refusal(Call,Arg,Context,Decision)) )
    ; maplist(operand(I,F),Ids,Operands), hint(Expected,Hint),
      modeled_feature(operator(Op,Operands,Hint)) ->
        ( once(derive_scoped(Rules,I,operator(Op,Operands,Hint,Result),_)) ->
            ( refused_operand(I,Ids) -> mismatch(Path,N,operator_refusal(Op,Operands))
            ; literal_gate(Rules,I,F,Path,Op,Ids,Gate),
              operator_status(Gate,Path,N,Op,Operands,Failed,Result,Actual,Status) )
        ; refused_operand(I,Ids) ->
            ( Failed == true -> Status = refused ; mismatch(Path,N,operator_refusal_in_checked_body(Op)) )
        ; Failed == false, strict_operand_operator(Rules,Op) ->
            mismatch(Path,N,operator_admission(Op,Operands))
        ; Status = unsupported )
    ; Status = unsupported ).

% The selection is an input. Its declaration must have one written bare
% binder both as the parameter and the result, with no explicit instance
% in the callee syntax. Neither the call's hint nor its result selects it.
contextual_operand_refusal(Rules,I,F,Op,[L,R],Call,Callee,Arg,Context,Decision) :-
    ( Call = L, Peer = R ; Call = R, Peer = L ),
    trie_lookup(I,unary(Call),invocation(Callee,Arg,Effects)),
    trie_lookup(I,node(Callee),value(F,name([_|_]),_,_)),
    \+ trie_lookup(I,local_target(Call),_),
    trie_lookup(I,decision(Call),decision(_,some(D),Arity,Admitted,Evidence)),
    trie_lookup(I,binders(D),binders([Name],none)),
    trie_lookup(I,signature(D),signature(_,[param(Key,_,false,Binder)],Binder,_)),
    Binder = rigid(_,Name),
    \+ trie_lookup(I,omitted_parameter(D,Key),true),
    \+ trie_lookup(I,inferred_result(D),true),
    fixed_numeric_argument(Rules,I,F,Arg,T),
    fixed_float_peer(Rules,I,F,Peer,8),
    once(derive(Rules,numeric_operand_refusal(Op,float,T,Context),_)),
    Decision = decision(Arity,Admitted,Evidence,Effects).

fixed_numeric_argument(Rules,I,F,Id,T) :-
    trie_lookup(I,node(Id),value(F,K,_,_)),
    ( K == int -> once(derive(Rules,synth([],literal(int),T,row([],[])),_))
    ; K == call, monomorphic_result(I,Id,[],int), T = int ).

% These witnesses establish a type shape, not that evaluation was admitted.
% A block's prefix and a conditional's condition cannot set the type of
% an independently fixed tail. Leave their own admission to other checks.
fixed_float_peer(Rules,I,F,Id,Fuel) :-
    Fuel > 0, Next is Fuel - 1,
    trie_lookup(I,node(Id),value(F,Kind,_,_)),
    fixed_float_shape(Kind,Rules,I,F,Id,Next).

fixed_float_shape(float,Rules,_,_,_,_) :-
    once(derive(Rules,synth([],literal(float),float,row([],[])),_)).
fixed_float_shape(call,_,I,_,Id,_) :- monomorphic_result(I,Id,_,float).
fixed_float_shape(prefix('Negate'),Rules,I,F,Id,Next) :-
    trie_lookup(I,negated_operand(Id),Child), fixed_float_peer(Rules,I,F,Child,Next),
    once(derive(Rules,operator(prefix('Negate'),[float],ordinary,float),_)).
fixed_float_shape(binary(Op),Rules,I,F,Id,Next) :-
    once(derive(Rules,operator_family(Op,arithmetic),_)),
    trie_lookup(I,numeric_shape_children(Id),[A,B]),
    fixed_float_peer(Rules,I,F,A,Next), fixed_float_peer(Rules,I,F,B,Next),
    once(derive(Rules,operator(binary(Op),[float,float],ordinary,float),_)).
fixed_float_shape(K,Rules,I,F,Id,Next) :-
    memberchk(K,[begin,branch]), trie_lookup(I,numeric_shape_children(Id),Lines), last(Lines,Tail),
    \+ trie_lookup(I,decompose(Tail),_), \+ trie_lookup(I,defer_line(Tail),true),
    fixed_float_peer(Rules,I,F,Tail,Next).
fixed_float_shape(if,Rules,I,F,Id,Next) :-
    trie_lookup(I,numeric_shape_children(Id),[_,Then,Else]),
    fixed_float_peer(Rules,I,F,Then,Next), fixed_float_peer(Rules,I,F,Else,Next).

monomorphic_result(I,N,Params,T) :-
    trie_lookup(I,decision(N),decision(_,some(D),_,_,_)),
    \+ trie_lookup(I,local_target(N),_), \+ trie_lookup(I,pipeline_rhs(N),true),
    \+ trie_lookup(I,binders(D),_), \+ trie_lookup(I,inferred_result(D),true),
    trie_lookup(I,signature(D),signature(_,Params,T,_)).

strict_operand_operator(_,prefix('Negate')).
strict_operand_operator(Rules,binary(Op)) :-
    member(Family,[arithmetic,ordering,equality]), once(derive(Rules,operator_family(Op,Family),_)).

% Value restrictions are checked separately from the result. A recovered
% Int at the operator node is not evidence of admission.
operator_status(refused,_,_,_,_,true,_,_,refused) :- !.
operator_status(refused,Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,operator_value_refusal_in_checked_body(Op)).
operator_status(gap,_,_,_,_,_,_,_,unsupported) :- !.
% This certifies the absence of a zero-divisor diagnostic, not the
% operator's result or any other error at the site.
operator_status(blocked,_,_,_,_,_,_,_,blocked) :- !.
operator_status(invalid(Value),Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,literal_operator_admission(Op,Value)).
operator_status(invalid(_),_,_,_,_,true,_,_,unsupported) :- !.
operator_status(admitted,Path,N,Op,Operands,_,Result,Actual,Status) :-
    ( Actual == none -> Status = missing
    ; Actual == Result -> Status = synthesized
    ; mismatch(Path,N,operator_result(Op,Operands,Result,Actual)) ).

% A diagnostic observation is independently falsifiable even if the
% operator has no result derivation. Visit the observation, not just the
% operator, so a fact attached to the wrong node cannot go unchecked.
check_divisor_observations(Rules,I,Path,Facts) :-
    forall(member(refused_divisor(Right,Observed),Facts),
           check_divisor_observation(Rules,I,Path,Right,Observed)).

check_divisor_observation(Rules,I,Path,Right,Observed) :-
    ( trie_lookup(I,divisor_parent(Right),parent(F,Op,_)),
      trie_lookup(I,node(Right),value(F,_,_,_)) -> true
    ; mismatch(Path,Right,divisor_not_right_operand(Observed)) ),
    ( Op == Observed -> true
    ; mismatch(Path,Right,divisor_operator_mismatch(Op,Observed)) ),
    ( trie_lookup(I,module_initializer(F),true) ->
        mismatch(Path,Right,divisor_refusal_in_module_initializer(Op))
    ; true ),
    divisor_site(Rules,I,Path,F,Op,Right,_),
    ( trie_lookup(I,body_failure(F),true) -> true
    ; mismatch(Path,Right,divisor_refusal_without_failed_body(Op,F)) ).

% A supported refusal needs both independent Int operands and a zero value.
% A compiler observation is an obligation to check, never a premise to prove.
divisor_site(Rules,I,Path,F,Op,Right,Gate) :-
    ( trie_lookup(I,module_initializer(F),true) -> Gate = admitted
    ; Ref = source_integer(F,Right), integer_evaluation(Rules,I,Path,Ref,Evaluation),
      ( trie_lookup(I,refused_divisor(Right),Observed) -> Observation = some(Observed)
      ; Observation = none ),
      ( Evaluation == missing -> Gate = gap
      ; once(derive_scoped(Rules,I,divisor_admission(Op,Ref),_)) ->
          ( Observation == none -> Gate = admitted
          ; mismatch(Path,Right,divisor_refusal(Op,Evaluation,Observation)) )
      ; once(derive_scoped(Rules,I,divisor_refusal(Op,Ref),_)),
        trie_lookup(I,divisor_parent(Right),parent(F,Op,Left)),
        divisor_operand_evidence(Rules,I,Path,F,Left,Right,Evidence),
        zero_gate(Evidence,Observation,Op,Path,Right,Gate) ) ).

zero_gate(int_operands,some(Op),Op,_,_,refused) :- !.
zero_gate(int_operands,none,Op,Path,Right,_) :- !,
    mismatch(Path,Right,missing_divisor_refusal(Op)).
zero_gate(blocked(_,_),none,_,_,_,blocked) :- !.
zero_gate(blocked(L,R),some(Observed),Op,Path,Right,_) :- !,
    mismatch(Path,Right,divisor_operand_evidence(Op,L,R,Observed)).
zero_gate(unknown,none,_,_,_,gap) :- !.
zero_gate(unknown,some(Op),Op,_,_,gap) :- !.
zero_gate(_,some(Observed),Op,Path,Right,_) :-
    mismatch(Path,Right,divisor_operator_mismatch(Op,Observed)).

% An argument witness must not rely on its diagnostic or recovered result.
direct_divisor_refusal(Rules,I,Path,F,N) :-
    \+ trie_lookup(I,module_initializer(F),true),
    trie_lookup(I,node(N),value(F,binary(Op),_,_)),
    modeled_feature(divisor(Op,dynamic)),
    trie_lookup(I,numeric_shape_children(N),[Left,Right]),
    Ref = source_integer(F,Right), integer_evaluation(Rules,I,Path,Ref,value(0)),
    once(derive_scoped(Rules,I,divisor_refusal(Op,Ref),_)),
    divisor_operand_evidence(Rules,I,Path,F,Left,Right,int_operands).

% The source index owns the cache. A node holds only a signed value or a
% status, never a subtree or a proof tree. Child results are scoped inputs to
% the same rules used by the ground fixtures, so each proof is one node deep.
integer_evaluation(Rules,I,Path,Ref,Evaluation) :-
    ( trie_lookup(I,integer_evaluation(Ref),Cached) ->
        ( Cached == checking ->
            Ref = source_integer(_,Id), mismatch(Path,Id,cyclic_integer_expression)
        ; Evaluation = Cached )
    ; trie_insert(I,integer_evaluation(Ref),checking),
      integer_node(Rules,I,Path,Ref,Found),
      trie_update(I,integer_evaluation(Ref),Found), Evaluation = Found ).

% Read shapes, child identities and tokens, not inferred types or refusal
% observations. Incomplete evidence is not proof of an unevaluable expression.
integer_node(Rules,I,Path,source_integer(F,Id),Evaluation) :-
    ( trie_lookup(I,node(Id),value(F,K,_,_)),
      integer_shape(I,F,Id,K,Expr,Children) ->
        maplist(integer_evaluation(Rules,I,Path),Children,Inputs),
        ( memberchk(missing,Inputs) -> Evaluation = missing
        ; once(derive_scoped(Rules,I,constant_int(Expr,N),_)) -> Evaluation = value(N)
        ; Evaluation = no_value )
    ; Evaluation = missing ).

integer_shape(_,_,_,missing,_,_) :- !, fail.
integer_shape(I,_,Id,int,integer(N),[]) :- !,
    trie_lookup(I,operator_integer_token(Id),N).
integer_shape(I,F,Id,prefix(Op),prefix(Op,Ref),[Ref]) :- integer_prefix(Op), !,
    trie_lookup(I,prefix_operand(Id),Child), Ref = source_integer(F,Child).
integer_shape(I,F,Id,binary(Op),binary(Op,L,R),[L,R]) :- integer_binary(Op), !,
    trie_lookup(I,numeric_shape_children(Id),[Left,Right]),
    L = source_integer(F,Left), R = source_integer(F,Right).
integer_shape(_,_,_,_,dynamic,[]).

literal_gate(Rules,I,F,Path,binary(Op),[_,Right],Gate) :-
    modeled_feature(literal_operator(Op)), !,
    literal_value(I,F,Right,Value),
    ( trie_lookup(I,refused_literal_operand(Right),Reason) ->
        ( Reason == shift_out_of_range, Value = integer(N),
          \+ derive(Rules,literal_operator_operand(Op,N),_) -> Gate = refused
        ; mismatch(Path,Right,literal_operator_refusal(Op,Value,Reason)) )
    ; Value == missing -> Gate = gap
    ; Value = integer(N), \+ derive(Rules,literal_operator_operand(Op,N),_) -> Gate = invalid(N)
    ; Gate = admitted ).
literal_gate(_,_,_,_,_,_,admitted).

% A prefix line may independently refuse a divisor or a literal shift.
static_value_refusal(Rules,I,Path,F,N) :- direct_divisor_refusal(Rules,I,Path,F,N).
static_value_refusal(Rules,I,_,F,N) :-
    trie_lookup(I,node(N),value(F,binary(Op),_,_)),
    modeled_feature(literal_operator(Op)),
    trie_lookup(I,numeric_shape_children(N),[Left,Right]),
    trie_lookup(I,node(Left),value(F,int,_,_)),
    literal_value(I,F,Right,integer(Value)),
    \+ once(derive(Rules,literal_operator_operand(Op,Value),_)).

literal_value(I,F,Id,Value) :-
    ( trie_lookup(I,negated_operand(Id),Child), trie_lookup(I,node(Child),value(F,int,_,_)) ->
        ( trie_lookup(I,operator_integer_token(Child),N) -> Signed is -N, Value = integer(Signed)
        ; Value = missing )
    ; trie_lookup(I,node(Id),value(F,int,_,_)) ->
        ( trie_lookup(I,operator_integer_token(Id),N) -> Value = integer(N) ; Value = missing )
    ; Value = computed ).

refused_operand(I,Ids) :- member(Id,Ids), trie_lookup(I,refused_operator_operand(Id),true).

mismatch(Path,N,Detail) :-
    throw(error(invalid_certificate(Path,N,Detail),
                'Compare the operand admission and result with the operator rules in types.md')).

operand(I,F,Id,T) :- trie_lookup(I,node(Id),value(F,_,_,Wire)), once(observed_type(Wire,T)).
hint(float,float) :- !.
hint(_,ordinary).
