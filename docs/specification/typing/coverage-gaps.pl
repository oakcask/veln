:- module(coverage_gaps, [gap/6, callable_route/4, report_gaps/1, report_callable_gaps/1]).

:- use_module(library(assoc)).
:- use_module('selection-boundary.pl').
:- use_module('delayed-vector-certificates.pl',[missing_vector_context/4]).
% Report missing inputs separately from available inputs outside the rules.
% Neither one is a scope exclusion: absence alone cannot establish recovery
% or prove that an external declaration can never be supplied.
gap(no_declaration,_,_,_,facts, binding_declaration) :- !.
gap(no_binding_type,_,_,_,facts, binding_type) :- !.
% Propagation needs the direct operand's result family. Name resolution
% supplies no such family when this exact invocation has no target.
gap(missing,I,node(F,_,try,[Operand],_,none,_),body(F,_,_,_),outside,Reason) :-
    trie_lookup(I,node(Operand),value(F,call,_,none)),
    trie_lookup(I,call_callee(Operand),Callee),
    blocked_call(I,F,Operand,Callee,Reason), !.
gap(missing,I,Node,body(F,_,_,_),Class,Detail) :-
    Node = node(F,_,vec,[],none,none,_),
    missing_vector_context(I,Node,Class,Detail), !.
gap(missing,_,Node,Body,Class,Detail) :- !,
    node_scope(Node,Body,Class,Detail,synthesized_type).
gap(unsupported,I,Node,Body,Class,Detail) :-
    ( Node = node(_,_,missing,_,_,_,_) ->
        Class = outside, Detail = recovery_result
    ; Node = node(F,_,_,_,_,_,_), Body \= body(F,_,_,_) ->
        Class = facts, Detail = body_observations
    ; selection_boundary(I,Node,Detail) -> Class = outside
    ; unsupported(I,Node,Body,Class,Detail) ).

node_scope(node(F,_,_,_,_,_,_),Body,facts,Detail,Default) :-
    ( Body = body(F,_,_,_) -> Detail = Default ; Detail = body_observations ).

% Follow the core operand relationship, not the spelling of the name or
% the body failure flag. A selected declaration takes precedence over any
% diagnostic at the use (for instance, after checking its arguments).
selection_boundary(I,node(F,Id,Kind,Children,_,_,_),Reason) :-
    ( Kind = name(_) ->
        ( target_call(I,Id,Call,Callee) -> blocked_call(I,F,Call,Callee,Reason)
        ; blocked_value(I,F,Id,Reason) )
    ; Kind = apply(_) ->
        ( trie_lookup(I,consumer(Id),Call) -> blocked_call(I,F,Call,Id,Reason)
        ; blocked_value(I,F,Id,Reason) )
    ; Kind == call, Children = [Callee|_] -> blocked_call(I,F,Id,Callee,Reason)
    ; Kind = binary('PipeGreater'), Children = [_,Right],
      trie_lookup(I,pipeline_call(Right),site(Callee,_,_)) ->
        blocked_call(I,F,Right,Callee,Reason)
    ).

unsupported(_,node(_,_,hole,_,_,_,_),_,rules,hole_context) :- !.
unsupported(I,node(_,Id,name(_),_,_,_,_),Body,Class,Detail) :- !,
    ( target_call(I,Id,Call,Callee) -> call_gap(I,Call,Callee,Body,Class,Detail)
    ; trie_lookup(I,module_value_reference(Id),_) ->
        Class = rules, Detail = module_value_type_domain
    ; trie_lookup(I,selected_constructor(Id),_) ->
        Class = rules, Detail = nullary_constructor_domain
    ; trie_lookup(I,reference(Id),_) ->
        ( Body = body(_,_,true,_) -> Class = rules, Detail = reference_in_failed_body
        ; Class = rules, Detail = function_value )
    ; trie_lookup(I,scheme_alias_initializer(Id),_) ->
        Class = rules, Detail = scheme_initializer_scope
    ; Class = facts, Detail = value_identity ).
unsupported(I,node(_,Id,apply(_),_,_,_,_),Body,Class,Detail) :- !,
    ( trie_lookup(I,consumer(Id),Call) -> call_gap(I,Call,Id,Body,Class,Detail)
    ; Class = rules, Detail = standalone_type_application ).
