:- module(operator_certificates,[check_operator/6, check_divisor_observations/4, direct_divisor_refusal/5, static_value_refusal/5, integer_evaluation/5]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('divisor-type-views.pl').
:- use_module('pattern-visibility.pl',[pattern_visibility/5,binding_visibility/4]).
:- use_module('source-payloads.pl',[variant_payload_types/5]).
:- use_module('selection-boundary.pl',[blocked_call/5,blocked_value/4]).
:- use_module('direct-calls.pl',[fixed_pipeline_declaration/6,ground_signature_result/3]).
:- use_module(library(assoc),[list_to_assoc/2,get_assoc/3]).
:- use_module(library(pairs),[pairs_keys/2]).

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
            ; operator_gate(Rules,I,F,Path,Op,Operands,Ids,Gate),
              operator_status(Gate,Path,N,Op,Operands,Failed,Result,Actual,Status) )
        ; refused_operand(I,Ids) ->
            ( Failed == true -> Status = refused ; mismatch(Path,N,operator_refusal_in_checked_body(Op)) )
        ; Failed == false, strict_operand_operator(Rules,Op) ->
            mismatch(Path,N,operator_admission(Op,Operands))
        ; Status = unsupported )
    ; check_missing_divisor_refusal(Rules,I,Path,F,N,Op,Ids), Status = unsupported ).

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
    monomorphic_declaration(I,N,D), trie_lookup(I,signature(D),signature(_,Params,T,_)).

monomorphic_declaration(I,N,D) :-
    trie_lookup(I,decision(N),decision(_,some(D),_,_,_)),
    \+ trie_lookup(I,local_target(N),_), \+ trie_lookup(I,pipeline_rhs(N),true),
    \+ trie_lookup(I,binders(D),_), \+ trie_lookup(I,inferred_result(D),true).

strict_operand_operator(_,prefix('Negate')).
strict_operand_operator(Rules,binary(Op)) :-
    member(Family,[arithmetic,ordering,equality]), once(derive(Rules,operator_family(Op,Family),_)).

% Value restrictions are checked separately from the result. A recovered
% Int at the operator node is not evidence of admission.
operator_status(refused,_,_,_,_,true,_,_,refused) :- !.
operator_status(refused,Path,N,Op,_,false,_,_,_) :- !,
    mismatch(Path,N,operator_value_refusal_in_checked_body(Op)).
operator_status(gap,_,_,_,_,_,_,_,unsupported) :- !.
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
    ( trie_lookup(I,divisor_parent(Right),parent(F,Op,Left)),
      trie_lookup(I,node(Right),value(F,_,_,_)) -> true
    ; mismatch(Path,Right,divisor_not_right_operand(Observed)) ),
    ( Op == Observed -> true
    ; mismatch(Path,Right,divisor_operator_mismatch(Op,Observed)) ),
    ( trie_lookup(I,module_initializer(F),true) ->
        mismatch(Path,Right,divisor_refusal_in_module_initializer(Op))
    ; true ),
    findall(T,(member(Id,[Left,Right]),operand(I,F,Id,T)),Known),
    ( member(T,Known), T \== int ->
        mismatch(Path,Right,non_integer_divisor_refusal(Op,Known,Observed))
    ; true ),
    % An operand type refusal contradicts Int admission for this operator
    % even when a synthesized operand type is missing.
    ( refused_operand(I,[Left,Right]) ->
        mismatch(Path,Right,conflicting_divisor_operand_refusal(Op))
    ; true ),
    Ref = source_integer(F,Right), integer_evaluation(Rules,I,Path,Ref,Evaluation),
    ( Evaluation \== missing, once(derive_scoped(Rules,I,divisor_admission(Op,Ref),_)) ->
        mismatch(Path,Right,divisor_refusal(Op,Evaluation,Observed))
    ; true ),
    compare_divisor_operand_types(Rules,I,Path,F,Op,Left,Right,_),
    ( trie_lookup(I,body_failure(F),Failed) ->
        ( Failed == true -> true
        ; mismatch(Path,Right,divisor_refusal_in_checked_body(Op)) )
    ; mismatch(Path,Right,divisor_refusal_without_body(Op,F)) ).

compare_divisor_operand_types(Rules,I,Path,F,Op,Left,Right,Gate) :-
    divisor_operand_types(Rules,I,Path,F,Left,Right,Evidence),
    ( Evidence == established -> Gate = refused
    ; Evidence = blocked(Blocker) -> reject_divisor_operand(Path,Right,Op,Blocker)
    ; Gate = gap ).

reject_divisor_operand(Path,Right,Op,selection(Id,Reason)) :-
    mismatch(Path,Right,conflicting_divisor_operand_selection(Op,Id,Reason)).
reject_divisor_operand(Path,Right,Op,operator_operand(Id)) :-
    mismatch(Path,Right,conflicting_divisor_operand_type(Op,Id)).
reject_divisor_operand(Path,Right,Op,invalid_pattern(Arm)) :-
    mismatch(Path,Right,conflicting_divisor_pattern(Op,Arm)).
reject_divisor_operand(Path,Right,Op,non_int(Id)) :-
    mismatch(Path,Right,non_int_type_evidence(Op,Id)).
reject_divisor_operand(Path,Right,Op,type_conflict(Join)) :-
    mismatch(Path,Right,conflicting_divisor_join(Op,Join)).

% Prove the selected Int type, not the admissibility of its value. A node's
% reported type, hint, match binding type and divisor event are not premises.
% Cache the answer per selected path so local aliases and joins can share it.
divisor_operand_types(Rules,I,Path,F,Left,Right,Evidence) :-
    both_int(Rules,I,Path,F,[Left,Right],Evidence).

