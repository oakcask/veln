% Types, Compatibility and limits: assignable(Actual, Expected).
% These are rule data, not clauses to consult.
rule(assign_refl, assignable(T, T), []).

% Retain the original State example's ID: widening requires exactly the
% same resolved base, not a particular declaration or a matching spelling.
rule(assign_state_widen, assignable(singleton(B,_),B), []).
rule(assign_option,
     assignable(adt(builtin, 'Option', [A]), adt(builtin, 'Option', [B])),
     [assignable(A, B)]).

rule(assign_list, assignable(adt(builtin,'List',[A]),adt(builtin,'List',[B])),
     [assignable(A,B)]).
rule(assign_vec, assignable(adt(builtin,'Vec',[A]),adt(builtin,'Vec',[B])),
     [assignable(A,B)]).
rule(assign_result, assignable(adt(builtin,'Result',[A,E]),adt(builtin,'Result',[B,F])),
     [assignable(A,B),assignable(E,F)]).
rule(assign_dict, assignable(adt(builtin,'Dict',[K,V]),adt(builtin,'Dict',[L,W])),
     [assignable(K,L),assignable(V,W)]).

% A refined builtin still needs the same tag when its arguments widen.
% Compare the complete bases rather than just the selected payload.
rule(assign_builtin_tag,
     assignable(singleton(adt(builtin,N,As),V),singleton(adt(builtin,N,Bs),V)),
     [assignable(adt(builtin,N,As),adt(builtin,N,Bs))]).
rule(assign_builtin_base,
     assignable(singleton(adt(builtin,N,As),_),adt(builtin,N,Bs)),
     [assignable(adt(builtin,N,As),adt(builtin,N,Bs))]).