unsupported(I,node(_,Id,call,Children,_,_,_),Body,Class,Detail) :- !,
    ( Children = [Callee|_] -> call_gap(I,Id,Callee,Body,Class,Detail)
    ; Class = facts, Detail = callee_identity ).
unsupported(I,node(_,Id,local(Key,_),_,_,_,_),body(_,_,_,Bindings),rules,Detail) :- !,
    ( get_assoc(Key,Bindings,binding(_,pending)) -> Detail = pending_initializer
    ; get_assoc(Key,Bindings,binding(_,completed(_))) -> Detail = completed_local_read
    ; trie_lookup(I,arm(Id),_) -> Detail = arm_local_read
    ; Detail = composite_binding ).
unsupported(I,node(_,N,handle(Count),_,_,_,_),_,Class,Detail) :- !,
    ( handler_declarations(I,N,Count) -> Class = rules, Detail = handler_subtree_domain
    ; handler_lookup_gap(I,N,Count,Detail) -> Class = selection
    ; quarantined_handler_signature(I,N,Count) ->
        Class = outside, Detail = quarantined_effect_signature
    ; incomplete_handler_signature(I,N,Count) ->
        Class = facts, Detail = incomplete_handler_signature
    ; Class = facts, Detail = handler_declaration ).
unsupported(I,node(_,N,perform(_,_),_,_,_,_),_,Class,Detail) :- !,
    ( trie_lookup(I,performed(N),_) ->
        ( trie_lookup(I,conditional_effect(N),true) -> Class = rules, Detail = enclosing_effect_context
        ; Class = rules, Detail = operation_argument_domain )
    ; trie_lookup(I,operation_selection_failure(N),Reason) ->
        Class = selection, operation_selection_gap(Reason,Detail)
    ; trie_lookup(I,operation_signature_gap(N),quarantined) ->
        Class = outside, Detail = quarantined_effect_signature
    ; trie_lookup(I,operation_signature_gap(N),incomplete_type) ->
        Class = facts, Detail = incomplete_operation_signature
    ; Class = facts, Detail = operation_signature ).
unsupported(I,node(_,N,Kind,_,_,_,_),_,Class,Detail) :-
    memberchk(Kind,[decode,encode,validate]), !,
    ( trie_lookup(I,schema_operation(N),_) -> Class = rules, Detail = schema_operand_domain
    ; trie_lookup(I,schema_selection_failure(N),Reason) -> schema_selection_gap(Reason,Class,Detail)
    ; Class = facts, Detail = schema_declaration ).
unsupported(I,node(_,_,binary('PipeGreater'),[_,Right],_,_,_),Body,Class,Detail) :- !,
    ( trie_lookup(I,pipeline_call(Right),site(C,_,_)) ->
        ( trie_lookup(I,pipeline_decision(Right),decision(_,Origin,_,_,_)) ->
            decision_gap(I,C,Origin,Body,Class,Detail)
        ; Class = facts, Detail = pipeline_decision )
    ; Class = rules, Detail = pipeline_target ).
unsupported(I,node(_,_,Kind,Children,_,_,_),_,Class,Detail) :-
    functor(Kind,Form,_),
    ( member(Child,Children), trie_lookup(I,node(Child),value(_,_,_,none)) ->
        Class = facts, Detail = child_type
    ; memberchk(Form,[binary,prefix]) -> Class = rules, Detail = operator_admission
    ; Class = rules, Detail = expression_domain ).

% A failure in the loaded context does not establish that the case's
% declaration inputs were complete. Keep these rows open, not outside.
operation_selection_gap(unknown_effect,unknown_effect_target).
operation_selection_gap(unknown_operation,unknown_effect_operation).
operation_selection_gap(private_companion_target,private_effect_target).

schema_selection_gap(unresolved,selection,unresolved_schema_target).
schema_selection_gap(ambiguous,selection,ambiguous_schema_target).
schema_selection_gap(wrong_kind,selection,wrong_schema_target_kind).
schema_selection_gap(private,selection,private_schema_target).
schema_selection_gap(selected_without_helper,rules,schema_helper_eligibility).

handler_declarations(I,N,Count) :- Count > 0, Last is Count-1,
    forall(between(0,Last,Pos), trie_lookup(I,handler_entry(N,Pos),_)).