int_evidence(Rules,I,Path,F,Id,Steps,Evidence) :-
    Key = int_type_evidence(F,Id,Steps),
    ( trie_lookup(I,Key,Cached) ->
        ( Cached == checking -> mismatch(Path,Id,cyclic_operand_type_evidence)
        ; Evidence = Cached )
    ; trie_insert(I,Key,checking),
      ( source_int_evidence(Rules,I,Path,F,Id,Steps,Found) -> true ; Found = unknown ),
      trie_update(I,Key,Found), Evidence = Found ).

source_int_evidence(Rules,I,Path,F,Id,Steps,Evidence) :-
    trie_lookup(I,node(Id),value(F,Kind,_,_)),
    ( blocked_value(I,F,Id,Reason) -> Evidence = blocked(selection(Id,Reason))
    ; Kind == call, trie_lookup(I,call_callee(Id),Callee), blocked_call(I,F,Id,Callee,Reason) ->
        Evidence = blocked(selection(Callee,Reason))
    ; shape_int_evidence(Kind,Rules,I,Path,F,Id,Steps,Evidence) ).

shape_int_evidence(K,_,_,_,_,Id,Steps,Evidence) :-
    modeled_feature(literal(K)), !, leaf_int_evidence(Id,Steps,K,Evidence).
shape_int_evidence(local(Key,_),Rules,I,Path,F,Id,Steps,Evidence) :- !,
    ( \+ trie_lookup(I,omitted_parameter(F,Key),true),
      parameter_view(I,F,Key,View) ->
        view_int(Rules,I,Id,View,Steps,Evidence)
    ; trie_lookup(I,divisor_binding(Key),binding(Origin,Prefix,Check)),
      binding_int(Key,Origin,Rules,I,Path,F,Prefix,Check,Steps,Evidence) ).
shape_int_evidence(field(Label),Rules,I,Path,F,Id,Steps,Evidence) :- !,
    trie_lookup(I,field_base(Id),Base), int_evidence(Rules,I,Path,F,Base,[field(Label)|Steps],Evidence).
shape_int_evidence(record(_),Rules,I,Path,F,Id,Steps,Evidence) :- !,
    ( Steps == [] -> shape_int(Id,record,Evidence)
    ; Steps = [field(Label)|Rest], trie_lookup(I,literal_field(Id,Label),child(Child)) ->
        int_evidence(Rules,I,Path,F,Child,Rest,Evidence)
    ; Evidence = blocked(non_int(Id)) ).
shape_int_evidence(K,Rules,I,Path,F,Id,Steps,Evidence) :-
    memberchk(K,[begin,branch]), !,
    trie_lookup(I,numeric_shape_children(Id),Lines),
    ( last(Lines,Tail), \+ trie_lookup(I,decompose(Tail),_), \+ trie_lookup(I,defer_line(Tail),true) ->
        int_evidence(Rules,I,Path,F,Tail,Steps,Evidence)
    ; Evidence = blocked(non_int(Id)) ).
shape_int_evidence(if,Rules,I,Path,F,Id,Steps,Evidence) :- !,
    trie_lookup(I,numeric_shape_children(Id),Children),
    ( exhaustive_if_arms(Children,Arms) -> join_int(Rules,I,Path,F,Id,Arms,Steps,Evidence)
    ; Evidence = blocked(non_int(Id)) ).
shape_int_evidence(match,Rules,I,Path,F,Id,Steps,Evidence) :- !,
    trie_lookup(I,numeric_shape_children(Id),[_|Arms]),
    join_int(Rules,I,Path,F,Id,Arms,Steps,Evidence).
shape_int_evidence(binary('PipeGreater'),Rules,I,Path,F,Id,Steps,Evidence) :- !,
    fixed_pipeline_declaration(Rules,I,Path,F,Id,D),
    modeled_type_view(I,pipeline_declaration(D),ground_signature_result(I,D),View),
    view_int(Rules,I,Id,View,Steps,Evidence).
shape_int_evidence(Op,Rules,I,Path,F,Id,Steps,Evidence) :-
    operator_type_inputs(I,Id,Op,Inputs), !,
    ( Steps \== [] -> Evidence = blocked(non_int(Id))
    ; member(Refused,Inputs), trie_lookup(I,refused_operator_operand(Refused),true) ->
        Evidence = blocked(operator_operand(Refused))
    ; maplist(operator_input_evidence(Rules,I,Path,F),Inputs,Operands),
      operator_result_evidence(Rules,Id,Op,Operands,Evidence) ).
shape_int_evidence(call,Rules,I,Path,F,Id,Steps,Evidence) :-
    ( written_call_result(Rules,I,Path,F,Id,View) ->
        view_int(Rules,I,Id,View,Steps,Evidence)
    ; Steps = [payload(Names,Arity,N)|Rest],
      trie_lookup(I,selected_constructor(Id),Selection),
      Selection = selected(_,Type,Tag), constructor_path(Names,Type,Tag),
      constructor_template(Rules,I,Selection,Arity,N,Template),
      constructor_int_evidence(Rules,I,Path,F,Id,N,Arity,Template,Rest,Evidence)
    ; trie_lookup(I,decision(Id),decision(_,some(D),_,_,_)), trie_lookup(I,binders(D),_),
      Evidence = unmodeled(unknown) ).
shape_int_evidence(name(_),Rules,I,_,_,Id,Steps,Evidence) :-
    trie_lookup(I,module_value_reference(Id),Key), Slot = published_module_value(Key),
    written_type_view(I,Slot,trie_lookup(I,Slot),View), view_int(Rules,I,Id,View,Steps,Evidence).
shape_int_evidence(perform(_,Name),Rules,I,_,_,Id,Steps,Evidence) :-
    trie_lookup(I,performed(Id),operation(Effect,Name,_)),
    Slot = operation_signature(Effect,Name),
    written_type_view(I,Slot,operation_return(I,Slot),View),
    view_int(Rules,I,Id,View,Steps,Evidence).