% A mask denotes membership in declaration order. A complete mask denotes
% the base, not a separate refinement. Mask width distinguishes our two ADTs.
rule(state_ready, mask(singleton(adt(owner(demo,states),'State',[]),'Ready'),[yes,no]), []).
rule(state_closed, mask(singleton(adt(owner(demo,states),'State',[]),'Closed'),[no,yes]), []).
rule(state_all, mask(adt(owner(demo,states),'State',[]),[yes,yes]), []).
rule(signal_amber, mask(singleton(adt(owner(demo,states),'Signal',[]),'Amber'),[yes,no,no]), []).
rule(signal_green, mask(singleton(adt(owner(demo,states),'Signal',[]),'Green'),[no,yes,no]), []).
rule(signal_red, mask(singleton(adt(owner(demo,states),'Signal',[]),'Red'),[no,no,yes]), []).
rule(signal_amber_green, mask(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Green']),[yes,yes,no]), []).
rule(signal_amber_red, mask(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Red']),[yes,no,yes]), []).
rule(signal_green_red, mask(finite_set(adt(owner(demo,states),'Signal',[]),['Green','Red']),[no,yes,yes]), []).
rule(signal_all, mask(adt(owner(demo,states),'Signal',[]),[yes,yes,yes]), []).

rule(union_empty, mask_union([],[],[]), []).
rule(union_present, mask_union([yes|A],[_|B],[yes|C]), [mask_union(A,B,C)]).
rule(union_absent, mask_union([no|A],[X|B],[X|C]), [mask_union(A,B,C)]).
rule(assign_signal_subset, assignable(A,B),
     [mask(A,[X,Y,Z]),mask(B,M),mask_union([X,Y,Z],M,M)]).

% Direct arguments may use any resolved ADT, not just the finite samples.
rule(assign_set_widen, assignable(finite_set(B,_),B), []).
rule(assign_variant_member, assignable(singleton(B,V),finite_set(B,Vs)),
     [variant_member(V,Vs)]).
rule(assign_variant_subset, assignable(finite_set(B,Vs),finite_set(B,Ws)),
     [variant_subset(Vs,Ws)]).
rule(variant_here, variant_member(V,[V|_]), []).
rule(variant_later, variant_member(V,[_|Rest]), [variant_member(V,Rest)]).
rule(variants_done, variant_subset([],_), []).
rule(variants_next, variant_subset([V|Vs],Ws),
     [variant_member(V,Ws),variant_subset(Vs,Ws)]).

% A contributed upper bound is least: every upper bound must accept it too.
rule(contributed_upper, contributed_bound(Types,T),
     [contribution(Types,T),accepts_each(Types,T)]).
rule(contribution_first, contribution([T|_],T), []).
rule(contribution_later, contribution([_|Ts],T), [contribution(Ts,T)]).

rule(join_refl, join(T,T,T), []).
rule(join_finite, join(A,B,C), [mask(A,X),mask(B,Y),mask_union(X,Y,Z),mask(C,Z)]).
rule(join_option, join(adt(builtin,'Option',[A]),adt(builtin,'Option',[B]),adt(builtin,'Option',[C])),
     [join(A,B,C)]).
rule(meet_left, meet(A,B,A), [admitted(A,B),assignable(A,B)]).
rule(meet_right, meet(A,B,B), [admitted(A,B),assignable(B,A)]).

% Payloads over one declared variable. A function input reverses polarity.
rule(producer_fields, payloads('Producer',[param]), []).
rule(consumer_fields, payloads('Consumer',[input(param)]), []).
rule(fixed_fields, payloads('Fixed',[param,input(param)]), []).
rule(ignored_fields, payloads('Ignored',[]), []).
rule(twice_fields, payloads('Twice',[input(input(param))]), []).
rule(direct_occurrence, occurs_in(param,[yes,no]), []).
rule(reverse_input, occurs_in(input(T),[N,P]), [occurs_in(T,[P,N])]).
rule(no_fields, occurrences([],[no,no]), []).
rule(all_fields, occurrences([F|Fs],M),
     [occurs_in(F,X), occurrences(Fs,Y), mask_union(X,Y,M)]).
rule(positive_only, classify([yes,no],covariant), []).
rule(negative_only, classify([no,yes],contravariant), []).
rule(mixed, classify([yes,yes],invariant), []).
rule(unused, classify([no,no],irrelevant), []).
rule(source_variance, variance(Name,V), [payloads(Name,Fs),occurrences(Fs,M),classify(M,V)]).

rule(exact_resolved, exact(T,T), []).
rule(assign_source, assignable(adt(owner(demo,states),N,[A]),adt(owner(demo,states),N,[B])),
     [variance(N,V),compare_arg(V,A,B)]).
rule(arg_positive, compare_arg(covariant,A,B), [assignable(A,B)]).
rule(arg_negative, compare_arg(contravariant,A,B), [assignable(B,A)]).
rule(arg_invariant, compare_arg(invariant,A,B), [exact(A,B)]).
rule(arg_irrelevant, compare_arg(irrelevant,_,_), []).

% Source-local declarations supply their independently derived classifications.
% Tag inclusion is separate from comparing the whole instantiated base.
rule(assign_resolved_source,
     assignable(adt(owner(resolved,I),I,As),adt(owner(resolved,I),I,Bs)),
     [source_classes(I,Vs),source_arguments(Vs,As,Bs)]).
rule(source_arguments_empty, source_arguments([],[],[]), []).
rule(source_arguments_next, source_arguments([V|Vs],[A|As],[B|Bs]),
     [compare_arg(V,A,B),source_arguments(Vs,As,Bs)]).
rule(source_tag_base, assignable(singleton(adt(owner(resolved,I),I,As),_),adt(owner(resolved,I),I,Bs)),
     [assignable(adt(owner(resolved,I),I,As),adt(owner(resolved,I),I,Bs))]).
rule(source_set_base, assignable(finite_set(adt(owner(resolved,I),I,As),_),adt(owner(resolved,I),I,Bs)),
     [assignable(adt(owner(resolved,I),I,As),adt(owner(resolved,I),I,Bs))]).
rule(source_tag_tag, assignable(singleton(adt(owner(resolved,I),I,As),V),singleton(adt(owner(resolved,I),I,Bs),V)),
     [assignable(adt(owner(resolved,I),I,As),adt(owner(resolved,I),I,Bs))]).
rule(source_tag_set, assignable(singleton(adt(owner(resolved,I),I,As),V),finite_set(adt(owner(resolved,I),I,Bs),Vs)),
     [variant_member(V,Vs),assignable(adt(owner(resolved,I),I,As),adt(owner(resolved,I),I,Bs))]).
rule(source_set_set, assignable(finite_set(adt(owner(resolved,I),I,As),Vs),finite_set(adt(owner(resolved,I),I,Bs),Ws)),
     [variant_subset(Vs,Ws),assignable(adt(owner(resolved,I),I,As),adt(owner(resolved,I),I,Bs))]).

% Invariant and irrelevant arguments have only the reflexive join. Both
% require exact admission before selecting a contributed meet as well.
rule(join_source, join(adt(owner(demo,states),N,[A]),adt(owner(demo,states),N,[B]),
                       adt(owner(demo,states),N,[C])), [variance(N,V),join_arg(V,A,B,C)]).
rule(join_positive, join_arg(covariant,A,B,C), [join(A,B,C)]).
rule(join_negative, join_arg(contravariant,A,B,C), [meet(A,B,C)]).
rule(admit_exact, admitted(T,T), []).
rule(admit_variants, admitted(A,B), [mask(A,_),mask(B,_)]).
rule(admit_options, admitted(adt(builtin,'Option',[A]),adt(builtin,'Option',[B])), [admitted(A,B)]).
rule(admit_positive, admitted(adt(owner(demo,states),N,[_]),adt(owner(demo,states),N,[_])),
     [variance(N,covariant)]).
rule(admit_negative, admitted(adt(owner(demo,states),N,[_]),adt(owner(demo,states),N,[_])),
     [variance(N,contravariant)]).

% Each function compares its own closed row. Effects in a callback input
% reverse direction with the rest of that input, not the outer function.
rule(assign_function, assignable(fn(P,V,R,row(A,[])),fn(Q,W,S,row(B,[]))),
     [inputs(P,Q),rest_input(V,W),assignable(R,S),effect_subset(A,B)]).
rule(effects_empty, effect_subset([],_), []).
rule(effects_next, effect_subset([L|Ls],Allowed),
     [effect_member(L,Allowed),effect_subset(Ls,Allowed)]).
rule(effect_here, effect_member(L,[L|_]), []).
rule(effect_later, effect_member(L,[_|Ls]), [effect_member(L,Ls)]).
rule(inputs_empty, inputs([],[]), []).
rule(inputs_reverse, inputs([A|As],[B|Bs]), [assignable(B,A),inputs(As,Bs)]).
rule(rest_absent, rest_input(none,none), []).
rule(rest_reverse, rest_input(some(A),some(B)), [assignable(B,A)]).
rule(join_function, join(fn(P,V,R,row([],[])),fn(Q,W,S,row([],[])),fn(T,X,U,row([],[]))),
     [input_bounds(P,Q,T),rest_bound(V,W,X),join(R,S,U)]).
rule(bounds_empty, input_bounds([],[],[]), []).
rule(bounds_input, input_bounds([A|As],[B|Bs],[C|Cs]), [meet(A,B,C),input_bounds(As,Bs,Cs)]).
rule(bounds_fixed, rest_bound(none,none,none), []).
rule(bounds_variadic, rest_bound(some(A),some(B),some(C)), [meet(A,B,C)]).
rule(admit_pure_state_function,
     admitted(fn(_,_,_,row([],[])),fn(_,_,_,row([],[]))), []).

% Row vocabulary: the last two bits denote rigid caller and formal callee
% tails respectively. The label names coincide but their owners do not.
rule(labels_empty, labels([],no,no), []).
rule(labels_left, labels([ref(owner(left,io),'Log')],yes,no), []).
rule(labels_right, labels([ref(owner(right,io),'Log')],no,yes), []).
rule(labels_both, labels([ref(owner(left,io),'Log'),ref(owner(right,io),'Log')],yes,yes), []).
rule(no_tail, tails([],no,no), []).
rule(rigid_tail, tails([effect_var(ref(owner(demo,calls),caller),'E')],yes,no), []).
rule(bound_tail, tails([effect_var(ref(owner(demo,calls),apply),'E')],no,yes), []).
rule(row_mask, row_bits(row(L,T),[A,B,C,D]), [labels(L,A,B),tails(T,C,D)]).
rule(row_inclusion, includes_row(A,B), [row_bits(A,X),row_bits(B,Y),mask_union(X,Y,Y)]).
rule(row_compose, compose(A,B,C), [row_bits(A,X),row_bits(B,Y),mask_union(X,Y,Z),row_bits(C,Z)]).
rule(substitute_closed, substitute_row(A,_,A), [row_bits(A,[_,_,_,no])]).
rule(substitute_bound, substitute_row(row(L,T),B,C), [tails(T,no,yes),compose(row(L,[]),B,C)]).

% The least solution contains every lower-bound label not already provided
% by the fixed prefix. A negative callback occurrence imposes an upper bound.
rule(residual_empty, residual([],[],[]), []).
rule(residual_covered, residual([_|As],[yes|Bs],[no|Cs]), [residual(As,Bs,Cs)]).
rule(residual_needed, residual([A|As],[no|Bs],[A|Cs]), [residual(As,Bs,Cs)]).
% Each supplied callback subtracts its own fixed prefix, not the callee row.
rule(callback_empty, callback_solution([],[no,no,no,no,no,no,no,no]), []).
rule(callback_last, callback_solution([bound(A,P)],S), [residual(A,P,S)]).
rule(callback_more, callback_solution([bound(A,P),B|Bs],S),
     [residual(A,P,L),callback_solution([B|Bs],R),mask_union(L,R,S)]).
rule(call_row, solve_row(P,A,B,U,S,I),
     [compose(A,B,C),row_bits(C,X),row_bits(P,Y),residual(X,Y,Z),row_bits(S,Z),includes_row(S,U),compose(P,S,I)]).
rule(result_row, result_only(L,row([],[]),row(L,[])), [labels(L,_,_)]).

% Inference rules: a literal synthesizes without an expected type. An
% expectation adds a compatibility obligation; it never changes the value.
rule(synth_int,    synth(_,literal(int),int,row([],[])), []).
rule(synth_float,  synth(_,literal(float),float,row([],[])), []).
rule(synth_bool,   synth(_,literal(bool),bool,row([],[])), []).
rule(synth_string, synth(_,literal(string),string,row([],[])), []).
rule(synth_unit,   synth(_,literal(unit),unit,row([],[])), []).
% The environment projects the binding selected by name resolution, not a
% candidate with the same spelling. Looking up a value has no direct effects.
rule(synth_local, synth(bound(Key,T),local(Key),T,row([],[])), []).
% Structural SourceLocation from Call-site Declarations, in field-key order.
rule(callsite_location, callsite_type(record([end_column-int,end_line-int,end_offset-int,
     file-string,module-string,package-string,start_column-int,start_line-int,start_offset-int])), []).
rule(synth_variadic, synth(variadic(Key,T),local(Key),adt(builtin,'List',[T]),row([],[])), []).
% Prefer the contextual proof to synthesizing a record and widening it.
rule(check_record, check([],fields(Fs),record(Required),row([],[])),
     [required_fields(Required,Fs)]).
rule(check_synth, check(Env,Expr,Expected,Row),
     [synth(Env,Expr,Actual,Row),assignable(Actual,Expected)]).

% A direct target does not separately synthesize a value or invoke a row.
rule(target_local, target(local(_,H),name([H]),none,none,[]), []).
rule(target_direct, target(direct(H),name([H]),none,none,[]), []).
% The import owner is already resolved; only the terminal spelling is checked.
rule(target_imported, target(imported(H),name([_|Tail]),none,none,[]), [target_leaf(Tail,H)]).
rule(target_public_alias, target(public_alias(H),name(Names),none,none,[]), [target_leaf(Names,H)]).
rule(target_leaf_last, target_leaf([H],H), []).
rule(target_leaf_next, target_leaf([_|Tail],H), [target_leaf(Tail,H)]).
rule(target_runtime, target(runtime(Path),name(Path),none,none,[]), []).
rule(target_schema_callable, target(schema_callable(Path),name(Path),none,none,[]), []).
rule(target_application, target(application,application,none,none,[]), []).
rule(target_helper, target(helper(H),name([H]),none,none,[]), []).
rule(target_prelude, target(helper(H),name([prelude,H]),none,none,[]), []).
rule(target_qualified_helper, target(helper(H),name([prelude_builtin,H]),none,none,[]), []).
rule(target_variant, target(variant(_,V),name([V]),none,none,[]), []).
rule(target_qualified_variant, target(variant(B,V),name([B,V]),none,none,[]), []).
rule(target_selected_variant, target(selected_variant(V),name([C|Cs]),none,none,[]),
     [target_leaf([C|Cs],V)]).


% Pure qualified compiler helper (prelude-helpers.md: Prelude Helpers).
rule(runtime_string_concat, runtime_signature([string,concat],[string,string],string,[]), []).

% Independently specified source-less signatures (effects.md: Stdio Calls).
rule(runtime_stdio_print, runtime_signature([stdio,print],[string],unit,[stdio]), []).
rule(runtime_stdio_println, runtime_signature([stdio,println],[string],unit,[stdio]), []).
rule(runtime_stdio_eprint, runtime_signature([stdio,eprint],[string],unit,[stdio]), []).
rule(runtime_stdio_eprintln, runtime_signature([stdio,eprintln],[string],unit,[stdio]), []).

% Static signatures neither access nor terminate the process.
rule(runtime_process_args, runtime_signature([process,args],[],adt(builtin,'Vec',[string]),[process]), []).
rule(runtime_process_env, runtime_signature([process,env],[string],adt(builtin,'Option',[string]),[process]), []).
rule(runtime_process_cwd, runtime_signature([process,cwd],[],
     adt(builtin,'Result',[adt(builtin,'Path',[]),adt(owner(resolved,'ProcessError'),'ProcessError',[])]),[process]), []).
rule(runtime_process_exit, runtime_signature([process,exit],[int],unit,[process]), []).

% Source-less clock and cancellation signatures (effects.md: Network And
% Time Boundary Calls). Use the published identities of the opaque types.
rule(runtime_time_monotonic, runtime_signature([time,monotonic_ms],[],int,[time]), []).
rule(runtime_time_wall, runtime_signature([time,wall_time],[],record([nanosecond-int,unix_seconds-int]),[time]), []).
rule(runtime_time_timeout, runtime_signature([time,timeout_ms],[int],unit,[time]), []).
rule(runtime_time_deadline_after, runtime_signature([time,deadline_after_ms],[int],adt(owner(resolved,'Deadline'),'Deadline',[]),[time]), []).
rule(runtime_time_deadline_at, runtime_signature([time,deadline_at_ms],[int],adt(owner(resolved,'Deadline'),'Deadline',[]),[time]), []).
rule(runtime_time_wait, runtime_signature([time,wait_until],[adt(owner(resolved,'Deadline'),'Deadline',[])],unit,[time]), []).
rule(runtime_time_owner, runtime_signature([time,cancel_owner],[],adt(owner(resolved,'CancelOwner'),'CancelOwner',[]),[time]), []).
rule(runtime_time_token, runtime_signature([time,cancel_token_from],[adt(owner(resolved,'CancelOwner'),'CancelOwner',[])],adt(owner(resolved,'CancelToken'),'CancelToken',[]),[time]), []).
rule(runtime_time_cancel, runtime_signature([time,cancel],[adt(owner(resolved,'CancelOwner'),'CancelOwner',[])],unit,[time]), []).
rule(runtime_time_cancelled, runtime_signature([time,is_cancelled],[adt(owner(resolved,'CancelToken'),'CancelToken',[])],bool,[time]), []).
rule(runtime_time_wait_cancellable, runtime_signature([time,wait_until_cancellable],
     [adt(owner(resolved,'Deadline'),'Deadline',[]),adt(owner(resolved,'CancelToken'),'CancelToken',[])],
     adt(owner(resolved,'CancellableWaitOutcome'),'CancellableWaitOutcome',[]),[time]), []).

% Concurrency Calls: the known receiver supplies the candidate result.
rule(recv_receiver_item, recv_signature(from_receiver,Receiver,Receiver,Option),
     [recv_types(T,Receiver,Option)]).
% A complete context supplies an item when the receiver is unavailable.
rule(recv_context_item, recv_signature(expected(T),unknown_receiver,Receiver,Option),
     [recv_types(T,Receiver,Option)]).
rule(channel_result_assignment, channel_result_assignment(Actual,Expected),
     [assignable(Actual,Expected)]).
rule(recv_types, recv_types(T,adt(owner(resolved,'Receiver'),'Receiver',[T]),adt(builtin,'Option',[T])), []).
rule(recv_admission, recv_admission(Receiver,Receiver,[concurrency]),
     [recv_types(_,Receiver,_)]).

% Concurrency Calls: a known sender supplies the value parameter, not the result.
rule(send_signature,
     send_signature(adt(owner(resolved,'Sender'),'Sender',[T]),
          [adt(owner(resolved,'Sender'),'Sender',[T]),T],
          adt(builtin,'Result',[unit,adt(owner(resolved,'SendError'),'SendError',[])]),
          [concurrency]), []).

% Both endpoint operations require the selected sender's complete item.
rule(sender_clone_signature,
     sender_signature(clone,adt(owner(resolved,'Sender'),'Sender',[T]),
          [adt(owner(resolved,'Sender'),'Sender',[T])],
          adt(owner(resolved,'Sender'),'Sender',[T]),[concurrency]), []).
rule(sender_close_signature,
     sender_signature(close,adt(owner(resolved,'Sender'),'Sender',[T]),
          [adt(owner(resolved,'Sender'),'Sender',[T])],unit,[concurrency]), []).

% Concurrency Calls: the resolved receiver list supplies the selected value type.
rule(select_many_priority_signature,
     select_many_signature(select_many_priority,Receivers,[Receivers],Selected,[concurrency]),
     [select_many_types(Receivers,Selected)]).
rule(select_many_timeout_signature,
     select_many_signature(select_many_timeout,Receivers,[Receivers,int],Selected,[concurrency]),
     [select_many_types(Receivers,Selected)]).
rule(select_many_timeout_result_signature,
     select_many_signature(select_many_timeout_result,Receivers,[Receivers,int],Result,[concurrency]),
     [select_many_types(Receivers,Selected),select_many_result(Selected,Result)]).
rule(select_many_timeout_cancellable_signature,
     select_many_signature(select_many_timeout_cancellable,Receivers,
          [Receivers,int,adt(owner(resolved,'CancelToken'),'CancelToken',[])],Result,[time,concurrency]),
     [select_many_types(Receivers,Selected),select_many_result(Selected,Result)]).
rule(select_many_types,
     select_many_types(adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[T])]),
          adt(builtin,'Option',[record([index-int,value-T])])), []).
rule(select_many_result,
     select_many_result(Selected,adt(builtin,'Result',[Selected,adt(owner(resolved,'SelectError'),'SelectError',[])])), []).

% Concurrency Calls: two endpoints share the item and the selected value
% shape of receiver-list selection. No runtime list construction is implied.
rule(select_signature,
     select_pair_signature(select,Receiver,[Receiver,Receiver],Selected,[concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected)]).
rule(select_priority_signature,
     select_pair_signature(select_priority,Receiver,[Receiver,Receiver],Selected,[concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected)]).
rule(select_timeout_signature,
     select_pair_signature(select_timeout,Receiver,[Receiver,Receiver,int],Selected,[concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected)]).
rule(select_result_signature,
     select_pair_signature(select_result,Receiver,[Receiver,Receiver],Result,[concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected),select_many_result(Selected,Result)]).
rule(select_priority_result_signature,
     select_pair_signature(select_priority_result,Receiver,[Receiver,Receiver],Result,[concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected),select_many_result(Selected,Result)]).
rule(select_timeout_result_signature,
     select_pair_signature(select_timeout_result,Receiver,[Receiver,Receiver,int],Result,[concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected),select_many_result(Selected,Result)]).
rule(select_timeout_cancellable_signature,
     select_pair_signature(select_timeout_cancellable,Receiver,[Receiver,Receiver,int,adt(owner(resolved,'CancelToken'),'CancelToken',[])],Result,[time,concurrency]),
     [select_many_types(adt(builtin,'List',[Receiver]),Selected),select_many_result(Selected,Result)]).

% Task completion keeps the handle's item and supplies a fixed failure type.
rule(task_join_signature,
     task_join_signature(adt(owner(resolved,'Task'),'Task',[T]),
          [adt(owner(resolved,'Task'),'Task',[T])],
          adt(builtin,'Result',[T,adt(owner(resolved,'JoinError'),'JoinError',[])]),
          [concurrency]), []).

% An omitted task creation infers its item from the complete closed job.
% A one-argument job supplies the context parameter independently.
rule(task_spawn_signature,
     task_creation_signature(spawn,fn([],none,T,Row),
          [fn([],none,T,Row)],adt(owner(resolved,'Task'),'Task',[T])), []).
rule(task_spawn_with_signature,
     task_creation_signature(spawn_with,fn([P],none,T,Row),
          [fn([P],none,T,Row),P],adt(owner(resolved,'Task'),'Task',[T])), []).

% An explicit item or context changes the expected signature, not the
% observed job. Its closed row is still supplied by that job.
rule(task_spawn_explicit_item,
     task_explicit_signature(spawn,[T],fn([],none,_,Row),
          [fn([],none,T,Row)],adt(owner(resolved,'Task'),'Task',[T])), []).
rule(task_spawn_with_explicit_item,
     task_explicit_signature(spawn_with,[T],fn([P],none,_,Row),
          [fn([P],none,T,Row),P],adt(owner(resolved,'Task'),'Task',[T])), []).
rule(task_spawn_with_explicit_context,
     task_explicit_signature(spawn_with,[T,P],fn([_],none,_,Row),
          [fn([P],none,T,Row),P],adt(owner(resolved,'Task'),'Task',[T])), []).

% Cancellation accepts a complete handle independently of its item. The
% failure classifier has a pure, closed monomorphic signature.
rule(task_cancel_signature,
     task_cancel_signature(adt(owner(resolved,'Task'),'Task',[T]),
          [adt(owner(resolved,'Task'),'Task',[T])],unit,[concurrency]), []).
rule(runtime_task_join_error_is_cancelled, runtime_signature([task,join_error_is_cancelled],
     [adt(owner(resolved,'JoinError'),'JoinError',[])],bool,[]), []).

% Concurrency Calls: a written or contextual item instantiates both endpoints.
rule(bounded_signature, bounded_signature(T,[int],
     record([rx-adt(owner(resolved,'Receiver'),'Receiver',[T]),
             tx-adt(owner(resolved,'Sender'),'Sender',[T])]),[concurrency]), []).

% Fixed parameters supply argument context even when the call is rejected.
% A ground argument can have accepted provenance yet fail assignment.
rule(synth_direct, synth(direct(F,Ps,T),call(F,Args),T,row([],[])),
     [fixed_arguments(Ps,Args)]).
% Only the invocation is modeled here. Argument evaluation has its own nodes.
rule(synth_direct_effects, synth(direct(F,Ps,T,Row),call(F,Args),T,Row),
     [fixed_arguments(Ps,Args)]).
rule(fixed_empty, fixed_arguments([],[]), []).
rule(fixed_next, fixed_arguments([P|Ps],[arg(A,accepted)|Args]),
     [assignable(A,P),fixed_arguments(Ps,Args)]).

% Only a final rest parameter can consume zero or more arguments. Each
% supplied element has its own evidence and must fit the same element type.
rule(rest_empty, fixed_arguments([rest(_)],[]), []).
rule(rest_next, fixed_arguments([rest(T)],[arg(A,accepted)|Args]),
     [assignable(A,T),fixed_arguments([rest(T)],Args)]).

% Labels in a complete record are unique. Traversal order is immaterial.
rule(synth_field, synth(record(Fs),field(K),T,row([],[])), [select_field(Fs,K,T)]).
rule(field_here, select_field([K-T|_],K,T), []).
rule(field_later, select_field([_|Fs],K,T), [select_field(Fs,K,T)]).

% Inputs are sorted, unique name-type pairs. Contextual checking projects
% the requirements onto the supplied fields, not the other way round.
rule(synth_record, synth([],fields(Fs),record(Fs),row([],[])), []).
rule(assign_record, assignable(record(Fs),record(Required)),
     [required_fields(Required,Fs)]).
rule(required_empty, required_fields([],_), []).
rule(required_next, required_fields([K-T|Rest],Fs),
     [select_field(Fs,K,A),assignable(A,T),required_fields(Rest,Fs)]).

% Every mask uses the canonical variant order of the same resolved ADT.
% Folding masks avoids enumerating all subsets of the declaration.
rule(source_conditions, joined_conditional(Cs,source_join(B,Vs,Ms,T)),
     [same_elements(Cs,bool),source_join(B,Vs,Ms,T)]).
rule(source_columns, joined_dictionary(K,V), [joined_column(K),joined_column(V)]).
rule(source_column, joined_column(source_join(B,Vs,Ms,T)), [source_join(B,Vs,Ms,T)]).
rule(ordinary_column, joined_column(contributions(As,A,T)), [contributions(As,A,T)]).
rule(source_union, source_join(B,Tags,[M|Ms],T),
     [union_masks(Ms,M,U),selected_tags(Tags,U,Vs,Full),union_type(Full,B,Vs,T)]).
rule(union_masks_done, union_masks([],M,M), []).
rule(union_masks_next, union_masks([N|Ns],M,U),
     [mask_union(M,N,A),union_masks(Ns,A,U)]).
rule(tags_end, selected_tags([],[],[],yes), []).
rule(tags_present, selected_tags([V|Vs],[yes|Ms],[V|Rest],Full),
     [selected_tags(Vs,Ms,Rest,Full)]).
rule(tags_absent, selected_tags([_|Vs],[no|Ms],Rest,no),
     [selected_tags(Vs,Ms,Rest,_)]).
rule(union_complete, union_type(yes,B,_,B), []).
rule(union_singleton, union_type(no,B,[V],singleton(B,V)), []).
rule(union_partial, union_type(no,B,[V,W|Vs],finite_set(B,[V,W|Vs])), []).

% Fold a nonempty column. Equal inputs retain a singleton; only the
% two different tags of a known binary family complete its base.
rule(contributions_done, contributions([],T,T), []).
rule(contributions_next, contributions([B|Bs],A,T),
     [contribution_join(A,B,C),contributions(Bs,C,T)]).
rule(contribution_same, contribution_join(T,T,T), []).
rule(contribution_base_left, contribution_join(B,singleton(B,_),B), []).
rule(contribution_base_right, contribution_join(singleton(B,_),B,B), []).
rule(contribution_forward, contribution_join(singleton(B,X),singleton(B,Y),B),
     [binary_tags(B,X,Y)]).
rule(contribution_reverse, contribution_join(singleton(B,Y),singleton(B,X),B),
     [binary_tags(B,X,Y)]).
rule(option_tags, binary_tags(adt(builtin,'Option',[_]),'Some','None'), []).
rule(list_tags, binary_tags(adt(builtin,'List',[_]),'Cons','Nil'), []).
rule(result_tags, binary_tags(adt(builtin,'Result',[_,_]),'Ok','Err'), []).

rule(synth_vector, synth([],vec([A|Ts]),adt(builtin,'Vec',[T]),row([],[])),
     [contributions(Ts,A,T)]).
rule(check_vector, check([],vec(Ts),adt(builtin,'Vec',[T]),row([],[])),
     [accepts_each(Ts,T)]).
rule(check_delayed_empty_vector, delayed_vector_context(T),
     [check([],vec([]),T,row([],[]))]).
rule(elements_empty, same_elements([],_), []).
rule(elements_next, same_elements([T|Ts],T), [same_elements(Ts,T)]).

rule(synth_dictionary, synth([],dict([A|Ks],[B|Vs]),adt(builtin,'Dict',[K,V]),row([],[])),
     [contributions(Ks,A,K),contributions(Vs,B,V)]).
rule(check_dictionary, check([],dict(Ks,Vs),adt(builtin,'Dict',[K,V]),row([],[])),
     [accepts_each(Ks,K),accepts_each(Vs,V)]).

rule(body_empty, synth([],body(empty),unit,row([],[])), []).
rule(body_tail, synth([],body(value(T)),T,row([],[])), []).

% The final alternative includes implicit Unit when there is no else.
rule(synth_conditional, synth([],conditional(Cs,Ts,Last),T,row([],[])),
     [same_elements(Cs,bool),contributions(Ts,Last,T)]).
rule(check_conditional, check([],conditional(Cs,Ts,Last),T,row([],[])),
     [same_elements(Cs,bool),accepts_each([Last|Ts],T)]).
rule(accepts_empty, accepts_each([],_), []).
rule(accepts_next, accepts_each([A|As],T), [assignable(A,T),accepts_each(As,T)]).

% Replace occurrences of one declaration binder, not namesakes at the call site.
rule(instance_binder, instantiate(B,X,B,X), []).
% Look up the original rigid, never substitute again inside its replacement.
rule(instance_first, instantiate([B|_],[X|_],B,X), []).
rule(instance_later, instantiate([_|Bs],[_|Xs],rigid(K,N),T),
     [instantiate(Bs,Xs,rigid(K,N),T)]).
rule(instance_int, instantiate(_,_,int,int), []).
rule(instance_string, instantiate(_,_,string,string), []).
rule(instance_unit, instantiate(_,_,unit,unit), []).
rule(instance_bool, instantiate(_,_,bool,bool), []).
rule(instance_float, instantiate(_,_,float,float), []).
rule(instance_adt, instantiate(B,X,adt(O,N,As),adt(O,N,Ts)), [instantiate_all(B,X,As,Ts)]).
rule(instance_callback, instantiate(Bs,Xs,fn(Ps,none,R,Row),fn(Ts,none,T,Row)),
     [instantiate_all(Bs,Xs,Ps,Ts),instantiate(Bs,Xs,R,T)]).
rule(instance_record, instantiate(B,X,record(Fs),record(Ts)), [instantiate_fields(B,X,Fs,Ts)]).
rule(instance_fields_empty, instantiate_fields(_,_,[],[]), []).
rule(instance_field, instantiate_fields(B,X,[K-A|As],[K-T|Ts]),
     [instantiate(B,X,A,T),instantiate_fields(B,X,As,Ts)]).
rule(instance_empty, instantiate_all(_,_,[],[]), []).
rule(instance_next, instantiate_all(B,X,[A|As],[T|Ts]),
     [instantiate(B,X,A,T),instantiate_all(B,X,As,Ts)]).

% Schema resolution and shape derivation precede the expression judgment.
rule(schema_binary_decode, schema_signature(binary_decode(Record),decode,
     [adt(owner(resolved,'ByteView'),'ByteView',[]),adt(owner(resolved,'ByteOffset'),'ByteOffset',[])],
     adt(owner(resolved,'DecodeStep'),'DecodeStep',[Record])), []).
rule(schema_decode_binary_helper, schema_signature(decoder(binary,Record),decode_helper,
     [adt(owner(resolved,'ByteView'),'ByteView',[])],adt(builtin,'Result',[Record,string])), []).
rule(schema_decode_neutral_helper, schema_signature(decoder(neutral,Record),decode_helper,
     [Record],adt(builtin,'Result',[Record,string])), []).
rule(schema_binary_encode, schema_signature(binary_encode(Record),encode,[Record],
     adt(builtin,'Result',[adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),
                          adt(owner(resolved,'EncodeError'),'EncodeError',[])])), []).
