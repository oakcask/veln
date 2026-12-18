:- module(type_terms, [type_term/1, core_term/1, modeled_feature/1, modeled_type/1, modeled_template/2, builtin_labels/1, scoped_comparable/3, variant_base/2, integer_prefix/1, integer_binary/1]).
:- use_module(library(ordsets)).

% Shape checks for resolved, ground inputs. A well-formed representation
% alone does not put a type in the domain of the assignment rules.
owner(builtin).
owner(owner(Package, Module)) :- atom(Package), atom(Module).

core_term(ref(Owner, Definition)) :- owner(Owner), atom(Definition).

primitive(int).
primitive(string).
primitive(unit).
primitive(bool).
primitive(float).

type_term(T) :- primitive(T).
type_term(adt(Owner, Name, Args)) :-
    owner(Owner), atom(Name), is_list(Args), maplist(type_term, Args).
type_term(rigid(Binder, Name)) :- core_term(Binder), atom(Name).
type_term(singleton(Base, Variant)) :- Base = adt(_, _, _), type_term(Base), atom(Variant).
type_term(finite_set(Base, Variants)) :-
    Base = adt(_, _, _), type_term(Base), Variants = [_, _ | _],
    is_ordset(Variants), maplist(atom, Variants).
type_term(record(Fields)) :-
    is_list(Fields), maplist(field, Fields, Names), is_ordset(Names).
type_term(fn(Params, Variadic, Return, row(Labels, Variables))) :-
    is_list(Params), maplist(type_term, Params), variadic(Variadic), type_term(Return),
    is_ordset(Labels), maplist(effect_term, Labels),
    is_ordset(Variables), maplist(row_variable, Variables).

effect_term(ref(nominal,Identity)) :- atom(Identity), Identity \== ''.
effect_term(Label) :- core_term(Label).

field(Name-Type, Name) :- atom(Name), type_term(Type).
variadic(none).
variadic(some(Type)) :- type_term(Type).
row_variable(effect_var(Binder, Name)) :- core_term(Binder), atom(Name).

% Closed universe for the sample relation. Check both operands before
% reflexivity, including all nested arguments of compiler-owned Option.
modeled_feature(primitive(int)).
modeled_feature(primitive(string)).
modeled_feature(primitive(unit)).
modeled_feature(finite(adt(owner(demo, states), 'State', []), ['Closed', 'Ready'])).
modeled_feature(finite(adt(owner(demo, states), 'Signal', []), ['Amber','Green','Red'])).
modeled_feature(covariant(builtin, 'Option')).
modeled_feature(immutable(N,1)) :- memberchk(N,['Option','List','Vec']).
modeled_feature(immutable(N,2)) :- memberchk(N,['Result','Dict']).
modeled_feature(pure_state_function).
modeled_feature(effect_rows).
modeled_feature(fixed_runtime([string,concat])).
modeled_feature(fixed_runtime([task,join_error_is_cancelled])).
modeled_feature(fixed_runtime([process,Name])) :- memberchk(Name,[args,env,cwd,exit]).
modeled_feature(fixed_runtime([stdio,Name])) :- memberchk(Name,[print,println,eprint,eprintln]).
modeled_feature(fixed_runtime([time,Name])) :-
    memberchk(Name,[monotonic_ms,wall_time,timeout_ms,deadline_after_ms,deadline_at_ms,wait_until,
                    cancel_owner,cancel_token_from,cancel,is_cancelled,wait_until_cancellable]).
modeled_feature(target(application)).
modeled_feature(target(local(K,H))) :- atom(K), atom(H).
modeled_feature(target(helper(H))) :- atom(H).
modeled_feature(target(runtime([A,B|Names]))) :- maplist(atom,[A,B|Names]).
modeled_feature(target(direct(H))) :- atom(H).
modeled_feature(target(imported(H))) :- atom(H).
modeled_feature(target(public_alias(H))) :- atom(H).
modeled_feature(target(selected_variant(V))) :- atom(V).
modeled_feature(target(variant(B,V))) :- atom(B), atom(V).
modeled_feature(literal(Form)) :- primitive(Form).
modeled_feature(literal_operator(Op)) :-
    memberchk(Op,['ShiftLeft','ShiftRight','ShiftRightLogical']).
modeled_feature(divisor(Op,E)) :-
    memberchk(Op,['Divide','Remainder']), integer_expression(E).
modeled_feature(integer_expression(E)) :- integer_expression(E).
modeled_feature(operator(Op,As,Hint)) :-
    memberchk(Hint,[ordinary,float]), operator_arity(Op,N), length(As,N), maplist(type_term,As).