% Report one reason per handle, from the first observed unresolved entry.
% A selected entry's argument refusal cannot establish a lookup failure.
handler_lookup_gap(I,N,Count,Detail) :-
    Count > 0, Last is Count-1, between(0,Last,Pos),
    \+ trie_lookup(I,handler_entry(N,Pos),_),
    \+ trie_lookup(I,handler_signature_gap(N,Pos),_),
    trie_lookup(I,handler_selection_failure(N,Pos),Reason),
    handler_selection_gap(Reason,Detail).

handler_selection_gap(unresolved,unresolved_handler_target).
handler_selection_gap(private_companion_target,private_handler_companion_target).
handler_selection_gap(quarantined_import,quarantined_handler_import).

% Keep an absent or independently incomplete entry open. Only the declaration
% quarantine of a selected entry establishes this recovery boundary.
quarantined_handler_signature(I,N,Count) :-
    Count > 0, Last is Count-1,
    forall(between(0,Last,P),
        ( trie_lookup(I,handler_entry(N,P),_)
        ; trie_lookup(I,handler_signature_gap(N,P),quarantined) )),
    between(0,Last,Pos), \+ trie_lookup(I,handler_entry(N,Pos),_),
    trie_lookup(I,handler_signature_gap(N,Pos),quarantined).

incomplete_handler_signature(I,N,Count) :-
    Count > 0, Last is Count-1, between(0,Last,Pos),
    \+ trie_lookup(I,handler_entry(N,Pos),_),
    trie_lookup(I,handler_signature_gap(N,Pos),incomplete_type).

target_call(I,Id,Call,Callee) :-
    ( trie_lookup(I,consumer(Id),Call) -> Callee = Id
    ; trie_lookup(I,applied_by(Id),Callee), trie_lookup(I,consumer(Callee),Call) ).

call_gap(I,Call,Callee,Body,Class,Detail) :-
    ( trie_lookup(I,schema_callable(Call),_) -> Class = rules, Detail = schema_callable_domain
    ; trie_lookup(I,decision(Call),decision(_,Origin,_,_,_)) ->
        decision_gap(I,Callee,Origin,Body,Class,Detail)
    ; trie_lookup(I,projected_constructor(Call),false) -> Class = facts, Detail = uncommitted_projected_constructor
    ; trie_lookup(I,selected_constructor(Call),_) -> Class = rules, Detail = constructor_instance_domain
    ; trie_lookup(I,helper(Callee),_) -> Class = rules, Detail = prelude_helper
    ; Class = facts, Detail = call_decision ).

decision_gap(I,Callee,Origin,Body,Class,Detail) :-
    ( Origin == runtime -> Class = rules, Detail = runtime_call_signature
    ; Origin == prelude -> Class = rules, Detail = prelude_scheme
    ; Origin = some(Key) ->
        ( trie_lookup(I,signature(Key),signature(_,_,_,Labels)) ->
            signature_gap(I,Callee,Key,Labels,Class,Detail)
        ; Class = facts, Detail = callable_signature )
    ; trie_lookup(I,local_target(Callee),Key) ->
        ( Body = body(_,_,_,Bindings), get_assoc(Key,Bindings,binding(_,Type)) ->
            ( Type == pending -> Class = rules, Detail = pending_initializer
            ; Type == none -> Class = facts, Detail = binding_type
            ; Class = rules, Detail = local_callable )
        ; Class = facts, Detail = binding_declaration )
    ; Class = facts, Detail = callee_identity ).

signature_gap(I,Callee,Key,Labels,Class,Detail) :-
    ( trie_lookup(I,declaration_owner(Key),owner(std,'std::io_provider')),
      trie_lookup(I,signature(Key),signature(Operation,_,_,[concurrency])),
      memberchk(Operation,[state,update]) -> Class = rules, Detail = provider_state_domain
    ; trie_lookup(I,binders(Key),binders(_,_)) ->
        Class = rules,
        ( \+ trie_lookup(I,instance(Callee),_) -> Detail = uncommitted_generic_call
        ; trie_lookup(I,applied(Callee),_) -> Detail = explicit_generic_call
        ; Detail = inferred_generic_call )
    ; Labels \== [] -> Class = rules, Detail = effectful_call
    ; Class = rules, Detail = fixed_call ).