rule(schema_neutral_encode, schema_signature(neutral_encode(Record),encode,[Record],
     adt(builtin,'Result',[Record,string])), []).
rule(schema_validate_refined, schema_signature(refined_validate(Erased,Refined),validate,
     [Erased,adt(owner(resolved,'ByteOffset'),'ByteOffset',[])],
     adt(builtin,'Result',[Refined,adt(owner(resolved,'DecodeError'),'DecodeError',[])])), []).
rule(schema_checked_operands, schema_admission(Shape,Args,Result),
     [schema_signature(Shape,_,Params,Result),inputs(Params,Args)]).

% Projection survives even when the error cannot be propagated.
rule(try_deferred, propagation_scope(deferred,forbidden), []).
rule(try_ordinary, propagation_scope(ordinary,permitted), []).
rule(try_literal_requires_result, propagation_operand(literal(K),refused),
     [synth([],literal(K),K,row([],[]))]).
rule(synth_try, synth([],try(R),T,row([],[])), [result_parts(R,T,_)]).
rule(try_error, synth(propagate(F),try(R),T,row([],[])),
     [result_parts(R,T,E),assignable(E,F)]).
rule(result_base, result_parts(adt(builtin,'Result',[T,E]),T,E), []).
rule(result_ok, result_parts(singleton(adt(builtin,'Result',[T,E]),'Ok'),T,E), []).
rule(result_err, result_parts(singleton(adt(builtin,'Result',[T,E]),'Err'),T,E), []).
rule(result_both, result_parts(finite_set(adt(builtin,'Result',[T,E]),['Err','Ok']),T,E), []).