operation_return(I,Slot,Wire) :- trie_lookup(I,Slot,signature(_,Wire)).
signature_return(I,D,Wire) :- trie_lookup(I,signature(D),signature(_,_,Wire,_)).

% A selected local function type fixes a result even if its initializer or
% arguments were rejected. Check the declaration key, not the callee spelling,
% decision status, or recovered type of either expression.
written_call_result(Rules,I,Path,F,Id,Result) :-
    trie_lookup(I,call_callee(Id),Callee),
    ( trie_lookup(I,local_target(Callee),Key) ->
        \+ trie_lookup(I,pipeline_rhs(Id),true),
        written_local_type(Rules,I,Path,F,Key,View), view_call_result(I,View,Result)
    ; monomorphic_declaration(I,Id,D),
      written_type_view(I,signature(D),signature_return(I,D),Result), view_shape(I,Result,_) ).

% Memoize the declaration proof per binding. Unannotated aliases only
% forward an already written type; they do not infer a callable signature.
written_local_type(Rules,I,Path,F,Key,Type) :-
    Slot = written_local_type(F,Key),
    ( trie_lookup(I,Slot,Cached) ->
        ( Cached == checking -> mismatch(Path,Key,cyclic_written_local_type)
        ; Found = Cached )
    ; trie_insert(I,Slot,checking),
      ( written_local_origin(Rules,I,Path,F,Key,T) -> Found = some(T) ; Found = none ),
      trie_update(I,Slot,Found) ),
    Found = some(Type).

written_local_origin(_,I,_,F,Key,View) :-
    \+ trie_lookup(I,omitted_parameter(F,Key),true), parameter_view(I,F,Key,View).

written_local_origin(Rules,I,Path,F,Key,Type) :-
    Origin = let(Init,Annotated),
    trie_lookup(I,divisor_binding(Key),binding(Origin,Steps,Check)),
    binding_pattern_status(pattern_context(Rules,I,Path,F),Key,Origin,Check,Status), Status == compatible,
    ( Annotated == true ->
        trie_lookup(I,node(Init),value(F,_,_,_)),
        annotation_view(I,Init,View), selected_view(Rules,I,View,Steps,Type)
    ; written_expression_type(Rules,I,Path,F,Init,Steps,Type) ).

% Retrieve the declaration on cache miss, never for every read.
parameter_view(I,F,Key,View) :-
    Slot = divisor_parameter(F,Key),
    written_type_view(I,Slot,trie_lookup(I,Slot),View), View \== absent.

annotation_view(I,Init,View) :-
    Slot = resolved_local_annotation(Init), written_type_view(I,Slot,trie_lookup(I,Slot),View).

% Reads and record patterns select the same path through the written type.
written_expression_type(Rules,I,Path,F,Id,Steps,Type) :-
    trie_lookup(I,node(Id),value(F,Kind,_,_)),
    ( Kind = local(Alias,_) ->
        written_local_type(Rules,I,Path,F,Alias,Origin),
        selected_view(Rules,I,Origin,Steps,Type)
    ; Kind = field(Label), trie_lookup(I,field_base(Id),Base),
      written_expression_type(Rules,I,Path,F,Base,[field(Label)|Steps],Type) ).

% Instantiate the selected declaration with its own binders as placeholders.
% A fixed part of a payload stays fixed even when other parts are unresolved.
constructor_template(Rules,I,Selection,Arity,N,Template) :-
    Key = divisor_constructor_templates(Selection),
    ( trie_lookup(I,Key,Found) -> true
    ; ( selected_constructor_base(I,Selection,Base,Tag), Base = adt(_,_,Bs),
        pattern_payloads(Rules,I,Base,[Tag],Ts) ->
          length(Ts,Count), index_constructor_templates(I,Selection,Ts,Bs), Found = arity(Count)
      ; Found = none ),
      trie_insert(I,Key,Found) ),
    Found = arity(Arity), trie_lookup(I,divisor_constructor_template(Selection,N),Template).

index_constructor_templates(I,Selection,Ts,Bs) :-
    % A bare binder is an input only if it occurs exactly once across the
    % payloads. Index occurrences once, including uses nested in a template.
    findall(B,(sub_term(B,Ts), B = rigid(_,_)),Uses), msort(Uses,Sorted),
    clumped(Sorted,Counts), list_to_assoc(Counts,Occurrences),
    forall(member(B,Bs),trie_insert(I,divisor_constructor_binder(Selection,B),true)),
    index_constructor_ordinals(I,Selection,Occurrences,Ts,0).

index_constructor_ordinals(_,_,_,[],_).
index_constructor_ordinals(I,Selection,Occurrences,[T|Ts],N) :-
    ( trie_lookup(I,divisor_constructor_binder(Selection,T),true) ->
        ( get_assoc(T,Occurrences,1) -> Template = argument ; Template = unknown )
    ; index_model_type(I,T,View), Template = fixed(Selection,View) ),
    trie_insert(I,divisor_constructor_template(Selection,N),Template),
    Next is N+1, index_constructor_ordinals(I,Selection,Occurrences,Ts,Next).

selected_constructor_base(I,selected(resolved(Owner),_,Tag),adt(owner(resolved,Owner),Owner,Bs),Tag) :-
    trie_lookup(I,payloads(Owner,Tag),descriptor(_,_,_,Bs,_)).
selected_constructor_base(_,selected(builtin,Owner,Tag),Base,Tag) :-
    Base = adt(builtin,Owner,Bs), modeled_feature(constructor(Base)), payload_placeholders(Bs,0).

payload_placeholders([], _).
payload_placeholders([rigid(builtin,N)|Bs],J) :-
    atom_concat('$payload_',J,N), K is J+1, payload_placeholders(Bs,K).