modeled_feature(wrapper_result(T)) :- ( T == none -> true ; primitive(T) ).
modeled_feature(aggregate(vec,[_])).
modeled_feature(aggregate(dict,[_,_])).
modeled_feature(aggregate(some,[_])).
modeled_feature(aggregate(variant(Id,V),[_,_])) :- atom(Id), atom(V).
modeled_feature(evidence(P,T,S)) :-
    is_list(P), length(P,N), N =< 8, maplist(evidence_step,P), primitive(T),
    memberchk(S,[accepted,rejected,recovery]).
modeled_feature(body(empty)).
modeled_feature(body(value(T))) :- type_term(T).
modeled_feature(source_masks(B,Tags,Ms)) :-
    B = adt(owner(_,_),_,_), type_term(B), Tags = [_,_|_], is_ordset(Tags),
    maplist(atom,Tags), Ms = [_|_], maplist(source_mask(Tags),Ms).
modeled_feature(guards(Cs)) :- maplist(primitive,Cs).
modeled_feature(conditional(Cs,Ts)) :- modeled_feature(guards(Cs)), modeled_feature(elements(Ts)).
modeled_feature(contextual_elements(Ts,T)) :-
    ( variant_base(T,adt(_,_,Args)), maplist(stable_element,Args) ->
        maplist(same_arguments(Args),Ts)
    ; modeled_feature(elements([T|Ts])) ).
modeled_feature(contributed_inputs([A,B|Ts])) :-
    maplist(bound_contribution,[A,B|Ts]),
    % Generic source arguments require exact-argument admission even when
    % two instantiations are assignable. This fragment does not decide it.
    \+ sub_term(adt(owner(resolved,_),_,[_|_]),[A,B|Ts]).
modeled_feature(elements(Ts)) :- maplist(primitive,Ts).
modeled_feature(elements([T|Ts])) :- stable_element(T), maplist(=(T),Ts).
modeled_feature(elements([T|Ts])) :-
    variant_base(T,B), modeled_feature(constructor(B)), B = adt(_,_,Args),
    maplist(stable_element,Args), maplist(binary_contribution(B),[T|Ts]).
modeled_feature(record_assignment(Fs,Rs)) :- maplist(comparable_field(Fs),Rs).
modeled_feature(fields([F|Fs])) :- type_term(record([F|Fs])).
modeled_feature(field(Fs)) :- type_term(record(Fs)).
modeled_feature(template(B,T)) :- B = rigid(_,_), modeled_template(B,T).
modeled_feature(callback_bounds(Bs)) :- is_list(Bs), maplist(callback_bits,Bs).
modeled_feature(ordered(Bs,Xs,Ts)) :-
    Bs = [_|_], same_length(Bs,Xs), maplist(type_term,Xs),
    maplist(rigid_name,Bs,Ns), sort(Ns,Unique), same_length(Ns,Unique),
    maplist(modeled_template(Bs),Ts).
modeled_feature(payloads(As,Ts)) :- maplist(comparable_type,As,Ts).
modeled_feature(inferred_declaration(builtin('Some'))).
modeled_feature(inferred_declaration(source(Id,V,Bs,Ps))) :-
    atom(Id), atom(V), Bs = [_|_], maplist(type_term,Bs),
    msort(Bs,Sorted), sort(Bs,Sorted), msort(Ps,Sorted).
modeled_feature(constructor(adt(builtin,Name,[_]))) :- memberchk(Name,['List','Option']).
modeled_feature(constructor(adt(builtin,'Result',[_,_]))).
modeled_feature(projection(R)) :- type_term(R).
modeled_feature(propagation_scope).
modeled_feature(propagate(E,F)) :- type_term(E), type_term(F), comparable_type(E,F).
modeled_feature(selection(Fn,Target)) :-
    modeled_feature(declared(Fn)), modeled_feature(declared(Target)), comparable_type(Fn,Target).
modeled_feature(published_value(T)) :- type_term(T), \+ sub_term(rigid(_,_),T).
modeled_feature(declared(T)) :- T = fn(_,_,_,Row), type_term(T), modeled_feature(invocation_row(Row)).
modeled_feature(scheme(B,Ts,Row)) :-
    modeled_feature(invocation_row(Row)), maplist(modeled_template(B),Ts).
modeled_feature(source_payloads(adt(owner(resolved,I),I,Xs),descriptor(Id,V,S,Bs,Ts))) :-
    atom(I), atom(Id), atom(V), is_list(Bs), is_list(Ts), maplist(type_term,Ts),
    modeled_feature(ordered([S|Bs],[adt(owner(resolved,I),I,Xs)|Xs],Ts)).