% Only arm results contribute. Scrutinee and pattern checks are separate.
rule(synth_match, synth([],arms([A|Ts]),T,row([],[])), [contributions(Ts,A,T)]).
rule(check_match, check([],arms([A|As]),T,row([],[])), [accepts_each([A|As],T)]).

% The base context fixes the unoccupied parameter, too. Return the
% constructor singleton rather than the base even in a widening context.
rule(synth_constructor, synth(base(B),construct(V,Ts),singleton(B,V),row([],[])),
     [constructor_payloads(B,V,Ts)]).
% Validate independent payload observations before retaining the contextual singleton.
rule(contextual_constructor_result, contextual_constructor(B,V,As,R),
     [constructor_payloads(B,V,Ts),inputs(Ts,As),
      synth(base(B),construct(V,Ts),R,row([],[]))]).
% The expected base fixes the payload positions, not the child observations.
rule(check_constructor_payloads, check(base(B),construct(V,As),B,row([],[])),
     [constructor_payloads(B,V,Ts),inputs(Ts,As)]).
rule(synth_source_constructor, synth(source(B,D),construct(V,Ts),singleton(B,V),row([],[])),
     [source_payloads(B,V,D,Ts)]).
rule(check_source_constructor, check(source(B,D),construct(V,As),B,row([],[])),
     [source_payloads(B,V,D,Ts),inputs(Ts,As)]).