% This breakdown is orthogonal to the primary reason. For example, a
% selected external declaration can still lack an invocation decision.
callable_route(I,node(_,Id,Kind,Children,_,_,_),Role,Origin) :-
    ( Kind == call -> Role = invocation,
        ( Children = [Callee|_] -> call_origin(I,Id,Callee,Origin)
        ; Origin = not_observed )
    ; ( Kind = name(_) ; Kind = apply(_) ) ->
        ( target_call(I,Id,Call,Callee) -> Role = target, call_origin(I,Call,Callee,Origin)
        ; Role = value, value_origin(I,Id,Origin) )
    ).

call_origin(I,Call,Callee,Origin) :-
    ( trie_lookup(I,decision(Call),decision(_,Selected,_,_,_)), Selected \== none ->
        decision_origin(I,Selected,Origin)
    ; trie_lookup(I,pipeline_decision(Call),decision(_,Selected,_,_,_)), Selected \== none ->
        decision_origin(I,Selected,Origin)
    ; trie_lookup(I,selected_constructor(Call),_) -> Origin = constructor
    ; trie_lookup(I,schema_callable(Call),_) -> Origin = schema_callable
    ; value_origin(I,Callee,Origin) ).

decision_origin(I,some(D),Origin) :- declaration_origin(I,D,Origin).
decision_origin(_,prelude,prelude).
decision_origin(_,runtime,runtime).

value_origin(I,Id,Origin) :-
    ( selected_origin(I,Id,Origin) -> true
    ; trie_lookup(I,applied(Id),Name), selected_origin(I,Name,Origin) -> true
    ; Origin = not_observed ).

selected_origin(I,Id,Origin) :-
    ( trie_lookup(I,selected_scheme_alias(Id),alias(D,_)) -> declaration_origin(I,D,Origin)
    ; trie_lookup(I,selected_fixed_alias(Id),alias(D,_)) -> declaration_origin(I,D,Origin)
    ; trie_lookup(I,scheme_alias_initializer(Id),alias(D,_)) -> declaration_origin(I,D,Origin)
    ; trie_lookup(I,reference(Id),D) -> declaration_origin(I,D,Origin)
    ; trie_lookup(I,local_target(Id),_) -> Origin = lexical
    ; trie_lookup(I,helper(Id),_) -> Origin = prelude
    ; trie_lookup(I,selected_constructor(Id),_) -> Origin = constructor
    ; trie_lookup(I,module_value_reference(Id),ref(Owner,_)) ->
        ( standard_origin(Owner,Origin) -> true ; Origin = module_value ) ).

declaration_origin(I,D,Origin) :-
    ( trie_lookup(I,declaration_owner(D),Owner), standard_origin(Owner,Origin) -> true
    ; trie_lookup(I,external_declaration(D),true) -> Origin = external_source
    ; trie_lookup(I,signature(D),_) -> Origin = same_source
    ; Origin = declaration_without_signature ).

standard_origin(owner(std,Module),Origin) :-
    ( Module == 'std::prelude' -> Origin = prelude ; Origin = standard_source ).

report_gaps([]) :- !.
report_gaps(Pairs) :-
    format('~n### Unmodeled observations by reason~n~n'),
    format('Use missing facts to plan observation changes and rule gaps to plan certificate extensions. For selection gaps, verify the loaded declaration inputs before treating the observed failure as outside scope. Scope exclusions remain in the denominator. No gap counts as checked.~n~n'),
    format('| Status | Kind | Gap | Reason | Count |~n| --- | --- | --- | --- | ---: |~n'),
    forall(member(gap(Status,Kind,Class,Detail)-N,Pairs),
           format('| ~w | ~w | ~w | ~w | ~d |~n',[Status,Kind,Class,Detail,N])).

report_callable_gaps([]) :- !.
report_callable_gaps(Pairs) :-
    format('~n### Unsupported names, calls and applications by observed origin~n~n'),
    format('These rows subdivide the counts above. Use the selected origin and reason to choose a declaration, invocation or value comparison to extend. `not_observed` does not establish that selection failed.~n~n'),
    format('| Kind | Role | Origin | Gap | Reason | Count |~n| --- | --- | --- | --- | --- | ---: |~n'),
    forall(member(callable_gap(Kind,Role,Origin,Class,Detail)-N,Pairs),
           format('| ~w | ~w | ~w | ~w | ~w | ~d |~n',[Kind,Role,Origin,Class,Detail,N])).
