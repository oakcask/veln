:- module(typing_model, [outcome/3, derive/3, derive_scoped/4, index_rules/2]).
:- use_module('type-terms.pl').
:- use_module('typing-coverage.pl').

% Group once for the corpus. Stable sorting preserves source order within
% each judgement, including its first solution and proof tree.
index_rules(tracked(Rules,Seen),tracked(Index,Seen)) :- index_rules(Rules,Index).
index_rules(Rules,indexed(Assoc)) :-
    is_list(Rules),
    map_list_to_pairs(rule_key,Rules,Pairs), keysort(Pairs,Sorted),
    group_pairs_by_key(Sorted,Groups), ord_list_to_assoc(Groups,Assoc).

rule_key(rule(_,Head,_),Name/Arity) :- functor(Head,Name,Arity).

% Fresh variables per application, including recursive uses of the same
% clause. Never call a term from the rule file or a fixture as Prolog code.
derive(Rules, Goal, Proof) :- derive_scoped(Rules, none, Goal, Proof).

% Source-local declaration premises come from the model's independent
% variance pass, never from compiler classifications. They are not rule IDs.
derive_scoped(Rules, Scope, Goal, Proof) :-
    % Inspect the wrapper without unifying the entire index on each proof.
    ( functor(Rules,tracked,2) ->
        arg(1,Rules,Source), arg(2,Rules,Seen),
        prove(Source,Scope,Goal,Proof), record_proof(Seen,Proof)
    ; prove(Rules,Scope,Goal,Proof) ).

% Numeric primitives for integer expression proofs. SWI's unbounded integer
% arithmetic keeps intermediate precision until the rule truncates to 64 bits.
prove(_, _, signed64(Expression,N), input) :- !,
    N is ((Expression + 9223372036854775808) mod 18446744073709551616) - 9223372036854775808.
% Certificate-local references supply previously proved child values. They
% are not expression terms in the ground fixture domain. Missing evidence
% cannot prove either a value or its absence.
prove(_, Scope, constant_int(Ref,N), input) :-
    nonvar(Ref), Ref = source_integer(_,_), !,
    ground(Ref), Scope \== none, trie_lookup(Scope,integer_evaluation(Ref),value(N)).
prove(_, Scope, no_constant_int(Ref), input) :-
    nonvar(Ref), Ref = source_integer(_,_), !,
    ground(Ref), Scope \== none, trie_lookup(Scope,integer_evaluation(Ref),no_value).
prove(Rules, Scope, no_constant_int(E), input) :- !,
    ground(E), \+ prove(Rules,Scope,constant_int(E,_),_).
prove(_, _, shift_count(N), input) :- !, between(0,63,N).
prove(_, _, nonzero_integer(N), input) :- !, dif(N,0).
prove(_, _, equality_primitive(T), input) :- !, modeled_feature(literal(T)).
prove(_, _, distinct_field_labels(A,B), input) :- !, dif(A,B).
prove(_, Scope, source_classes(Id,Vs), input) :- !,
    Scope \== none, trie_lookup(Scope,source_classes(Id),Vs).
prove(Rules, Scope, Goal, proof(Id, Children)) :-
    functor(Goal, Name, Arity),
    ( functor(Rules,indexed,1) ->
        arg(1,Rules,Assoc), get_assoc(Name/Arity,Assoc,Candidates)
    ; Candidates = Rules ),
    member(rule(Id, Head, Premises), Candidates),
    functor(Head, Name, Arity),
    copy_term(Head-Premises, FreshHead-FreshPremises),
    unify_with_occurs_check(Goal, FreshHead),
    maplist(prove(Rules,Scope), FreshPremises, Children).