rule(cons_head_context,
     synth(list_tail(adt(builtin,'List',[E])),construct('Cons',[H,T]),
           singleton(adt(builtin,'List',[E]),'Cons'),row([],[])),
     [assignable(H,E),assignable(T,adt(builtin,'List',[H]))]).
% Without a context, an entire payload position can determine a parameter.
% Each source position is a distinct declaration binder in this fragment.
rule(inferred_option_some,
     inferred_constructor(builtin('Some'),[T],singleton(adt(builtin,'Option',[T]),'Some')), []).
rule(projected_option_some, projected_some(adt(builtin,'Option',[E]),T,R),
     [contextual_constructor(adt(builtin,'Option',[E]),'Some',[T],R)]).
rule(inferred_source_direct_payloads,
     inferred_constructor(source(Id,V,Bs,Ps),Ts,singleton(adt(owner(resolved,Id),Id,Args),V)),
     [constructor_slots(Bs,Args),instantiate_all(Bs,Args,Ps,Ts)]).
% A repeated whole-payload binder receives one contribution from each slot.
rule(repeated_source_payloads,
     repeated_constructor(source(Id,V,[B],[B,B|Ps]),Column,singleton(adt(owner(resolved,Id),Id,[T]),V)),
     [same_elements(Ps,B),payload_column(Column,[B,B|Ps],T),joined_column(Column)]).
% The column contains a whole payload and the independently supplied
% element of the Vec payload, in that order.
rule(nested_source_vector_payloads,
     vector_payload_constructor(source(Id,V,B),Column,singleton(adt(owner(resolved,Id),Id,[T]),V)),
     [payload_column(Column,[B,adt(builtin,'Vec',[B])],T),joined_column(Column)]).
rule(payload_source_column, payload_column(source_join(_,_,Ms,T),Ps,T), [constructor_slots(Ps,Ms)]).
rule(payload_ordinary_column, payload_column(contributions(As,A,T),Ps,T), [constructor_slots(Ps,[A|As])]).
rule(constructor_slots_empty, constructor_slots([],[]), []).
rule(constructor_slots_next, constructor_slots([_|Bs],[_|As]), [constructor_slots(Bs,As)]).
rule(option_some, constructor_payloads(adt(builtin,'Option',[T]),'Some',[T]), []).
rule(option_none, constructor_payloads(adt(builtin,'Option',[_]),'None',[]), []).
rule(result_success, constructor_payloads(adt(builtin,'Result',[T,_]),'Ok',[T]), []).
rule(result_failure, constructor_payloads(adt(builtin,'Result',[_,E]),'Err',[E]), []).
rule(list_nil, constructor_payloads(adt(builtin,'List',[_]),'Nil',[]), []).
rule(list_cons, constructor_payloads(adt(builtin,'List',[T]),'Cons',[T,adt(builtin,'List',[T])]), []).

% Taking a function value is pure; invocation effects stay on its type.
rule(factory_reference, factory_result(D,Fn,T),
     [synth(declared(D,Fn),reference(D),T,row([],[]))]).
rule(synth_reference, synth(declared(D,Fn),reference(D),Fn,row([],[])), []).
rule(synth_module_value, synth(published_value(D,T),reference(D),T,row([],[])), []).
rule(select_reference,
     check(scheme(D,B,Ps,R,Row),reference(D,X),fn(Ts,none,T,Row),row([],[])),
     [instantiate_all(B,X,Ps,Ts),instantiate(B,X,R,T)]).
rule(compatible_reference,
     check(selected(Scheme,Fn),reference(D,X),Target,row([],[])),
     [check(Scheme,reference(D,X),Fn,row([],[])),assignable(Fn,Target)]).

% Prelude helper signatures: a fixed parameter is a child context, not
% evidence that a same-named user declaration is a contextual helper.
rule(synth_fixed_helper, synth(prelude,helper(H,Ps),T,row([],[])), [fixed_helper(H,Ps,T)]).
rule(helper_int_to_string, fixed_helper(int_to_string,
     [int],
     string), []).
rule(helper_string_split_once, fixed_helper(string_split_once,
     [string,string],
     adt(builtin,'Option',[record([left-string,right-string])])), []).
rule(helper_string_parse_int, fixed_helper(string_parse_int,
     [string],
     adt(builtin,'Result',[int,string])), []).
rule(helper_byte_integer_read, fixed_helper(H,
     [adt(owner(resolved,'ByteView'),'ByteView',[])],
     adt(builtin,'Result',[int,string])),
     [byte_integer_helpers(read,Names),variant_member(H,Names)]).
rule(helper_byte_integer_write, fixed_helper(H,
     [int],
     adt(builtin,'Result',[adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),string])),
     [byte_integer_helpers(write,Names),variant_member(H,Names)]).
rule(byte_integer_read_names, byte_integer_helpers(read,
     [byte_read_u8_be,byte_read_u16_be,byte_read_u24_be,byte_read_u31_be,
      byte_read_u32_be,byte_read_u40_be,byte_read_u48_be,byte_read_u56_be,
      byte_read_u64_be,byte_read_u16_le,byte_read_u24_le,byte_read_u31_le,
      byte_read_u32_le,byte_read_u40_le,byte_read_u48_le,byte_read_u56_le,
      byte_read_u64_le]), []).
rule(byte_integer_write_names, byte_integer_helpers(write,
     [byte_write_u8_be,byte_write_u16_be,byte_write_u24_be,byte_write_u31_be,
      byte_write_u32_be,byte_write_u40_be,byte_write_u48_be,byte_write_u56_be,
      byte_write_u64_be,byte_write_u16_le,byte_write_u24_le,byte_write_u31_le,
      byte_write_u32_le,byte_write_u40_le,byte_write_u48_le,byte_write_u56_le,
      byte_write_u64_le]), []).
rule(helper_byte, fixed_helper(byte,
     [int],
     adt(builtin,'Result',[adt(owner(resolved,'Byte'),'Byte',[]),string])), []).
rule(helper_byte_to_int, fixed_helper(byte_to_int,
     [adt(owner(resolved,'Byte'),'Byte',[])],
     int), []).
rule(helper_byte_chunk, fixed_helper(byte_chunk,
     [adt(builtin,'Vec',[adt(owner(resolved,'Byte'),'Byte',[])])],
     adt(owner(resolved,'ByteChunk'),'ByteChunk',[])), []).
rule(helper_byte_chunk_count, fixed_helper(byte_chunk_count,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[])],
     adt(owner(resolved,'ByteCount'),'ByteCount',[])), []).
rule(helper_byte_chunk_len, fixed_helper(byte_chunk_len,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[])],
     adt(owner(resolved,'ByteCount'),'ByteCount',[])), []).
rule(helper_byte_append, fixed_helper(byte_append,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),
      adt(owner(resolved,'ByteChunk'),'ByteChunk',[])],
     adt(owner(resolved,'ByteChunk'),'ByteChunk',[])), []).
rule(helper_byte_chunk_from_hex, fixed_helper(byte_chunk_from_hex,
     [string],
     adt(builtin,'Result',[adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),string])), []).
rule(helper_byte_chunk_to_visible_ascii_string, fixed_helper(byte_chunk_to_visible_ascii_string,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[])],
     adt(builtin,'Result',[string,string])), []).
rule(helper_byte_chunk_from_visible_ascii_string, fixed_helper(byte_chunk_from_visible_ascii_string,
     [string],
     adt(builtin,'Result',[adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),string])), []).