% Only a generic input needs a complete argument spine. The fixed part of a
% payload comes from the declaration even when value arguments were refused.
constructor_int_evidence(Rules,I,Path,F,Id,N,Arity,argument,Steps,Evidence) :-
    ( constructor_argument(I,Id,Arity,N,Arg) ->
        generic_argument_int(Rules,I,Path,F,Arg,Steps,Evidence)
    ; Evidence = unknown ).
constructor_int_evidence(Rules,I,_,_,Id,_,_,fixed(Selection,View),Steps,Evidence) :-
    ( selected_view(Rules,I,View,Steps,Selected), view_shape(I,Selected,Shape),
      \+ (Shape = type(T), trie_lookup(I,divisor_constructor_binder(Selection,T),true)) ->
        shape_int(Id,Shape,Evidence)
    ; Evidence = unknown ).
constructor_int_evidence(_,_,_,_,_,_,_,unknown,_,unknown).

% The first generic projection indexes the value argument spine once.
% Fixed payloads do not need that spine to establish their written type.
constructor_argument(I,Id,Arity,N,Arg) :-
    Key = divisor_constructor_argument_count(Id),
    ( trie_lookup(I,Key,Count) -> true
    ; trie_lookup(I,constructor_arguments(Id),Args),
      index_constructor_arguments(I,Id,Args,0,Count), trie_insert(I,Key,Count) ),
    Count == Arity,
    trie_lookup(I,divisor_constructor_argument(Id,N),Arg).

index_constructor_arguments(_,_,[],Count,Count).
index_constructor_arguments(I,Id,[A|As],N,Count) :-
    trie_insert(I,divisor_constructor_argument(Id,N),A),
    Next is N+1, index_constructor_arguments(I,Id,As,Next,Count).

% Type evidence alone is not enough to infer an instance from a value. A
% literal or a written parameter can supply Int; a call or operator may have
% the same type without being admitted. Keep independently known blockers.
generic_argument_int(Rules,I,Path,F,Arg,Steps,Evidence) :-
    int_evidence(Rules,I,Path,F,Arg,Steps,Argument),
    ( trie_lookup(I,node(Arg),value(F,K,_,_)),
      ( modeled_feature(literal(K))
      ; K = local(Key,_), \+ trie_lookup(I,omitted_parameter(F,Key),true),
        parameter_view(I,F,Key,_) ) -> Evidence = Argument
    ; Argument == established -> Evidence = unknown
    ; int_operand_evidence(Argument,Evidence) ).

binding_int(Key,Origin,Rules,I,Path,F,Prefix,Check,Steps,Evidence) :-
    binding_subject(I,F,Origin,Site,Subject),
    binding_pattern_status(pattern_context(Rules,I,Path,F),Key,Origin,Check,Status),
    ( Status == incompatible -> Evidence = blocked(invalid_pattern(Site))
    ; Status == unknown -> Evidence = unknown
    ; append(Prefix,Steps,Selected),
      subject_int(Subject,Rules,I,Path,F,Selected,Evidence) ).

binding_subject(_,_,let(Init,true),Init,annotation(Init)).
binding_subject(_,_,let(Init,false),Init,expression(Init)).
binding_subject(I,F,subject(Match,Arm),Arm,expression(Input)) :-
    trie_lookup(I,node(Match),value(F,match,_,_)),
    trie_lookup(I,numeric_shape_children(Match),[Input|_]).

subject_int(annotation(Init),Rules,I,_,F,Steps,Evidence) :-
    trie_lookup(I,node(Init),value(F,_,_,_)),
    annotation_view(I,Init,View), view_int(Rules,I,Init,View,Steps,Evidence).
subject_int(expression(Id),Rules,I,Path,F,Steps,Evidence) :-
    int_evidence(Rules,I,Path,F,Id,Steps,Evidence).

% Guard the enclosing constructor as a whole, not its enclosing record.
% Record fields outside it are independent type selections. A binding
% must also have entered scope, without a collision with an earlier field.
binding_pattern_status(_,_,_,none,compatible).
binding_pattern_status(_,_,_,incompatible,incompatible).
binding_pattern_status(Context,Binding,Origin,branch(Fields),Status) :-
    Context = pattern_context(_,I,Path,F), Key = divisor_pattern_status(F,Origin,Fields),
    ( trie_lookup(I,Key,Cached) ->
        ( Cached == checking -> mismatch(Path,Origin,cyclic_divisor_pattern)
        ; BranchStatus = Cached )
    ; trie_insert(I,Key,checking),
      constructor_branch_status(Context,Origin,Fields,BranchStatus),
      trie_update(I,Key,BranchStatus) ),
    binding_visibility(I,F,Binding,Visibility),
    pattern_conjunction(BranchStatus,Visibility,Status).

constructor_branch_status(Context,Origin,Fields,Status) :-
    Context = pattern_context(_,I,_,F),
    pattern_visibility(I,F,Origin,Fields,Lexical),
    ( Lexical == incompatible -> Status = incompatible
    ; ( trie_lookup(I,divisor_pattern_branch(Origin,Fields),Pattern),
        binding_subject(I,F,Origin,_,Subject) ->
          ( Origin = let(_,_), pattern_tests_literal(Pattern) -> Shape = incompatible
          ; selected_pattern_status(Context,Subject,Fields,Pattern,Shape) )
      ; Shape = unknown ),
      pattern_conjunction(Lexical,Shape,Status) ).

selected_pattern_status(Context,Subject,[],Pattern,Status) :-
    pattern_status(Context,Subject,Pattern,Status).
selected_pattern_status(Context,Subject,[field(Label)|Fields],Pattern,Status) :-
    ( pattern_shape(Context,Subject,Shape) ->
        ( pattern_field_subject(Context,Shape,Label,Child) ->
            selected_pattern_status(Context,Child,Fields,Pattern,Status)
        ; Shape = indexed(View), Context = pattern_context(_,I,_,_),
          view_shape(I,View,type(rigid(_,_))) -> Status = unknown
        ; Status = incompatible )
    ; Status = unknown ).

