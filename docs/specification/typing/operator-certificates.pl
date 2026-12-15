:- module(operator_certificates,[check_operator/6, static_literal_refusal/4]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% Only explicit peer witnesses supply context to an omitted call. The
% ordinary operator judgement still works from completed operand types.
check_operator(Rules,I,Path,node(F,N,Op,Ids,Expected,Actual,_),Failed,Status) :-
    ( contextual_operand_refusal(Rules,I,F,Op,Ids,Call,Callee,Arg,Context,Decision) ->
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

% The literal restriction is a second judgment. In particular a recovered
% Int at the operator node is not evidence of literal admission.
operator_status(refused,_,_,_,_,true,_,_,refused) :- !.
operator_status(refused,Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,literal_operator_refusal_in_checked_body(Op)).
operator_status(gap,_,_,_,_,_,_,_,unsupported) :- !.
operator_status(invalid(Value),Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,literal_operator_admission(Op,Value)).
operator_status(invalid(_),_,_,_,_,true,_,_,unsupported) :- !.
operator_status(admitted,Path,N,Op,Operands,_,Result,Actual,Status) :-
    ( Actual == none -> Status = missing
    ; Actual == Result -> Status = synthesized
    ; mismatch(Path,N,operator_result(Op,Operands,Result,Actual)) ).

literal_gate(Rules,I,F,Path,binary(Op),[_,Right],Gate) :-
    modeled_feature(literal_operator(Op)), !,
    literal_value(I,F,Right,Op,[],Value),
    ( trie_lookup(I,refused_literal_operand(Right),Reason) ->
        ( literal_reason(Op,Reason), Value = integer(N),
          \+ derive(Rules,literal_operator_operand(Op,N),_) -> Gate = refused
        ; mismatch(Path,Right,literal_operator_refusal(Op,Value,Reason)) )
    ; Value == missing -> Gate = gap
    ; Value = integer(N), \+ derive(Rules,literal_operator_operand(Op,N),_) -> Gate = invalid(N)
    ; Gate = admitted ).
literal_gate(_,_,_,_,_,_,admitted).

% A written integer operand and a signed integer literal on the right suffice.
% Do not use a retained synthesized result or a recorded refusal as evidence.
static_literal_refusal(Rules,I,F,N) :-
    trie_lookup(I,node(N),value(F,binary(Op),_,_)),
    modeled_feature(literal_operator(Op)),
    trie_lookup(I,numeric_shape_children(N),[Left,Right]),
    trie_lookup(I,node(Left),value(F,int,_,_)),
    ( trie_lookup(I,node(Right),value(F,int,_,_))
    ; trie_lookup(I,negated_operand(Right),Inner), trie_lookup(I,node(Inner),value(F,int,_,_)) ),
    literal_value(I,F,Right,Op,[],integer(Value)),
    \+ once(derive(Rules,literal_operator_operand(Op,Value),_)).

literal_reason('Remainder',zero_divisor).
literal_reason(Op,shift_out_of_range) :- Op \== 'Remainder'.

literal_value(I,F,Id,Op,Seen,Value) :-
    ( trie_lookup(I,node(Id),value(F,int,_,_)) ->
        ( trie_lookup(I,operator_integer_token(Id),N) -> Value = integer(N) ; Value = missing )
    ; ( Op == 'Remainder' ; Seen == [] ), \+ memberchk(Id,Seen),
      trie_lookup(I,negated_operand(Id),Child), trie_lookup(I,node(Id),value(F,_,_,_)) ->
        literal_value(I,F,Child,Op,[Id|Seen],Inner),
        ( Inner = integer(N) -> Signed is -N, Value = integer(Signed) ; Value = Inner )
    ; Value = computed ).

refused_operand(I,Ids) :- member(Id,Ids), trie_lookup(I,refused_operator_operand(Id),true).

mismatch(Path,N,Detail) :-
    throw(error(invalid_certificate(Path,N,Detail),
                'Compare the operand admission and result with the operator rules in types.md')).

operand(I,F,Id,T) :- trie_lookup(I,node(Id),value(F,_,_,Wire)), once(observed_type(Wire,T)).
hint(float,float) :- !.
hint(_,ordinary).