rule(helper_byte_take, fixed_helper(byte_take,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     adt(builtin,'Result',[adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),string])), []).
rule(helper_byte_drop, fixed_helper(byte_drop,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     adt(builtin,'Result',[adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),string])), []).
rule(helper_byte_view, fixed_helper(byte_view,
     [adt(owner(resolved,'ByteChunk'),'ByteChunk',[]),
      adt(owner(resolved,'ByteOffset'),'ByteOffset',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     adt(builtin,'Result',[adt(owner(resolved,'ByteView'),'ByteView',[]),string])), []).
rule(helper_byte_view_to_chunk, fixed_helper(byte_view_to_chunk,
     [adt(owner(resolved,'ByteView'),'ByteView',[])],
     adt(owner(resolved,'ByteChunk'),'ByteChunk',[])), []).
rule(helper_byte_view_count, fixed_helper(byte_view_count,
     [adt(owner(resolved,'ByteView'),'ByteView',[])],
     adt(owner(resolved,'ByteCount'),'ByteCount',[])), []).
rule(helper_byte_view_len, fixed_helper(byte_view_len,
     [adt(owner(resolved,'ByteView'),'ByteView',[])],
     adt(owner(resolved,'ByteCount'),'ByteCount',[])), []).
rule(helper_byte_view_take, fixed_helper(byte_view_take,
     [adt(owner(resolved,'ByteView'),'ByteView',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     adt(builtin,'Result',[adt(owner(resolved,'ByteView'),'ByteView',[]),string])), []).
rule(helper_byte_view_drop, fixed_helper(byte_view_drop,
     [adt(owner(resolved,'ByteView'),'ByteView',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     adt(builtin,'Result',[adt(owner(resolved,'ByteView'),'ByteView',[]),string])), []).
rule(helper_byte_view_slice, fixed_helper(byte_view_slice,
     [adt(owner(resolved,'ByteView'),'ByteView',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     adt(builtin,'Result',[adt(owner(resolved,'ByteView'),'ByteView',[]),string])), []).
rule(helper_byte_count, fixed_helper(byte_count,
     [int],
     adt(builtin,'Result',[adt(owner(resolved,'ByteCount'),'ByteCount',[]),string])), []).
rule(helper_byte_count_to_int, fixed_helper(byte_count_to_int,
     [adt(owner(resolved,'ByteCount'),'ByteCount',[])],
     int), []).
rule(helper_byte_offset, fixed_helper(byte_offset,
     [int],
     adt(builtin,'Result',[adt(owner(resolved,'ByteOffset'),'ByteOffset',[]),string])), []).
rule(helper_byte_offset_to_int, fixed_helper(byte_offset_to_int,
     [adt(owner(resolved,'ByteOffset'),'ByteOffset',[])],
     int), []).

% Collection queries extract item types from the operands, never from the
% scalar result. Only membership also checks a second (key) contribution.
rule(query_vec_len, query(vec_len,[adt(builtin,'Vec',[_])],[none],int), []).
rule(query_vec_empty, query(vec_is_empty,[adt(builtin,'Vec',[_])],[none],bool), []).
rule(query_list_empty, query(list_is_empty,[adt(builtin,'List',[_])],[none],bool), []).
rule(query_contains, query(dict_contains,[adt(builtin,'Dict',[K,V]),K],
     [adt(builtin,'Dict',[K,V]),K],bool), []).
rule(synth_query, synth(prelude,query(H,Ps),T,row([],[])), [query(H,Ps,_,T)]).
rule(selected_query_admit, unary_query_call(H,T,[_],true,R), [query(H,[T],[none],R)]).
rule(selected_query_refuse_excess, unary_query_call(H,T,[_,_|_],false,R), [query(H,[T],[none],R)]).

% Follow the path from an initializer or scrutinee to one binding. Payload
% positions include the complete argument spine so wrong arities cannot bind.
rule(bind_whole, binding_type(T,[],T), []).
rule(bind_field, binding_type(record(Fs),[field(K)|Ps],T),
     [select_field(Fs,K,U),binding_type(U,Ps,T)]).
rule(bind_payload, binding_type(B,[payload(V,Position)|Ps],T),
     [constructor_payloads(B,V,Ts),pattern_position(Ts,Position,U),binding_type(U,Ps,T)]).
rule(bind_singleton, binding_type(singleton(B,V),[payload(V,I)|Ps],T),
     [binding_type(B,[payload(V,I)|Ps],T)]).
rule(bind_source, source_payloads(adt(owner(resolved,I),I,Xs),V,descriptor(I,V,S,Bs,Ts),Us),
     [instantiate_all([S|Bs],[adt(owner(resolved,I),I,Xs)|Xs],Ts,Us)]).
rule(bind_source_singleton, source_payloads(singleton(B,V),V,D,Us), [source_payloads(B,V,D,Us)]).
rule(bind_source_set, source_payloads(finite_set(B,Vs),V,D,Us),
     [variant_member(V,Vs),source_payloads(B,V,D,Us)]).
rule(bind_only, pattern_position([T],only,T), []).
rule(bind_head, pattern_position([H,_],head,H), []).
rule(bind_tail, pattern_position([_,T],tail,T), []).

% The slot is a path inside the selected value, outermost field first.
% Carry provenance unchanged until a private signature would acquire a type.
% On a conflicting primitive result the inner argument can still be
% admitted. Neither the identity nor its consumer invokes a row.
rule(recover_parameter, recovered_argument(T,_,T,recovery,[],[]), []).
rule(publish_matching, publish_callback(exact,T,none,accepted,T), []).
rule(publish_annotated, publish_callback(exact,T,some(T),accepted,T), []).
rule(publish_incomplete, publish_callback(incompatible,_,none,rejected,none), []).
rule(publish_independent, publish_callback(incompatible,_,some(U),rejected,U), []).
rule(saved_clean, saved_invocation(accepted,fn([],none,_,Row),Row), []).
rule(saved_refused, saved_invocation(rejected,fn([],none,_,_),row([],[])), []).
rule(flow_alias, transport(alias,E,E), []).
rule(flow_member, transport(member(K),evidence(P,T,S),evidence([K|P],T,S)), []).
rule(flow_select, transport(select(K),evidence([K|P],T,S),evidence(P,T,S)), []).
rule(flow_destructure, transport(destructure,E,E), []).
rule(flow_match_binding, transport(match_binding,E,E), []).
rule(flow_block, transport(block,E,E), []).
rule(flow_conditional, transport(conditional,E,E), []).
rule(flow_arm, transport(arm,E,E), []).
rule(flow_wrapper, transport(wrapper,E,E), []).
rule(flow_constraint, constraint(evidence([],T,accepted),T), []).
% A transparent initializer carries a resolved declaration, not its type.
rule(callback_binding_reference, callback_binding(direct(D),unannotated,D), []).
rule(callback_binding_alias, callback_binding(local(D),unannotated,D), []).
rule(callback_direct, transport(callback(direct),E,E), [constraint(E,_)]).
rule(callback_local, transport(callback(local),E,E), [constraint(E,_)]).
rule(flow_parameter, transport(parameter,E,E), [constraint(E,_)]).
rule(flow_caller, transport(caller,E,E), [constraint(E,_)]).
rule(flow_return, transport(result,E,E), [constraint(E,_)]).

% Local argument admission cannot commit an incomplete explicit instance.
rule(private_explicit_scalar, explicit_scalar(Bs,Types,Templates,Args,Result),
     [instantiate_all(Bs,Types,Templates,[Result|Params]),fixed_arguments(Params,Args)]).

rule(uncommitted_result, producer(uncommitted,T,evidence([],T,rejected)), []).
rule(rejected_only, refused_inputs([evidence([],_,rejected)]), []).
rule(rejected_more, refused_inputs([evidence([],_,rejected)|Rest]), [refused_inputs(Rest)]).

% Joins have no clean witness only when all branches refuse the selected slot.
rule(clean_alternatives, alternatives([E|Rest],E),
     [constraint(E,_),same_witnesses(Rest,E)]).
rule(reject_alternatives, alternatives([E|Rest],E),
     [refused_inputs([E|Rest]),same_witnesses(Rest,E)]).
rule(same_end, same_witnesses([],_), []).
rule(same_next, same_witnesses([E|Rest],E), [same_witnesses(Rest,E)]).

% A success payload is not the whole Result or a record field of the same name.
rule(flow_ok, transport(ok,evidence(P,T,S),evidence([payload(ok)|P],T,S)), []).
rule(flow_err, transport(err,evidence(P,T,S),evidence([payload(err)|P],T,S)), []).
% Variant resolution determines the position before transport. A payload
% step is distinct from a field, including one named head or tail.
rule(flow_pack, transport(pack(K),evidence(P,T,S),evidence([payload(K)|P],T,S)), []).
rule(flow_unpack, transport(unpack(K),evidence([payload(K)|P],T,S),evidence(P,T,S)), []).
rule(flow_try, transport(try,evidence([payload(ok)|P],T,S),evidence(P,T,S)), []).

% Closed sinks contribute no constraints beyond the independent callers.
% A blocked member supplies no type. A clean sibling, if present, must
% agree with the independent caller in the same position.
rule(aggregate_only, partial_members([blocked]), []).
rule(aggregate_first, partial_members([blocked,E]), [constraint(E,_)]).
rule(aggregate_second, partial_members([E,blocked]), [constraint(E,_)]).
rule(aggregate_unresolved, aggregate_context(_,Es,[],none), [partial_members(Es)]).
rule(aggregate_independent, aggregate_context(Shape,Es,[Cs],T),
     [partial_members(Es),complete_members(Es,Cs,Ts),aggregate_type(Shape,Ts,T)]).
rule(member_blocked, complete_members([blocked|Es],[C|Cs],[T|Ts]),
     [constraint(C,T),complete_members(Es,Cs,Ts)]).
rule(member_clean, complete_members([E|Es],[E|Cs],[T|Ts]),
     [constraint(E,T),complete_members(Es,Cs,Ts)]).
rule(members_complete, complete_members([],[],[]), []).
rule(aggregate_vec, aggregate_type(vec,[T],adt(builtin,'Vec',[T])), []).
rule(aggregate_dict, aggregate_type(dict,[K,V],adt(builtin,'Dict',[K,V])), []).
rule(aggregate_some, aggregate_type(some,[T],singleton(adt(builtin,'Option',[T]),'Some')), []).
rule(aggregate_variant, aggregate_type(variant(Id,V),Ts,singleton(adt(owner(resolved,Id),Id,Ts),V)), []).

rule(joint_unresolved, joint_context([],none), []).
rule(joint_witness, joint_context([E|Rest],T), [constraint(E,T),same_witnesses(Rest,E)]).

% Only independent callers can determine a rejected wrapper's result.
rule(wrapper_unresolved, wrapper_result(evidence([],_,rejected),[],none), []).
rule(wrapper_context, wrapper_result(evidence([],_,rejected),[E|Rest],T),
     [constraint(E,T),same_witnesses(Rest,E)]).

% Ordinary prelude schemes in prelude-helpers.md, Helper Signatures.
% The second argument is declaration order, not first occurrence.
rule(scheme_vec_push, generic_helper(vec_push,[A],
     [adt(builtin,'Vec',[A]),A],adt(builtin,'Vec',[A])), []).
rule(scheme_vec_concat, generic_helper(vec_concat,[A],
     [adt(builtin,'Vec',[A]),adt(builtin,'Vec',[A])],adt(builtin,'Vec',[A])), []).
rule(scheme_vec_map, generic_helper(vec_map,[Item,A],
     [adt(builtin,'Vec',[Item]),fn([Item],none,A,row([],[]))],adt(builtin,'Vec',[A])), []).
rule(scheme_vec_filter, generic_helper(vec_filter,[A],
     [adt(builtin,'Vec',[A]),fn([A],none,bool,row([],[]))],adt(builtin,'Vec',[A])), []).
rule(scheme_vec_fold, generic_helper(vec_fold,[A,B],
     [adt(builtin,'Vec',[A]),B,fn([B,A],none,B,row([],[]))],B), []).
rule(scheme_vec_try_map, generic_helper(vec_try_map,[Item,A,E],
     [adt(builtin,'Vec',[Item]),fn([Item],none,adt(builtin,'Result',[A,E]),row([],[]))],adt(builtin,'Result',[adt(builtin,'Vec',[A]),E])), []).
rule(scheme_vec_try_map_with, generic_helper(vec_try_map_with,[C,Item,A,E],
     [C,adt(builtin,'Vec',[Item]),fn([C,Item],none,adt(builtin,'Result',[A,E]),row([],[]))],adt(builtin,'Result',[adt(builtin,'Vec',[A]),E])), []).
rule(scheme_list_nil, generic_helper(list_nil,[A],
     [],adt(builtin,'List',[A])), []).
rule(scheme_list_cons, generic_helper(list_cons,[A],
     [A,adt(builtin,'List',[A])],adt(builtin,'List',[A])), []).
rule(scheme_list_fold, generic_helper(list_fold,[Item,B],
     [adt(builtin,'List',[Item]),B,fn([B,Item],none,B,row([],[]))],B), []).
rule(scheme_list_reverse, generic_helper(list_reverse,[A],
     [adt(builtin,'List',[A])],adt(builtin,'List',[A])), []).
rule(scheme_list_map, generic_helper(list_map,[Item,A],
     [adt(builtin,'List',[Item]),fn([Item],none,A,row([],[]))],adt(builtin,'List',[A])), []).
rule(scheme_list_filter, generic_helper(list_filter,[A],
     [adt(builtin,'List',[A]),fn([A],none,bool,row([],[]))],adt(builtin,'List',[A])), []).
rule(scheme_list_try_map, generic_helper(list_try_map,[Item,A,E],
     [adt(builtin,'List',[Item]),fn([Item],none,adt(builtin,'Result',[A,E]),row([],[]))],adt(builtin,'Result',[adt(builtin,'List',[A]),E])), []).
rule(scheme_dict_get, generic_helper(dict_get,[K,V],
     [adt(builtin,'Dict',[K,V]),K],adt(builtin,'Option',[V])), []).
rule(scheme_dict_insert, generic_helper(dict_insert,[K,V],
     [adt(builtin,'Dict',[K,V]),K,V],adt(builtin,'Dict',[K,V])), []).
rule(scheme_dict_remove, generic_helper(dict_remove,[K,V],
     [adt(builtin,'Dict',[K,V]),K],adt(builtin,'Dict',[K,V])), []).
rule(scheme_dict_map, generic_helper(dict_map,[K,V,A],
     [adt(builtin,'Dict',[K,V]),fn([K,V],none,A,row([],[]))],adt(builtin,'Dict',[K,A])), []).
rule(scheme_dict_map_with, generic_helper(dict_map_with,[C,K,V,A],
     [C,adt(builtin,'Dict',[K,V]),fn([C,K,V],none,A,row([],[]))],adt(builtin,'Dict',[K,A])), []).
rule(scheme_dict_filter, generic_helper(dict_filter,[K,V],
     [adt(builtin,'Dict',[K,V]),fn([K,V],none,bool,row([],[]))],adt(builtin,'Dict',[K,V])), []).
rule(scheme_dict_filter_with, generic_helper(dict_filter_with,[C,K,V],
     [C,adt(builtin,'Dict',[K,V]),fn([C,K,V],none,bool,row([],[]))],adt(builtin,'Dict',[K,V])), []).
rule(scheme_dict_fold, generic_helper(dict_fold,[K,V,A],
     [adt(builtin,'Dict',[K,V]),A,fn([A,K,V],none,A,row([],[]))],A), []).
rule(scheme_dict_fold_with, generic_helper(dict_fold_with,[C,K,V,A],
     [C,adt(builtin,'Dict',[K,V]),A,fn([C,A,K,V],none,A,row([],[]))],A), []).
rule(scheme_dict_try_map, generic_helper(dict_try_map,[K,V,A,E],
     [adt(builtin,'Dict',[K,V]),fn([K,V],none,adt(builtin,'Result',[A,E]),row([],[]))],adt(builtin,'Result',[adt(builtin,'Dict',[K,A]),E])), []).
rule(scheme_dict_try_map_with, generic_helper(dict_try_map_with,[C,K,V,A,E],
     [C,adt(builtin,'Dict',[K,V]),fn([C,K,V],none,adt(builtin,'Result',[A,E]),row([],[]))],adt(builtin,'Result',[adt(builtin,'Dict',[K,A]),E])), []).
rule(scheme_option_map, generic_helper(option_map,[A,B],
     [adt(builtin,'Option',[A]),fn([A],none,B,row([],[]))],adt(builtin,'Option',[B])), []).
rule(scheme_option_and_then, generic_helper(option_and_then,[A,B],
     [adt(builtin,'Option',[A]),fn([A],none,adt(builtin,'Option',[B]),row([],[]))],adt(builtin,'Option',[B])), []).
rule(scheme_option_unwrap_or, generic_helper(option_unwrap_or,[A],
     [adt(builtin,'Option',[A]),A],A), []).
rule(scheme_result_map, generic_helper(result_map,[A,B,E],
     [adt(builtin,'Result',[A,E]),fn([A],none,B,row([],[]))],adt(builtin,'Result',[B,E])), []).
rule(scheme_result_map_err, generic_helper(result_map_err,[A,E,F],
     [adt(builtin,'Result',[A,E]),fn([E],none,F,row([],[]))],adt(builtin,'Result',[A,F])), []).
rule(scheme_result_and_then, generic_helper(result_and_then,[A,B,E],
     [adt(builtin,'Result',[A,E]),fn([A],none,adt(builtin,'Result',[B,E]),row([],[]))],adt(builtin,'Result',[B,E])), []).

% Types: ordinary operator results on completed operands. Numeric promotion
% is local to the operator, not a change to assignability.
rule(synth_perform, synth(operation(E,Name,Ps,T),perform(Name,As),T,row([ref(nominal,E)],[])),
     [fixed_arguments(Ps,As)]).
rule(perform_result, perform_result(operation(E,_,_,T),T,row([ref(nominal,E)],[])), []).

% An arm can affect a binding only through the same stable root.
% A constructor arm on a directly selected stable root contributes only
% its own tag, within the domain already present at that binding.
rule(arm_base_constructor, arm_constructor(adt(O,N,Args),_,adt(O,N,Args)), []).
rule(arm_singleton_constructor, arm_constructor(singleton(B,V),V,B), []).
rule(arm_set_constructor, arm_constructor(finite_set(B,Vs),V,B), [variant_member(V,Vs)]).
% The match's ordered constructor prefix has at least one admitted
% tag. Both masks refer to the same canonical declaration universe.
rule(arm_residual_variants, arm_residual(B,Tags,Feasible,Covered,T),
     [mask_union(Covered,Feasible,Feasible),selected_tags(Tags,Covered,[_|_],_),
      residual(Feasible,Covered,Rest),selected_tags(Tags,Rest,Vs,no),union_type(no,B,Vs,T)]).
rule(arm_temporary_field, arm_temporary_field(T,T), []).
rule(arm_field_diverges, disjoint_field_paths([A|_],[B|_]), [distinct_field_labels(A,B)]).
rule(arm_field_descends, disjoint_field_paths([K|As],[K|Bs]), [disjoint_field_paths(As,Bs)]).
rule(arm_unchanged_empty, arm_unchanged([]), []).
rule(arm_unchanged_distinct, arm_unchanged([distinct|Roots]), [arm_unchanged(Roots)]).

rule(hole_required, hole_context(required(T),T), []).
rule(hole_discarded, hole_context(discarded,none), []).

% Fixed source call arity does not depend on argument types or substitution.
rule(fixed_call_missing_argument, fixed_arity_refusal([_|_],[]), []).
rule(fixed_call_extra_argument, fixed_arity_refusal([],[_|_]), []).
rule(fixed_call_argument_prefix, fixed_arity_refusal([_|Ps],[_|As]),
     [fixed_arity_refusal(Ps,As)]).

% The resolved pipeline shares invocation typing with a named call.
rule(pipeline_insert_first, pipeline_arguments(Left,Written,[Left|Written]), []).
rule(pipeline_refuse_expression, pipeline_target_refusal(expression), []).
rule(pipeline_refuse_indirect_call, pipeline_target_refusal(call(other)), []).

rule(op_not, operator(prefix('Not'),[bool],_,bool), []).
rule(op_complement, operator(prefix('BitwiseNot'),[int],_,int), []).
rule(op_negate, operator(prefix('Negate'),[A],_,T), [same_numeric_operands([A],T)]).
rule(op_arithmetic, operator(binary(Op),[A,B],_,T),
     [operator_family(Op,arithmetic),same_numeric_operands([A,B],T)]).
rule(op_ordering, operator(binary(Op),[A,B],_,bool),
     [operator_family(Op,ordering),same_numeric_operands([A,B],_)]).
rule(op_integer, operator(binary(Op),[int,int],_,int), [operator_family(Op,bitwise)]).
rule(op_boolean, operator(binary(Op),[bool,bool],_,bool), [operator_family(Op,logical)]).
rule(op_equality, operator(binary(Op),[A,B],_,bool),
     [operator_family(Op,equality),equality_operands(A,B)]).

rule(op_arithmetic_context_refusal, numeric_operand_refusal(binary(Op),float,int,float),
     [operator_family(Op,arithmetic)]).
rule(op_ordering_context_refusal, numeric_operand_refusal(binary(Op),float,int,float),
     [operator_family(Op,ordering)]).

% Compatible equality values have a common shape. Compare nominal identities
% before arguments; refinement tags constrain neither operand of equality.
rule(equality_scalar, equality_operands(T,T), [equality_primitive(T)]).
rule(equality_rigid, equality_operands(rigid(B,N),rigid(B,N)), []).
rule(equality_record, equality_operands(record(As),record(Bs)), [equality_fields(As,Bs)]).
rule(equality_nominal, equality_operands(A,B),
     [equality_base(A,Owner,N,As),equality_base(B,Owner,N,Bs),equality_args(Owner,N,As,Bs)]).
rule(equality_named_base, equality_base(adt(O,N,As),O,N,As), []).
rule(equality_singleton_base, equality_base(singleton(adt(O,N,As),_),O,N,As), []).
rule(equality_set_base, equality_base(finite_set(adt(O,N,As),_),O,N,As), []).
rule(equality_exact_args, equality_args(_,_,As,As), []).
rule(equality_builtin_args, equality_args(builtin,N,As,Bs),
     [equality_builtin_variances(N,Vs),equality_parameter_args(Vs,As,Bs)]).
rule(equality_source_args, equality_args(owner(resolved,N),N,As,Bs),
     [source_classes(N,Vs),equality_parameter_args(Vs,As,Bs)]).
rule(equality_option, equality_builtin_variances('Option',[covariant]), []).
rule(equality_list, equality_builtin_variances('List',[covariant]), []).
rule(equality_vec, equality_builtin_variances('Vec',[covariant]), []).
rule(equality_dict, equality_builtin_variances('Dict',[covariant,covariant]), []).
rule(equality_result, equality_builtin_variances('Result',[covariant,covariant]), []).
rule(equality_parameters_empty, equality_parameter_args([],[],[]), []).
rule(equality_parameters_exact, equality_parameter_args([_|Vs],[A|As],[A|Bs]),
     [equality_parameter_args(Vs,As,Bs)]).
rule(equality_parameters_covariant, equality_parameter_args([covariant|Vs],[A|As],[B|Bs]),
     [equality_operands(A,B),equality_parameter_args(Vs,As,Bs)]).
rule(equality_fields_empty, equality_fields([],[]), []).
rule(equality_fields_exact, equality_fields([K-A|As],[K-A|Bs]), [equality_fields(As,Bs)]).
rule(equality_fields_compatible, equality_fields([K-A|As],[K-B|Bs]),
     [equality_operands(A,B),equality_fields(As,Bs)]).

% The result rules do not admit an application. Shift counts have a
% literal-only guard; division and remainder inspect a constant expression.
rule(op_shift_left_literal, literal_operator_operand('ShiftLeft',N), [shift_count(N)]).
rule(op_shift_right_literal, literal_operator_operand('ShiftRight',N), [shift_count(N)]).
rule(op_shift_right_logical_literal, literal_operator_operand('ShiftRightLogical',N), [shift_count(N)]).
rule(constant_int_literal, constant_int(integer(N),N), []).
rule(constant_int_prefix, constant_int(prefix(Op,E),V),
     [constant_int(E,N),int_prefix_value(Op,N,V)]).
rule(constant_int_binary, constant_int(binary(Op,A,B),V),
     [constant_int(A,L),constant_int(B,R),int_binary_value(Op,L,R,V)]).
rule(int_negate, int_prefix_value('Negate',N,V), [signed64(-N,V)]).
rule(int_complement, int_prefix_value('BitwiseNot',N,V), [signed64(\N,V)]).
rule(int_add, int_binary_value('Add',L,R,V), [signed64(L+R,V)]).
rule(int_subtract, int_binary_value('Subtract',L,R,V), [signed64(L-R,V)]).
rule(int_multiply, int_binary_value('Multiply',L,R,V), [signed64(L*R,V)]).
rule(int_divide, int_binary_value('Divide',L,R,V), [nonzero_integer(R),signed64(L//R,V)]).
rule(int_remainder, int_binary_value('Remainder',L,R,V), [nonzero_integer(R),signed64(L rem R,V)]).
rule(int_bitwise_and, int_binary_value('BitwiseAnd',L,R,V), [signed64(L /\ R,V)]).
rule(int_bitwise_or, int_binary_value('BitwiseOr',L,R,V), [signed64(L \/ R,V)]).
rule(int_bitwise_xor, int_binary_value('BitwiseXor',L,R,V), [signed64(xor(L,R),V)]).
rule(int_shift_left, int_binary_value('ShiftLeft',L,R,V), [shift_count(R),signed64(L<<R,V)]).
rule(int_shift_right, int_binary_value('ShiftRight',L,R,V), [shift_count(R),signed64(L>>R,V)]).
rule(int_shift_right_logical, int_binary_value('ShiftRightLogical',L,R,V),
     [shift_count(R),signed64((L mod 18446744073709551616)>>R,V)]).
rule(divisor_divide, divisor_operator('Divide'), []).
rule(divisor_remainder, divisor_operator('Remainder'), []).
rule(divisor_nonzero, divisor_admission(Op,E),
     [divisor_operator(Op),constant_int(E,N),nonzero_integer(N)]).
rule(divisor_no_value, divisor_admission(Op,E), [divisor_operator(Op),no_constant_int(E)]).
rule(divisor_zero, divisor_refusal(Op,E), [divisor_operator(Op),constant_int(E,0)]).
rule(refuse_argument_statement, refused_argument_prefix([refused,_|_]), []).
rule(refuse_argument_prefix, refused_argument_prefix([unexamined|Lines]),
     [refused_argument_prefix(Lines)]).

% The same-type judgment neither widens an operand nor takes a result hint.
rule(numeric_int_unary, same_numeric_operands([int],int), []).
rule(numeric_int_binary, same_numeric_operands([int,int],int), []).
rule(numeric_float_unary, same_numeric_operands([float],float), []).
rule(numeric_float_binary, same_numeric_operands([float,float],float), []).
rule(operator_add, operator_family('Add',arithmetic), []).
rule(operator_subtract, operator_family('Subtract',arithmetic), []).
rule(operator_multiply, operator_family('Multiply',arithmetic), []).
rule(operator_divide, operator_family('Divide',arithmetic), []).
rule(operator_less, operator_family('Less',ordering), []).
rule(operator_less_equal, operator_family('LessEqual',ordering), []).
rule(operator_greater, operator_family('Greater',ordering), []).
rule(operator_greater_equal, operator_family('GreaterEqual',ordering), []).
rule(operator_bitwise_or, operator_family('BitwiseOr',bitwise), []).
rule(operator_bitwise_xor, operator_family('BitwiseXor',bitwise), []).
rule(operator_bitwise_and, operator_family('BitwiseAnd',bitwise), []).
rule(operator_shift_left, operator_family('ShiftLeft',bitwise), []).
rule(operator_shift_right, operator_family('ShiftRight',bitwise), []).
rule(operator_shift_right_logical, operator_family('ShiftRightLogical',bitwise), []).
rule(operator_remainder, operator_family('Remainder',bitwise), []).
rule(operator_or, operator_family('Or',logical), []).
rule(operator_and, operator_family('And',logical), []).
rule(operator_equal, operator_family('Equal',equality), []).
rule(operator_not_equal, operator_family('NotEqual',equality), []).

% An expected State sets the stored type; otherwise infer from the initial
% value, forgetting a constructor tag but keeping its nominal arguments.
rule(provider_state_context,
     provider_state_types(some(Item),_,Item,State,[concurrency]),
     [provider_state_type(Item,State)]).
rule(provider_state_inferred,
     provider_state_types(none,value(Item),Item,State,[concurrency]),
     [provider_state_type(Item,State)]).
rule(provider_state_variant,
     provider_state_types(none,variant(Base),Base,State,[concurrency]),
     [provider_state_type(Base,State)]).
rule(provider_state_nominal,
     provider_state_type(Item,adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[Item])), []).

% A closed cell supplies T and the callback's returned record supplies R.
% The callback is checked against a pure replacement/result function type.
rule(provider_update_callback_result,
     provider_update_types(Cell,C,fn(_,_,record(Fields),_),[Cell,C,Required],R,[concurrency]),
     [provider_state_type(T,Cell),select_field(Fields,result,R),provider_update_callback(T,C,R,Required)]).
rule(provider_update_callback,
     provider_update_callback(T,C,R,fn([T,C],none,record([result-R,state-T]),row([],[]))), []).

% Effects: fold from the body outward in written outermost-first order.
% Removed is the one-bit mask for the entry's selected nominal effect.
% Every line contributes effects, including cleanup. Only a final expression
% contributes a result; a final declaration or cleanup leaves Unit.
rule(handler_block_empty, handler_block(Zero,[],unit,Zero), []).
rule(handler_block_result, handler_block(_,[line(expr,T,Labels)],T,Labels), []).
rule(handler_block_statement, handler_block(_,[line(statement,_,Labels)],unit,Labels), []).
rule(handler_block_union, handler_block(Zero,[line(_,_,Here),Next|Lines],T,All),
     [handler_block(Zero,[Next|Lines],T,Later),mask_union(Here,Later,All)]).

rule(handler_conditional, handler_conditional(body(C,CE),body(A,AE),body(B,BE),T,All),
     [synth([],conditional([C],[A],B),T,row([],[])),
      mask_union(AE,BE,Branches),mask_union(CE,Branches,All)]).

rule(handler_context_arguments, handler_arguments(Ps,As), [fixed_arguments(Ps,As)]).
rule(handle_preserves_result, handle_result(Entries,body(T,Body),T,Remaining),
     [handler_row(Entries,Body,Remaining)]).
rule(handler_row_body, handler_row([],Body,Body), []).
rule(handler_row_entry, handler_row([entry(Removed,Arguments,Declared)|Entries],Body,Outer),
     [handler_row(Entries,Body,Inner),residual(Inner,Removed,Rest),
      mask_union(Arguments,Rest,WithArgs),mask_union(WithArgs,Declared,Outer)]).