pattern_field_subject(pattern_context(_,I,_,_),indexed(View),Label,indexed(Child)) :-
    view_field(I,View,Label,Child).
pattern_field_subject(pattern_context(_,I,_,_),literal_record(Id),Label,expression(Child)) :-
    trie_lookup(I,literal_field(Id,Label),child(Child)).

% A literal test belongs to a match arm, not a let destructuring pattern,
% even when the subject supplies the literal's type.
pattern_tests_literal(Literal) :- modeled_feature(literal(Literal)).
pattern_tests_literal(fields(Fields)) :-
    member(_-Child,Fields), pattern_tests_literal(Child).
pattern_tests_literal(variant(_,Args)) :-
    member(Child,Args), pattern_tests_literal(Child).

unique_labels(Labels) :- sort(Labels,Unique), same_length(Labels,Unique).

pattern_status(_,_,binding(_,_),compatible) :- !.
pattern_status(_,_,wildcard,compatible) :- !.
pattern_status(Context,Subject,Pattern,Status) :-
    ( pattern_shape(Context,Subject,Shape) -> shape_pattern_status(Context,Shape,Pattern,Status)
    ; Status = unknown ).

% Reconstruct the subject without consulting its result, hint or retained
% bindings. A selected constructor supplies its own nominal type and tag;
% generic arguments can remain placeholders. Value-argument admission (even
% arity) is not needed to check a fixed part of the declared payload shape.
pattern_shape(_,literal(T),literal(T)).
pattern_shape(_,indexed(View),indexed(View)).
pattern_shape(pattern_context(_,I,_,F),annotation(Id),indexed(View)) :-
    trie_lookup(I,node(Id),value(F,_,_,_)),
    annotation_view(I,Id,View), view_shape(I,View,_).
pattern_shape(Context,expression(Id),Shape) :-
    Context = pattern_context(_,I,Path,F), Key = divisor_pattern_shape(F,Id),
    ( trie_lookup(I,Key,Cached) ->
        ( Cached == checking -> mismatch(Path,Id,cyclic_divisor_pattern_subject)
        ; Found = Cached )
    ; trie_insert(I,Key,checking),
      ( trie_lookup(I,node(Id),value(F,K,_,_)), expression_pattern_shape(K,Context,Id,S) ->
          Found = some(S)
      ; Found = none ),
      trie_update(I,Key,Found) ),
    Found = some(Shape).

expression_pattern_shape(record(_),_,Id,literal_record(Id)).
expression_pattern_shape(K,_,_,literal(K)) :- modeled_feature(literal(K)).
expression_pattern_shape(K,pattern_context(_,I,_,_),Id,indexed(View)) :-
    ( K == call ; K = name(_) ),
    trie_lookup(I,selected_constructor(Id),Selection),
    modeled_type_view(I,constructor(Selection),constructor_pattern_type(I,Selection),View),
    view_shape(I,View,_).
expression_pattern_shape(call,pattern_context(Rules,I,Path,F),Id,indexed(View)) :-
    written_call_result(Rules,I,Path,F,Id,View).
expression_pattern_shape(K,pattern_context(Rules,I,Path,F),Id,indexed(View)) :-
    ( K = local(_,_) ; K = field(_) ),
    written_expression_type(Rules,I,Path,F,Id,[],View), view_shape(I,View,_).
% A plain unannotated alias can also preserve a source constructor's shape.
% Do not cross a destructuring pattern here without its compatibility proof.
expression_pattern_shape(local(Key,_),Context,_,Shape) :-
    Context = pattern_context(_,I,_,_),
    trie_lookup(I,divisor_binding(Key),binding(let(Init,false),[],none)),
    pattern_shape(Context,expression(Init),Shape).

constructor_pattern_type(I,Selection,singleton(Base,Tag)) :-
    selected_constructor_base(I,Selection,Base,Tag).

shape_pattern_status(Context,Shape,fields(Fields),Status) :- !,
    pairs_keys(Fields,Labels),
    ( \+ unique_labels(Labels) -> Status = incompatible
    ; pattern_fields(Context,Shape,Fields,Status) ).
shape_pattern_status(Context,indexed(View),variant(Names,Args),Status) :- !,
    Context = pattern_context(Rules,I,_,_),
    ( distinct_pattern_owner(I,View,Names) -> Status = incompatible
    ; view_payload_arity(Rules,I,View,Names,Arity) ->
        ( length(Args,Arity) ->
            payload_pattern_status(Context,View,Names,Args,0,compatible,Status)
        ; Status = incompatible )
    ; pattern_test_type(I,View,T) ->
        ( impossible_pattern_tag(Rules,I,T,Names) ->
            Status = incompatible
        ; Status = unknown )
    ; Status = incompatible ).
shape_pattern_status(Context,indexed(View),Literal,Status) :- !,
    Context = pattern_context(_,I,_,_),
    ( view_shape(I,View,type(rigid(_,_))) -> Status = unknown
    ; view_shape(I,View,type(Literal)) -> Status = compatible
    ; Status = incompatible ).
shape_pattern_status(_,literal(T),T,compatible) :- !.
shape_pattern_status(_,_,_,incompatible).

pattern_test_type(I,View,T) :-
    ( view_shape(I,View,type(T)) -> true ; view_nominal(I,View,T) ).

% In an unqualified source namespace a type-qualified head can select a
% concrete declaration by its declared type-and-tag pair. Require evidence
% of both declarations. In a scoped project, even a bare exported ID may
% belong to the prelude, whose name an import alias can shadow. Without the
% import scope, the qualifier does not independently select that declaration.
% Check this before payload matching: a builtin qualifier can have the
% same spelling as a distinct source owner.
distinct_pattern_owner(I,View,[Qualifier,Tag]) :-
    \+ trie_lookup(I,scoped_source_types,true),
    declared_pattern_owner(I,Qualifier,Tag,Owner),
    view_nominal(I,View,T),
    nominal_owner(I,T,Subject),
    Subject \== Owner.