modeled_feature(binding_path(T,Ps)) :- type_term(T), is_list(Ps), maplist(binding_step,Ps).
modeled_feature(local(T)) :- type_term(T).
modeled_feature(local_context(A,T)) :- comparable_type(A,T).
modeled_feature(variadic(T)) :- type_term(T).
modeled_feature(receiver_list_selection(Kind)) :-
    memberchk(Kind,[select_many_priority,select_many_timeout,select_many_timeout_result,select_many_timeout_cancellable]).
modeled_feature(receiver_pair_selection(Kind)) :-
    memberchk(Kind,[select,select_priority,select_timeout,select_result,select_priority_result,
                   select_timeout_result,select_timeout_cancellable]).
modeled_feature(fixed_helpers).
modeled_feature(generic_helpers).
modeled_feature(collection_queries).
modeled_feature(direct(Params,Result,Args)) :-
    modeled_feature(scoped_direct(none,Params,Result,Args)).
modeled_feature(scoped_direct(S,Params,Result,Args)) :-
    call_parameters(Params), type_term(Result), comparable_arguments(S,Params,Args).
modeled_feature(invocation_row(row(Labels,[]))) :- maplist(builtin_effect,Labels).
modeled_feature(direct(Params,Result,Args,Row)) :-
    Row = row(Labels,[]), maplist(invocation_effect,Labels), modeled_feature(direct(Params,Result,Args)).
modeled_feature(source(Name)) :- member(Name,['Producer','Consumer','Fixed','Ignored','Twice']).

bound_contribution(T) :- T = record(_), type_term(T).
bound_contribution(T) :- T = fn(_,_,_,_), type_term(T).

builtin_labels([stdio,fs,net,db,time,random,process,concurrency]).
builtin_effect(ref(builtin,Name)) :- builtin_labels(Labels), memberchk(Name,Labels).
invocation_effect(E) :- builtin_effect(E).
invocation_effect(ref(nominal,Identity)) :- atom(Identity), Identity \== ''.
callback_bits(bound(A,P)) :- builtin_labels(Labels), same_length(Labels,A), same_length(A,P),
    append(A,P,Bits), forall(member(Bit,Bits),memberchk(Bit,[yes,no])).

call_parameters([]).
call_parameters([rest(T)]) :- type_term(T).
call_parameters([T|Ts]) :- type_term(T), call_parameters(Ts).

comparable_arguments(_,_,[]).
comparable_arguments(S,[],[_|Args]) :- comparable_arguments(S,[],Args).
comparable_arguments(S,[P|Ps],[arg(A,_)|Args]) :-
    ( P = rest(T) -> Tail = [P] ; P = T, Tail = Ps ),
    scoped_comparable(S,A,T),
    comparable_arguments(S,Tail,Args).

% This gate decides scope only. A missing field is a modeled failure;
% its absence must be detected by required_fields, not hidden here.
comparable_field(Fs,K-T) :-
    ( memberchk(K-A,Fs) -> comparable_type(A,T) ; true ).
comparable_type(A,T) :- scoped_comparable(none,A,T).

scoped_comparable(S,A,T) :-
    ( A == T -> true
    ; primitive(A), primitive(T) -> true
    ; A = record(Fs), T = record(Rs) -> maplist(scoped_field(S,Fs),Rs)
    ; A = fn(P,V,R,X), T = fn(Q,W,U,Y) ->
        modeled_feature(invocation_row(X)), modeled_feature(invocation_row(Y)),
        comparable_callback(S,P,V,R,Q,W,U)
    ; variant_pair(S,A,T) ).

scoped_field(S,Fs,K-T) :-
    ( memberchk(K-A,Fs) -> scoped_comparable(S,A,T) ; true ).

% Arity and rest-shape disagreements are modeled refusals, not missing
% metadata. For matching shapes, inspect the same direction as inputs/2.
comparable_callback(S,P,V,R,Q,W,U) :-
    ( same_length(P,Q), functor(V,K,N), functor(W,K,N) ->
        maplist(scoped_comparable(S),Q,P), scoped_comparable(S,R,U),
        ( W = some(T) -> V = some(A), scoped_comparable(S,T,A) ; true )
    ; true ).

% Identical arguments need no variance information. A normalized proper
% refinement of a two-variant builtin is always a singleton.
variant_pair(S,A,T) :-
    variant_base(A,adt(O,N,As)), variant_base(T,adt(P,M,Bs)),
    ( As == Bs -> true
    ; O == builtin, P == builtin, N == M ->
      length(As,Arity), modeled_feature(immutable(N,Arity)),
      maplist(scoped_comparable(S),As,Bs)
    ; S \== none, O = owner(resolved,N), O == P, N == M,
      trie_lookup(S,source_classes(N),Vs), maplist(comparable_arg(S),Vs,As,Bs) ).