outcome(Rules, Goal, Outcome) :-
    ( ground(Goal), Goal = delayed_vector_context(T), type_term(T) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = operator(Op,Ts,Hint,T), type_term(T) ->
        ( modeled_feature(operator(Op,Ts,Hint)) -> decide(Rules,Goal,Outcome) ; Outcome = unmodeled )
    ; ground(Goal), Goal = equality_operands(A,B), maplist(type_term,[A,B]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = same_numeric_operands(Ts,T),
      member(N,[1,2]), length(Ts,N), maplist(type_term,[T|Ts]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = literal_operator_operand(Op,N) ->
        ( modeled_feature(literal_operator(Op)), integer(N) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = constant_int(E,N), integer(N), modeled_feature(integer_expression(E)) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), ( Goal = divisor_admission(Op,E) ; Goal = divisor_refusal(Op,E) ),
      modeled_feature(divisor(Op,E)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = pipeline_target_refusal(Shape),
      memberchk(Shape,[expression,call(name),call(other)]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = contributed_bound(Ts,T),
      modeled_feature(contributed_inputs(Ts)), type_term(T),
      forall(member(A,Ts),scoped_comparable(none,A,T)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = callback_solution(Bounds,_), modeled_feature(callback_bounds(Bounds)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = target(Role,_,_,_,_), modeled_feature(target(Role)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = producer(uncommitted,T,E), modeled_feature(literal(T)),
      E = evidence(_,_,_), modeled_feature(E) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = joined_dictionary(K,V) ->
        ( join_column(K,Keys), join_column(V,Values), same_length(Keys,Values) ->
            decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = source_join(B,Tags,Ms,T), type_term(T) ->
        ( modeled_feature(source_masks(B,Tags,Ms)) -> decide(Rules,Goal,Outcome) ; Outcome = unmodeled )
    ; ground(Goal), Goal = factory_result(D,Fn,T), integer(D), type_term(Fn), type_term(T) ->
        ( modeled_feature(declared(Fn)) -> decide(Rules,Goal,Outcome) ; Outcome = unmodeled )
    ; ground(Goal), Goal = handler_arguments(Ps,As), maplist(type_term,Ps),
      maplist(handler_argument,As), modeled_feature(direct(Ps,unit,As)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = handle_result(Steps,body(Body,Labels),T,Remaining),
      maplist(type_term,[Body,T]), is_list(Labels), is_list(Steps),
      effect_mask(Labels,Labels), effect_mask(Labels,Remaining),
      maplist(handler_step(Labels),Steps) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = handler_block(Zero,Lines,T,Remaining),
      is_list(Zero), maplist(==(no),Zero), length(Zero,Width), Width =< 16,
      is_list(Lines), length(Lines,Count), Count =< 32,
      type_term(T), effect_mask(Zero,Remaining), maplist(block_line(Zero),Lines) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = handler_conditional(body(C,CE),body(A,AE),body(B,BE),T,All),
      modeled_feature(conditional([C],[A,B])), type_term(T),
      is_list(CE), length(CE,W), W =< 16, maplist(effect_mask(CE),[CE,AE,BE,All]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = callsite_type(T), type_term(T) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = runtime_signature(Path,Ps,T,Labels),
      modeled_feature(fixed_runtime(Path)), maplist(type_term,Ps), type_term(T), is_list(Labels) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = recv_signature(Context,A,P,T),
      ( Context == from_receiver ; Context = expected(Item), type_term(Item) ),
      ( A == unknown_receiver ; type_term(A) ), maplist(type_term,[P,T]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = channel_result_assignment(A,E), maplist(type_term,[A,E]),
      scoped_comparable(none,A,E) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = recv_admission(P,A,E),
      maplist(type_term,[P,A]), E == [concurrency] -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = task_join_signature(Handle,Ps,T,[concurrency]),
      maplist(type_term,[Handle,T|Ps]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = task_creation_signature(Kind,Job,Ps,T),
      memberchk(Kind,[spawn,spawn_with]), Job = fn(_,_,_,Row),
      modeled_feature(invocation_row(Row)), maplist(type_term,[Job,T|Ps]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = task_explicit_signature(Kind,Types,Job,Ps,T),
      memberchk(Kind,[spawn,spawn_with]), Job = fn(_,_,_,Row),
      modeled_feature(invocation_row(Row)), maplist(type_term,[Job,T|Ps]),
      maplist(type_term,Types) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = task_cancel_signature(Handle,Ps,T,[concurrency]),
      maplist(type_term,[Handle,T|Ps]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = select_many_signature(Kind,Receivers,Ps,T,Labels),
      modeled_feature(receiver_list_selection(Kind)), maplist(type_term,[Receivers,T|Ps]),
      is_list(Labels), maplist(atom,Labels) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = select_pair_signature(Kind,Receiver,Ps,T,Labels),
      modeled_feature(receiver_pair_selection(Kind)), maplist(type_term,[Receiver,T|Ps]),
      is_list(Labels), maplist(atom,Labels) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = bounded_signature(Item,Ps,T,[concurrency]),
      type_term(Item), maplist(type_term,Ps), type_term(T) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = inferred_constructor(Declaration,Ts,T),
      modeled_feature(inferred_declaration(Declaration)), maplist(type_term,Ts), type_term(T) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = repeated_constructor(Declaration,Column,T),
      Declaration = source(Id,V,[B],Ps), atom(Id), atom(V), type_term(B),
      Ps = [_,_|_], maplist(type_term,Ps), join_column(Column,_), type_term(T) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = disjoint_field_paths(As,Bs), is_list(As), is_list(Bs),
      maplist(atom,As), maplist(atom,Bs) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = arm_temporary_field(T,U), maplist(type_term,[T,U]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = arm_constructor(T,Tag,B), atom(Tag), type_term(T),
      B = adt(_,_,_), type_term(B) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = arm_residual(B,Tags,Feasible,Covered,T),
      B = adt(_,_,_), maplist(type_term,[B,T]), is_list(Tags), length(Tags,N), N =< 32,
      is_ordset(Tags), maplist(atom,Tags), effect_mask(Tags,Feasible), effect_mask(Tags,Covered) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = propagation_scope(Scope,Decision), modeled_feature(propagation_scope),
      memberchk(Scope,[ordinary,deferred]), memberchk(Decision,[permitted,forbidden]) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = propagation_operand(literal(K),Decision),
      modeled_feature(literal(K)), memberchk(Decision,[accepted,refused]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = recovered_argument(A,B,_,_,_,_),
      modeled_feature(literal(A)), modeled_feature(literal(B)) ->
        ( A == B -> Outcome = unmodeled ; decide(Rules,Goal,Outcome) )
    ; ground(Goal), Goal = publish_callback(M,T,H,S,U), memberchk(M,[exact,incompatible]),
      modeled_feature(literal(T)), memberchk(S,[accepted,rejected]), modeled_feature(wrapper_result(U)),
      ( H == none ; H = some(X), modeled_feature(literal(X)) ) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = saved_invocation(State,Fn,Row), memberchk(State,[accepted,rejected]),
      modeled_feature(declared(Fn)), modeled_feature(invocation_row(Row)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = aggregate_context(Shape,Es,Cs,T),
      modeled_feature(aggregate(Shape,Es)), maplist(partial_member,Es),
      is_list(Cs), maplist(valid_members,Cs), ( T == none ; type_term(T) ) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = joint_context(Es,T), is_list(Es),
      maplist(valid_evidence,Es), modeled_feature(wrapper_result(T)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = wrapper_result(E,Es,T), valid_evidence(E), is_list(Es),
      maplist(valid_evidence,Es), modeled_feature(wrapper_result(T)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = alternatives(Es,E), is_list(Es), valid_evidence(E),
      maplist(valid_evidence,Es) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = refused_inputs(Es), is_list(Es),
      maplist(valid_evidence,Es) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = callback_binding(Ref,Annotation,D),
      ( Ref = direct(Id) ; Ref = local(Id) ), integer(Id), integer(D),
      memberchk(Annotation,[unannotated,annotated]) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = transport(Kind,A,B), carrier(Kind),
      modeled_feature(A), A = evidence(_,_,_), modeled_feature(B), B = evidence(_,_,_) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = constraint(E,T), E = evidence(_,_,_),
      modeled_feature(E), modeled_feature(literal(T)) -> decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = check(source(B,D),construct(V,As),T,Row),
      atom(V), is_list(As), maplist(type_term,[B,T|As]), row_shape(Row) ->
        ( modeled_feature(source_payloads(B,D)), derive(Rules,source_payloads(B,V,D,Ts),_),
          modeled_feature(payloads(As,Ts)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = check(base(B),construct(V,As),T,Row),
      atom(V), is_list(As), maplist(type_term,[B,T|As]), row_shape(Row) ->
        ( modeled_feature(constructor(B)), derive(Rules,constructor_payloads(B,V,Ts),_),
          modeled_feature(payloads(As,Ts)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = source_payloads(Input,V,D,Us), type_term(Input), atom(V),
      is_list(Us), maplist(type_term,Us) ->
        ( ( Input = singleton(B,_) ; Input = finite_set(B,_) ; Input = B ),
          modeled_feature(source_payloads(B,D)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = binding_type(Input,Steps,Output), type_term(Input), type_term(Output) ->
        ( modeled_feature(binding_path(Input,Steps)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = synth(prelude,helper(H,Ps),T,Row),
      atom(H), maplist(type_term,Ps), type_term(T), row_shape(Row) ->
        ( modeled_feature(fixed_helpers), once(derive(Rules,fixed_helper(H,_,_),_)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = generic_helper(H,Xs,Ps,T), atom(H),
      is_list(Xs), maplist(type_term,Xs), is_list(Ps), maplist(type_term,[T|Ps]) ->
        ( modeled_feature(generic_helpers), once(derive(Rules,generic_helper(H,_,_,_),_)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = synth(prelude,query(H,Ps),T,Row),
      atom(H), is_list(Ps), maplist(type_term,Ps), type_term(T), row_shape(Row) ->
        ( modeled_feature(collection_queries), once(derive(Rules,query(H,_,_,_),_)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = contextual_constructor(B,V,As,R),
      atom(V), is_list(As), maplist(type_term,[B,R|As]) ->
        ( modeled_feature(constructor(B)), derive(Rules,constructor_payloads(B,V,Ts),_),
          modeled_feature(payloads(As,Ts)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = projected_some(B,A,T), B = adt(builtin,'Option',[E]),
      maplist(type_term,[B,A,T]) ->
        ( modeled_feature(payloads([A],[E])) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = provider_update_types(Cell,C,Callback,Ps,T,Labels),
      is_list(Ps), maplist(type_term,[Cell,C,Callback,T|Ps]), is_list(Labels) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = provider_state_types(Context,Seed,P,T,Labels),
      ( Context = none ; Context = some(Item), type_term(Item) ),
      ( Seed = value(A) ; Seed = variant(A) ), maplist(type_term,[A,P,T]), is_list(Labels) ->
        decide(Rules,Goal,Outcome)
    ; ground(Goal), Goal = unary_query_call(H,Input,Args,Arity,T),
      atom(H), is_list(Args), memberchk(Arity,[true,false]), type_term(Input), type_term(T) ->
        ( modeled_feature(collection_queries), once(derive(Rules,query(H,[_],[none],_),_)) ->
            decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = instantiate(Bs,Xs,T,R), is_list(Bs), is_list(Xs),
      type_term(T), type_term(R) ->
        ( modeled_feature(ordered(Bs,Xs,[T])) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = instantiate(B,X,T,R), maplist(type_term,[B,X,T,R]) ->
        ( modeled_feature(template(B,T)) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), expression_goal(Goal,Expr,T,Row), type_term(T), row_shape(Row) ->
        ( expression_domain(Goal,Expr,T) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), row_operands(Goal,Rows), maplist(row_shape,Rows) ->
        ( modeled_feature(effect_rows), maplist(known_row(Rules),Rows) -> decide(Rules,Goal,Outcome)
        ; Outcome = unmodeled )
    ; ground(Goal), Goal = variance(N,V), atom(N), variance_class(V) ->
        ( modeled_feature(source(N)) -> decide(Rules,Goal,Outcome) ; Outcome = unmodeled )
    ; ground(Goal), Goal = compare_arg(V,A,B), variance_class(V), maplist(type_term,[A,B]) ->
        ( maplist(modeled_type,[A,B]) -> decide(Rules,Goal,Outcome) ; Outcome = unmodeled )
    ; ground(Goal), operands(Goal, Types), maplist(type_term, Types) ->
        ( maplist(modeled_type, Types) -> decide(Rules, Goal, Outcome)
        ; Outcome = unmodeled )
    ; throw(error(invalid_typing_input(Goal), _)) ).

join_column(source_join(B,Tags,Ms,T),Ms) :-
    type_term(T), modeled_feature(source_masks(B,Tags,Ms)).
join_column(contributions(Ts,A,T),[A|Ts]) :-
    type_term(T), maplist(type_term,[A|Ts]), modeled_feature(elements([A|Ts])).

handler_argument(arg(T,S)) :- type_term(T), memberchk(S,[accepted,rejected]).
effect_mask(Width,Bits) :- same_length(Width,Bits), maplist(effect_bit,Bits).
effect_bit(yes).
effect_bit(no).
handler_step(Width,entry(Removed,Arguments,Declared)) :-
    maplist(effect_mask(Width),[Removed,Arguments,Declared]),
    include(==(yes),Removed,[yes]).

block_line(Width,line(Kind,T,Bits)) :-
    memberchk(Kind,[expr,statement]), type_term(T), effect_mask(Width,Bits).

partial_member(blocked).
partial_member(E) :- valid_evidence(E).
valid_members(Es) :- is_list(Es), maplist(valid_evidence,Es).

valid_evidence(evidence(P,T,S)) :- modeled_feature(evidence(P,T,S)).

carrier(K) :- memberchk(K,[alias,destructure,match_binding,ok,err,try,block,conditional,arm,wrapper,parameter,result,caller]).
carrier(callback(K)) :- memberchk(K,[direct,local]).
carrier(pack(K)) :- memberchk(K,[some,head,tail]).
carrier(unpack(K)) :- memberchk(K,[some,ok,err,head,tail]).
carrier(member(K)) :- atom(K).
carrier(select(K)) :- atom(K).

decide(Rules, Goal, Outcome) :-
    ( call_with_depth_limit(once(derive(Rules, Goal, _)), 512, Result) ->
        ( Result == depth_limit_exceeded -> throw(error(typing_depth_exceeded(Goal), _))
        ; Outcome = accepted )
    ; Outcome = rejected ).

variance_class(V) :- memberchk(V,[covariant,contravariant,invariant,irrelevant]).

operands(exact(A,B), [A,B]).
operands(assignable(A,B), [A,B]).
operands(join(A,B,C), [A,B,C]).
operands(meet(A,B,C), [A,B,C]).

row_shape(Row) :- type_term(fn([],none,unit,Row)).
known_row(Rules, Row) :- once(derive(Rules,row_bits(Row,_),_)).
row_operands(includes_row(A,B), [A,B]).
row_operands(compose(A,B,C), [A,B,C]).
row_operands(substitute_row(A,B,C), [A,B,C]).
row_operands(solve_row(P,A,B,U,S,I), [P,A,B,U,S,I]).
row_operands(result_only(L,S,I), [row(L,[]),S,I]).

% Copying a resolved monotype needs no structural assignment judgement.
expression_domain(synth(_,_,_,_),list_tail(E,H,T),_) :-
    modeled_feature(payloads([H,T],[E,adt(builtin,'List',[H])])).
expression_domain(synth(_,_,_,_),source_payloads(B,D),_) :- modeled_feature(source_payloads(B,D)).
expression_domain(synth(_,_,_,_),constructor(B),_) :- modeled_feature(constructor(B)).
expression_domain(synth(_,_,_,_),projection(R),_) :- modeled_feature(projection(R)).
expression_domain(synth(_,_,_,_),propagate(E,F),_) :- modeled_feature(propagate(E,F)).
expression_domain(synth(_,_,_,_),dict(Ks,Vs),_) :-
    modeled_feature(elements(Ks)), modeled_feature(elements(Vs)).
expression_domain(check(_,_,_,_),dict(Ks,Vs),adt(builtin,'Dict',[K,V])) :-
    modeled_feature(contextual_elements(Ks,K)), modeled_feature(contextual_elements(Vs,V)).
expression_domain(synth(_,_,_,_),body(Tail),_) :- modeled_feature(body(Tail)).
expression_domain(synth(_,_,_,_),arms(Ts),_) :- modeled_feature(elements(Ts)).
expression_domain(check(_,_,_,_),arms(Ts),T) :- modeled_feature(contextual_elements(Ts,T)).
expression_domain(synth(_,_,_,_),conditional(Cs,Ts,B),_) :- modeled_feature(conditional(Cs,[B|Ts])).
expression_domain(check(_,_,_,_),conditional(Cs,Ts,B),T) :-
    modeled_feature(guards(Cs)), modeled_feature(contextual_elements([B|Ts],T)).
expression_domain(synth(_,_,_,_),vec(Ts),_) :- modeled_feature(elements(Ts)).
expression_domain(check(_,_,_,_),vec(Ts),adt(builtin,'Vec',[T])) :- modeled_feature(contextual_elements(Ts,T)).
expression_domain(synth(_,_,_,_),fields(Fs),_) :- modeled_feature(fields(Fs)).
expression_domain(check(_,_,_,_),fields(Fs),record(Rs)) :-
    modeled_feature(fields(Fs)), modeled_feature(record_assignment(Fs,Rs)).
expression_domain(synth(_,_,_,_),field(Fs),_) :- modeled_feature(field(Fs)).
expression_domain(synth(_,_,_,_),published_value(T),_) :- modeled_feature(published_value(T)).
expression_domain(synth(_,_,_,_),declared(T),_) :- modeled_feature(declared(T)).
expression_domain(check(_,_,_,_),selected(Scheme,Fn),Target) :-
    expression_domain(check(_,_,_,_),Scheme,Fn), modeled_feature(selection(Fn,Target)).
expression_domain(check(_,_,_,_),ordered_scheme(Bs,Xs,Ts,Row),_) :-
    modeled_feature(invocation_row(Row)), modeled_feature(ordered(Bs,Xs,Ts)).
expression_domain(check(_,_,_,_),scheme(B,Ts,Row),_) :- modeled_feature(scheme(B,Ts,Row)).
expression_domain(synth(_,_,_,_),local(T),_) :- modeled_feature(local(T)).
expression_domain(synth(_,_,_,_),variadic(T),_) :- modeled_feature(variadic(T)).
expression_domain(check(_,_,_,_),local(T),U) :- modeled_feature(local_context(T,U)).
expression_domain(check(_,_,_,_),variadic(T),U) :- modeled_feature(local_context(adt(builtin,'List',[T]),U)).
expression_domain(_,literal(K),U) :- modeled_feature(literal(K)), modeled_feature(literal(U)).
expression_domain(synth(_,_,_,_),Feature,_) :-
    functor(Feature,direct,_), modeled_feature(Feature).
expression_domain(check(_,_,_,_),Feature,U) :-
    functor(Feature,direct,_), modeled_feature(Feature), arg(2,Feature,T),
    ( T == U -> true ; modeled_feature(literal(T)), modeled_feature(literal(U)) ).

expression_goal(synth(Env,Expr,T,R),Feature,T,R) :- expression(Env,Expr,Feature).
expression_goal(check(Env,Expr,T,R),Feature,T,R) :- expression(Env,Expr,Feature).

expression(published_value(D,T),reference(K),published_value(T)) :- core_term(D), core_term(K), type_term(T).
expression(declared(D,T),reference(K),declared(T)) :- ground(D-K), type_term(T).
expression(selected(scheme(D,B,Ps,R,Row),Fn),Ref,selected(Scheme,Fn)) :-
    type_term(Fn), expression(scheme(D,B,Ps,R,Row),Ref,Scheme).
expression(scheme(D,Bs,Ps,R,Row),reference(K,Xs),ordered_scheme(Bs,Xs,[R|Ps],Row)) :-
    ground(D-K), is_list(Bs), is_list(Xs), type_term(fn(Ps,none,R,Row)).
expression(scheme(D,B,Ps,R,Row),reference(K,X),scheme(B,[R|Ps],Row)) :-
    ground(D-K), B = rigid(_,_), type_term(B), type_term(X), type_term(fn(Ps,none,R,Row)).
expression(list_tail(adt(builtin,'List',[E])),construct('Cons',[H,T]),list_tail(E,H,T)) :-
    maplist(type_term,[E,H,T]).
expression(source(B,D),construct(V,Ts),source_payloads(B,D)) :- atom(V), type_term(B), maplist(type_term,Ts).
expression(base(B),construct(V,Ts),constructor(B)) :- atom(V), type_term(B), maplist(type_term,Ts).
expression([],try(R),projection(R)) :- type_term(R).
expression(propagate(F),try(R),propagate(E,F)) :-
    type_term(F), type_term(R), propagation_error(R,E).

expression([],dict(Ks,Vs),dict(Ks,Vs)) :-
    same_length(Ks,Vs), maplist(type_term,Ks), maplist(type_term,Vs).
expression([],body(Tail),body(Tail)).
expression([],arms(Ts),arms(Ts)) :- Ts = [_|_], maplist(type_term,Ts).
expression([],conditional(Cs,Ts,B),conditional(Cs,Ts,B)) :-
    Cs = [_|_], same_length(Cs,Ts), maplist(type_term,Cs), maplist(type_term,Ts), type_term(B).
expression([],vec(Ts),vec(Ts)) :- maplist(type_term,Ts).
expression([],fields(Fs),fields(Fs)) :- type_term(record(Fs)).
expression(record(Fs),field(K),field(Fs)) :- atom(K), type_term(record(Fs)).
expression([],literal(K),literal(K)).
expression(variadic(Key,T),local(Ref),variadic(T)) :- atom(Key), atom(Ref), type_term(T).
expression(bound(Key,T),local(Ref),local(T)) :- atom(Key), atom(Ref), type_term(T).
expression(direct(F,Params,T),call(Ref,Args),direct(Params,T,Args)) :-
    direct_key(F), direct_key(Ref), maplist(parameter,Params), type_term(T), maplist(argument,Args).

expression(direct(F,Params,T,Row),call(Ref,Args),direct(Params,T,Args,Row)) :-
    row_shape(Row), expression(direct(F,Params,T),call(Ref,Args),direct(Params,T,Args)).

direct_key(Id) :- integer(Id).
direct_key(local(K)) :- atom(K).
direct_key(prelude(H)) :- atom(H).

parameter(rest(T)) :- type_term(T).
parameter(T) :- type_term(T).

argument(arg(T,Status)) :- type_term(T), memberchk(Status,[accepted,rejected,recovery,extra]).

propagation_error(adt(builtin,'Result',[_,E]),E).
propagation_error(singleton(B,_),E) :- propagation_error(B,E).
propagation_error(finite_set(B,_),E) :- propagation_error(B,E).