declared_pattern_owner(I,Name,Tag,owner(resolved,Name)) :-
    trie_lookup(I,source_adt(Name),universe(_,Tags)), memberchk(Tag,Tags).

nominal_owner(I,adt(owner(resolved,Id),_,_),owner(resolved,Id)) :-
    trie_lookup(I,source_adt(Id),_).
nominal_owner(_,T,owner(builtin,Name)) :-
    T = adt(builtin,Name,_), modeled_feature(constructor(T)).
nominal_owner(I,singleton(Base,_),Owner) :- nominal_owner(I,Base,Owner).
nominal_owner(I,finite_set(Base,_),Owner) :- nominal_owner(I,Base,Owner).

% If the tag is known to be impossible, a missing payload template cannot
% turn that contradiction into a gap. An unreconstructed owner or template
% is otherwise not enough to decide whether a constructor fits.
impossible_pattern_tag(_,_,T,_) :-
    modeled_feature(literal(T)).
impossible_pattern_tag(Rules,I,T,Names) :-
    last(Names,Tag),
    ( T = singleton(_,Only) -> Tag \== Only
    ; T = finite_set(_,Tags) -> \+ memberchk(Tag,Tags)
    ; T = adt(owner(resolved,Owner),Owner,_), trie_lookup(I,source_adt(Owner),universe(_,Tags)) ->
        \+ memberchk(Tag,Tags)
    ; T = adt(builtin,_,_), modeled_feature(constructor(T)),
      \+ once(derive(Rules,constructor_payloads(T,Tag,_),_)) ).

pattern_fields(Context,indexed(View),Fields,Status) :- !,
    Context = pattern_context(_,I,_,_), view_shape(I,View,Shape),
    ( Shape == record -> foldl(indexed_pattern_field(Context,View),Fields,compatible,Status)
    ; Shape = type(rigid(_,_)) -> Status = unknown
    ; Status = incompatible ).
pattern_fields(Context,literal_record(Id),Fields,Status) :- !,
    foldl(literal_pattern_field(Context,Id),Fields,compatible,Status).
pattern_fields(_,_,_,incompatible).

indexed_pattern_field(_,_,_,incompatible,incompatible) :- !.
indexed_pattern_field(Context,View,Label-P,Before,Status) :-
    Context = pattern_context(_,I,_,_),
    ( view_field(I,View,Label,Child) ->
        pattern_status(Context,indexed(Child),P,Here), pattern_conjunction(Before,Here,Status)
    ; Status = incompatible ).

literal_pattern_field(_,_,_,incompatible,incompatible) :- !.
literal_pattern_field(Context,Id,Label-P,Before,Status) :-
    Context = pattern_context(_,I,_,_),
    ( trie_lookup(I,literal_field(Id,Label),child(Child)) ->
        pattern_status(Context,expression(Child),P,Here), pattern_conjunction(Before,Here,Status)
    ; Status = incompatible ).

payload_pattern_status(_,_,_,_,_,incompatible,incompatible) :- !.
payload_pattern_status(_,_,_,[],_,Status,Status).
payload_pattern_status(Context,View,Names,[P|Rest],N,Before,Status) :-
    Context = pattern_context(_,I,_,_), view_payload(I,View,Names,N,Child),
    pattern_status(Context,indexed(Child),P,Here), pattern_conjunction(Before,Here,Combined),
    Next is N+1, payload_pattern_status(Context,View,Names,Rest,Next,Combined,Status).

pattern_conjunction(incompatible,_,incompatible).
pattern_conjunction(compatible,Status,Status).
pattern_conjunction(unknown,Status,Combined) :-
    ( Status == incompatible -> Combined = incompatible ; Combined = unknown ).

view_int(Rules,I,Id,View,Steps,Evidence) :-
    view_shape(I,View,_),
    ( selected_view(Rules,I,View,Steps,Selected), view_shape(I,Selected,Shape) ->
        shape_int(Id,Shape,Evidence)
    ; member(payload(_,_,_),Steps) -> Evidence = unknown
    ; Evidence = blocked(non_int(Id)) ).

shape_int(_,type(int),established) :- !.
shape_int(Id,type(T),non_int(Id,scalar(T),certain)) :- modeled_feature(literal(T)), !.
shape_int(Id,_,non_int(Id,opaque,certain)).

% Written callable selection can follow record fields without a modeled
% whole type. Int evidence checks its modeled root separately; a nominal
% payload always needs a modeled base and its exact pattern arity.
selected_view(_,_,View,[],View).
selected_view(Rules,I,View,[field(Label)|Steps],Selected) :-
    view_field(I,View,Label,Child), selected_view(Rules,I,Child,Steps,Selected).
selected_view(Rules,I,View,[payload(Names,Arity,N)|Steps],Selected) :-
    view_payload_arity(Rules,I,View,Names,Arity), view_payload(I,View,Names,N,Child),
    selected_view(Rules,I,Child,Steps,Selected).

% Restore a constructor's payload types once for the modeled owner and tag.
% Keep the arity and each ordinal in small entries: reading one payload
% must not visit or copy the containing sequence.
view_payload_arity(Rules,I,View,Names,Arity) :-
    % Only a bare tag selects relative to the subject in a scoped project.
    % Short nominal IDs (including prelude IDs) are not scope lookups. Apply
    % this before caching or projecting, not just when validating siblings.
    ( Names = [_] ; Names = [_,_], \+ trie_lookup(I,scoped_source_types,true) ),
    Key = divisor_type_payload_arity(View,Names),
    ( trie_lookup(I,Key,Found) -> true
    ; ( view_nominal(I,View,T), pattern_payloads(Rules,I,T,Names,Types) ->
          index_view_payloads(I,View,Names,Types,0,Found)
      ; Found = none ),
      trie_insert(I,Key,Found) ),
    integer(Found), Arity = Found.