comparable_arg(S,covariant,A,B) :- scoped_comparable(S,A,B).
comparable_arg(S,contravariant,A,B) :- scoped_comparable(S,B,A).
comparable_arg(_,invariant,_,_).
comparable_arg(_,irrelevant,_,_).
same_arguments(Args,T) :- variant_base(T,adt(_,_,Args)).
variant_base(adt(O,N,Args),adt(O,N,Args)).
variant_base(singleton(Base,_),Base).
variant_base(finite_set(Base,_),Base).

modeled_type(T) :- modeled_feature(primitive(T)).
modeled_type(T) :- modeled_feature(finite(T, _)).
modeled_type(singleton(Base, Variant)) :-
    modeled_feature(finite(Base, Variants)), member(Variant, Variants).
modeled_type(adt(Owner, Name, [Arg])) :-
    modeled_feature(covariant(Owner, Name)), modeled_type(Arg).
modeled_type(finite_set(Base, Selected)) :-
    modeled_feature(finite(Base, Variants)), ord_subset(Selected, Variants), Selected \== Variants.

modeled_type(adt(owner(demo,states),Name,[Arg])) :-
    modeled_feature(source(Name)), state_arg(Arg).
modeled_type(fn(Params,Rest,Result,row([],[]))) :-
    modeled_feature(pure_state_function), maplist(state_arg,Params),
    (Rest = none ; Rest = some(E), state_arg(E)), state_arg(Result).

state_arg(Arg) :- State = adt(owner(demo,states),'State',[]),
    member(Arg,[State,singleton(State,'Ready'),singleton(State,'Closed')]).

source_mask(Tags,Bits) :-
    same_length(Tags,Bits), memberchk(yes,Bits), maplist(mask_bit,Bits).
mask_bit(yes).
mask_bit(no).

binary_contribution(B,B).
binary_contribution(B,singleton(B,V)) :-
    B = adt(builtin,N,_), memberchk(N-V,['Option'-'Some','Option'-'None',
        'List'-'Cons','List'-'Nil','Result'-'Ok','Result'-'Err']).

% No source variant universe is available to decide singleton completion.
stable_element(T) :- primitive(T).
stable_element(adt(_,_,Args)) :- maplist(stable_element,Args).
stable_element(rigid(_,_)).
stable_element(record(Fs)) :- maplist(stable_field,Fs).
stable_field(_-T) :- stable_element(T).

rigid_name(rigid(Key,N),N) :- core_term(Key), atom(N).

modeled_template(B,B) :- B = rigid(_,_).
modeled_template(Bs,rigid(Key,N)) :- is_list(Bs), memberchk(rigid(Key,N),Bs).
modeled_template(_,T) :- primitive(T).
modeled_template(Bs,fn(Ps,none,R,Row)) :-
    is_list(Bs), modeled_feature(invocation_row(Row)), maplist(modeled_template(Bs),[R|Ps]).
modeled_template(B,adt(_,_,As)) :- maplist(modeled_template(B),As).
modeled_template(B,record(Fields)) :- maplist(template_field(B),Fields).

template_field(B,_-T) :- modeled_template(B,T).

binding_step(field(K)) :- atom(K).
binding_step(payload(V,I)) :- memberchk(V,['Some','Ok','Err','Cons']), memberchk(I,[only,head,tail]).

evidence_step(Field) :- atom(Field).
evidence_step(payload(K)) :- memberchk(K,[ok,err,some,head,tail]).

operator_arity(prefix(Op),1) :- memberchk(Op,['Not','Negate','BitwiseNot']).
operator_arity(binary(Op),2) :-
    memberchk(Op,['Add','Subtract','Multiply','Divide','Less','LessEqual','Greater','GreaterEqual',
                  'BitwiseOr','BitwiseXor','BitwiseAnd','ShiftLeft','ShiftRight','ShiftRightLogical','Remainder',
                  'Or','And','Equal','NotEqual']).

% Parentheses are transparent in the expression tree. Excluded source forms
% have the opaque dynamic shape; missing or invalid syntax is not evidence.
integer_expression(dynamic).
integer_expression(integer(N)) :- integer(N), between(0,9223372036854775807,N).
integer_expression(prefix(Op,E)) :- integer_prefix(Op), integer_expression(E).
integer_expression(binary(Op,A,B)) :-
    integer_binary(Op), integer_expression(A), integer_expression(B).

integer_prefix(Op) :- memberchk(Op,['Negate','BitwiseNot']).
integer_binary(Op) :-
    memberchk(Op,['Add','Subtract','Multiply','Divide','Remainder',
                  'BitwiseAnd','BitwiseOr','BitwiseXor','ShiftLeft','ShiftRight','ShiftRightLogical']).