index_view_payloads(_,_,_,[],Arity,Arity).
index_view_payloads(I,View,Names,[Type|Rest],N,Arity) :-
    index_model_type(I,Type,Child), trie_insert(I,divisor_type_payload(View,Names,N),Child),
    Next is N+1, index_view_payloads(I,View,Names,Rest,Next,Arity).

view_payload(I,View,Names,N,Child) :-
    trie_lookup(I,divisor_type_payload(View,Names,N),Child).

pattern_payloads(Rules,I,Type,Names,Ts) :-
    ( variant_payload_types(Rules,I,Type,Names,Ts) -> true
    ; last(Names,Tag),
      once(derive(Rules,arm_constructor(Type,Tag,Base),_)), Base = adt(builtin,Owner,_),
      constructor_path(Names,Owner,Tag), once(derive(Rules,constructor_payloads(Base,Tag,Ts),_)) ).

constructor_path(Names,Owner,Tag) :- ( Names == [Tag] ; Names == [Owner,Tag] ).

leaf_int_evidence(Id,[],T,Evidence) :- !, shape_int(Id,type(T),Evidence).
leaf_int_evidence(Id,_,_,blocked(non_int(Id))).

% Result typing is separate from constant evaluation and admission. Use
% the operator domain, not the narrower constant-integer grammar.
operator_type_inputs(I,Id,binary(Op),[L,R]) :-
    modeled_feature(operator(binary(Op),[int,int],ordinary)),
    trie_lookup(I,numeric_shape_children(Id),[L,R]).
operator_type_inputs(I,Id,prefix(Op),[Child]) :-
    modeled_feature(operator(prefix(Op),[int],ordinary)),
    trie_lookup(I,prefix_operand(Id),Child).

operator_input_evidence(Rules,I,Path,F,Id,Evidence) :-
    int_evidence(Rules,I,Path,F,Id,[],Evidence).

operator_result_evidence(Rules,Id,Op,Operands,Evidence) :-
    ( memberchk(blocked(Reason),Operands) -> Evidence = blocked(Reason)
    ; maplist(exact_scalar_type,Operands,Types) ->
        ( once(derive(Rules,operator(Op,Types,ordinary,Result),_)) ->
            shape_int(Id,type(Result),Evidence)
        ; Evidence = blocked(operator_operand(Id)) )
    % An unsupported input can still give this operator a competing result.
    % Do not infer a type from recovery or call the computation ill-typed.
    ; Evidence = unmodeled(unknown) ).

exact_scalar_type(established,int).
exact_scalar_type(non_int(_,scalar(T),certain),T).

both_int(_,_,_,_,[],established) :- !.
both_int(Rules,I,Path,F,[Id|Ids],Evidence) :-
    int_evidence(Rules,I,Path,F,Id,[],Selected),
    int_operand_evidence(Selected,Here),
    ( Here = blocked(_) -> Evidence = Here
    ; both_int(Rules,I,Path,F,Ids,Rest),
      ( Here == established -> Evidence = Rest
      ; Rest = blocked(_) -> Evidence = Rest
      ; ( Here = unmodeled(_) ; Rest = unmodeled(_) ) -> Evidence = unmodeled(unknown)
      ; Evidence = unknown ) ).

% A known non-Int operand blocks an Int proof. A partial non-Int witness
% still needs an opposing Int before it can disprove a join's result.
int_operand_evidence(non_int(Id,_,certain),blocked(non_int(Id))) :- !.
int_operand_evidence(non_int(_,_,partial),unknown) :- !.
int_operand_evidence(unmodeled(_),unmodeled(unknown)) :- !.
int_operand_evidence(Evidence,Evidence).

% Compare witnesses for the same selected path. An absent path or an
% invalid computation is not a competing type. A known type conflict must
% survive enclosing joins even when another arm independently supplies Int.
join_int(_,_,_,_,_,[],_,unknown).
join_int(Rules,I,Path,F,Join,[Id|Ids],Steps,Evidence) :-
    int_evidence(Rules,I,Path,F,Id,Steps,First),
    join_int_arms(Rules,I,Path,F,Join,Ids,Steps,First,Evidence).

join_int_arms(Rules,I,Path,F,Join,Arms,Steps,SoFar,Evidence) :-
    ( SoFar = blocked(type_conflict(_)) -> Evidence = SoFar
    ; Arms = [Id|Ids] ->
        int_evidence(Rules,I,Path,F,Id,Steps,Here),
        merge_int_arms(Join,SoFar,Here,Next),
        join_int_arms(Rules,I,Path,F,Join,Ids,Steps,Next,Evidence)
    ; Evidence = SoFar ).

merge_int_arms(Join,Left,Right,Evidence) :-
    arm_witness(Left,A,UnmodeledLeft), arm_witness(Right,B,UnmodeledRight),
    merge_int_witnesses(Join,A,B,Witness),
    ( Witness = blocked(type_conflict(_)) -> Evidence = Witness
    ; ( UnmodeledLeft == true ; UnmodeledRight == true ) -> Evidence = unmodeled(Witness)
    ; Evidence = Witness ).

% An unsupported result might supply a competing type. Keep the known
% witnesses for other arms, but do not certify agreement.
arm_witness(unmodeled(Witness),Witness,true) :- !.
arm_witness(Witness,Witness,false).

merge_int_witnesses(_,_,blocked(type_conflict(Join)),blocked(type_conflict(Join))) :- !.
merge_int_witnesses(Join,established,non_int(_,_,_),blocked(type_conflict(Join))) :- !.
merge_int_witnesses(Join,non_int(_,_,_),established,blocked(type_conflict(Join))) :- !.
merge_int_witnesses(_,established,_,established) :- !.
merge_int_witnesses(_,_,established,established) :- !.
merge_int_witnesses(_,non_int(Id,T,_),unknown,non_int(Id,T,partial)) :- !.
merge_int_witnesses(_,unknown,non_int(Id,T,_),non_int(Id,T,partial)) :- !.
merge_int_witnesses(_,non_int(Id,A,Left),non_int(_,B,Right),non_int(Id,T,Status)) :- !,
    ( A == B -> T = A ; T = opaque ),
    ( Left == certain, Right == certain -> Status = certain ; Status = partial ).
merge_int_witnesses(_,non_int(Id,T,Status),_,non_int(Id,T,Status)) :- !.
merge_int_witnesses(_,_,non_int(Id,T,Status),non_int(Id,T,Status)) :- !.
merge_int_witnesses(_,blocked(Reason),blocked(_),blocked(Reason)) :- !.
merge_int_witnesses(_,_,_,unknown).

exhaustive_if_arms([Last],[Last]).
exhaustive_if_arms([_,Arm|Rest],[Arm|Arms]) :- exhaustive_if_arms(Rest,Arms).

% An incomplete result certificate can still require a divisor observation.
% Leave known type contradictions to the type checks, and do not count an
% operator result as checked just because its divisor should be refused.
check_missing_divisor_refusal(Rules,I,Path,F,N,Operator,Ids) :-
    ( Operator = binary(Op), modeled_feature(divisor(Op,dynamic)), Ids = [_,Right],
      \+ trie_lookup(I,module_initializer(F),true),
      \+ trie_lookup(I,refused_divisor(Right),_),
      \+ ( member(Id,Ids), operand(I,F,Id,T), T \== int ),
      direct_divisor_refusal(Rules,I,Path,F,N) ->
        mismatch(Path,Right,missing_divisor_refusal(Op,value(0)))
    ; true ).

% Prove the divisor refusal without using the operator's result or its
% reported diagnostic. Direct argument admission also uses this witness.
direct_divisor_refusal(Rules,I,Path,F,N) :-
    trie_lookup(I,node(N),value(F,binary(Op),_,_)),
    modeled_feature(divisor(Op,dynamic)),
    trie_lookup(I,numeric_shape_children(N),[Left,Right]),
    constant_zero_refusal(Rules,I,Path,F,Op,Right),
    \+ refused_operand(I,[Left,Right]),
    divisor_operand_types(Rules,I,Path,F,Left,Right,established).

constant_zero_refusal(Rules,I,Path,F,Op,Right) :-
    Ref = source_integer(F,Right),
    integer_evaluation(Rules,I,Path,Ref,Evaluation), Evaluation == value(0),
    once(derive_scoped(Rules,I,divisor_refusal(Op,Ref),_)).

operator_gate(Rules,I,F,Path,binary(Op),[int,int],[Left,Right],Gate) :-
    modeled_feature(divisor(Op,dynamic)), !,
    divisor_gate(Rules,I,F,Path,Op,Left,Right,Gate).
operator_gate(Rules,I,F,Path,Op,_,Ids,Gate) :- literal_gate(Rules,I,F,Path,Op,Ids,Gate).

divisor_gate(Rules,I,F,Path,Op,Left,Right,Gate) :-
    Ref = source_integer(F,Right),
    integer_evaluation(Rules,I,Path,Ref,Evaluation),
    ( Evaluation == missing -> Gate = gap
    ; trie_lookup(I,refused_divisor(Right),Observed) ->
        ( Op == Observed, once(derive_scoped(Rules,I,divisor_refusal(Op,Ref),_)) ->
            compare_divisor_operand_types(Rules,I,Path,F,Op,Left,Right,Gate)
        ; mismatch(Path,Right,divisor_refusal(Op,Evaluation,Observed)) )
    ; once(derive_scoped(Rules,I,divisor_admission(Op,Ref),_)) -> Gate = admitted
    ; divisor_operand_types(Rules,I,Path,F,Left,Right,Evidence),
      % A blocker can contradict an observation, but cannot certify this
      % operator's divisor refusal. Check any nested refusal at its own node.
      ( Evidence == established -> mismatch(Path,Right,missing_divisor_refusal(Op,Evaluation))
      ; Gate = gap ) ).

% The source index owns the cache. A node holds only a signed value or a
% status, never a subtree or a proof tree. Child results are scoped inputs to
% the same rules used by the ground fixtures, so each proof is one node deep.
integer_evaluation(Rules,I,Path,Ref,Evaluation) :-
    ( trie_lookup(I,integer_evaluation(Ref),Cached) ->
        ( Cached == checking ->
            Ref = source_integer(_,Id), mismatch(Path,Id,cyclic_integer_expression)
        ; Evaluation = Cached )
    ; trie_insert(I,integer_evaluation(Ref),checking),
      integer_node(Rules,I,Path,Ref,Evaluation),
      trie_update(I,integer_evaluation(Ref),Evaluation) ).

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

% Independently establish the prefix line's operand kind from a written Int
% on the left, and the value restriction from its right operand.
static_value_refusal(Rules,I,Path,F,N) :-
    trie_lookup(I,node(N),value(F,binary(Op),_,_)),
    trie_lookup(I,numeric_shape_children(N),[Left,Right]),
    trie_lookup(I,node(Left),value(F,int,_,_)),
    ( modeled_feature(divisor(Op,dynamic)) ->
        constant_zero_refusal(Rules,I,Path,F,Op,Right)
    ; modeled_feature(literal_operator(Op)), literal_value(I,F,Right,integer(Value)),
      \+ once(derive(Rules,literal_operator_operand(Op,Value),_)) ).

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
