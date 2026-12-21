:- module(divisor_type_evidence, [index_divisor_evidence/2, index_divisor_vector_reads/4, divisor_operand_evidence/7]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('source-joins.pl',[source_inference/4]).
:- use_module('collection-certificates.pl',[columns/3]).
:- use_module('direct-calls.pl',[source_fixed_call_result/6,source_fixed_vector_application/8]).
:- use_module('source-payloads.pl',[selected_payloads/6]).
:- use_module(library(ordsets),[ord_subset/2]).

% These facts describe written types and source paths, not the compiler's
% synthesized types. Index every source once; visiting a projection must not
% scan a whole record or rederive the type of its sibling fields.
index_divisor_evidence(I,signature(F,_,Params,_,_,_)) :- !, index_parameters(I,F,Params).
index_divisor_evidence(I,handler_clause(F,_,_,Params,Return,_)) :- !,
    index_parameters(I,F,Params), trie_insert(I,divisor_handler_return(F),Return).
index_divisor_evidence(I,root(F,let(binding(K,_),Annotation),Id)) :- !,
    ( Annotation == none -> Written = false ; Written = true ),
    trie_insert(I,divisor_binding(K),root(F,Id,Written)).
index_divisor_evidence(I,decompose(Id,Written,Pattern)) :- !,
    index_binding(I,Id,Written,Pattern,[]).
index_divisor_evidence(I,node(F,Match,match,[Subject|Arms],_,_,_)) :- !,
    maplist(index_arm_subject(I,F,Match,Subject),Arms).
index_divisor_evidence(I,arm(Match,Arm,Pattern)) :- !,
    index_binding(I,arm(Match,Arm),false,Pattern,[]).
index_divisor_evidence(I,node(_,Id,handle(_),[Body],_,_,_)) :- !,
    trie_insert(I,divisor_nullary_handle(Id),Body).
index_divisor_evidence(I,node(_,Id,perform(_,_),[],_,_,_)) :- !,
    trie_insert(I,divisor_nullary_perform(Id),true).
index_divisor_evidence(I,node(_,Id,call,[_|Args],_,_,_)) :- !,
    trie_update(I,divisor_call_arguments(Id),Args).
index_divisor_evidence(I,node(_,Id,record(Labels),Children,_,_,_)) :- !,
    ( same_length(Labels,Children) -> maplist(index_field(I,Id),Labels,Children) ; true ).
index_divisor_evidence(I,node(_,Id,K,Children,_,_,_)) :-
    memberchk(K,[vec,dict]), !, trie_insert(I,divisor_collection(Id),Children).
index_divisor_evidence(_, _).

index_parameters(I,F,Params) :-
    % Scope validation owns the duplicate-parameter diagnostic.
    forall(member(param(K,_,Rest,Type),Params),
           ( trie_lookup(I,divisor_parameter(F,K),_) -> true
           ; trie_insert(I,divisor_parameter(F,K),parameter(Rest,Type)) )).

index_binding(I,Id,Written,binding(K,_),Steps) :- !,
    reverse(Steps,Path), trie_insert(I,divisor_binding(K),local(Id,Written,Path)).
index_binding(I,Id,Written,fields(Fields),Steps) :- !,
    forall(member(Label-Pattern,Fields),index_binding(I,Id,Written,Pattern,[field(Label)|Steps])).
index_binding(I,arm(Match,Arm),false,variant(Names,Args),Steps) :- !,
    length(Args,Arity),
    forall(nth0(N,Args,Pattern),
        index_binding(I,arm(Match,Arm),false,Pattern,[payload(Names,Arity,N)|Steps])).
index_binding(_,_,_,_,_).

% Match facts and arm facts are indexed separately, so a binding path can
% resolve the subject without depending on fact order or scanning sibling arms.
index_arm_subject(I,F,Match,Subject,Arm) :-
    trie_insert(I,divisor_arm_subject(Match,Arm),subject(F,Subject)).

index_field(I,Id,Label,Child) :-
    ( trie_lookup(I,divisor_field(Id,Label),_) -> trie_update(I,divisor_field(Id,Label),ambiguous)
    ; trie_insert(I,divisor_field(Id,Label),child(Child)) ).

% Replay the small source fragment in which a standalone fixed invocation
% can complete `let a = []`. Keep per-read evidence: a later successful
% attempt must not change the meaning of an earlier read. Do not even walk
% this index for sources with no unannotated empty-vector initializer.
index_divisor_vector_reads(Rules,I,Path,Facts) :-
    ( member(root(F,let(binding(_,_),none),N),Facts),
      trie_lookup(I,node(N),value(F,vec,_,_)), trie_lookup(I,divisor_collection(N),[]) ->
        foldl(index_vector_read(Rules,I,Path),Facts,none,_)
    ; true ).

index_vector_read(_,I,_,root(F,Kind,N),_,root(F,Kind,N)) :- !,
    ( Kind = let(binding(Key,_),none), trie_lookup(I,divisor_collection(N),[]),
      trie_lookup(I,node(N),value(F,vec,_,_)) ->
        trie_insert(I,divisor_vector_state(F,Key),pending)
    ; true ).
index_vector_read(Rules,I,Path,node(F,N,call,[_|Args],_,_,_),root(F,expr,N),none) :- !,
    ( \+ trie_lookup(I,defer_line(N),true),
      once((member(Id,Args), trie_lookup(I,node(Id),value(F,local(Key,_),_,_)),
            trie_lookup(I,divisor_vector_state(F,Key),pending))),
      source_fixed_vector_application(Rules,I,Path,F,N,Args,Applicable,Read) ->
        commit_vector_read(I,F,Applicable,Read)
    ; true ).
index_vector_read(_,I,_,node(F,Id,binary(Op),[L,R],_,_,_),_,none) :-
    memberchk(Op,['Equal','NotEqual']), !,
    trie_update(I,divisor_equality_operand(F,L),Id),
    trie_update(I,divisor_equality_operand(F,R),Id).
index_vector_read(_,I,_,node(F,Id,local(Key,_),_,_,_,_),_,none) :- !,
    ( trie_lookup(I,divisor_vector_state(F,Key),State),
      \+ trie_lookup(I,divisor_vector_argument(F,Id),true) ->
        ( State = known(T) -> trie_insert(I,divisor_vector_read(F,Id),known(T))
        ; State == pending ->
            ( trie_lookup(I,divisor_equality_operand(F,Id),_) ->
                trie_insert(I,divisor_vector_read(F,Id),no_result)
            ; trie_update(I,divisor_vector_state(F,Key),unknown) )
        ; true )
    ; true ).
index_vector_read(_,_,_,_,_,none).

commit_vector_read(I,F,Applicable,read(Id,Key,T)) :-
    trie_insert(I,divisor_vector_argument(F,Id),true),
    ( Applicable == true ->
        trie_update(I,divisor_vector_state(F,Key),known(T)),
        trie_insert(I,divisor_vector_read(F,Id),known(T))
    ; true ).

divisor_operand_evidence(Rules,I,Path,F,L,R,Evidence) :-
    type_evidence(Rules,I,Path,F,L,whole,Left),
    type_evidence(Rules,I,Path,F,R,whole,Right),
    ( Left == known(int), Right == known(int) -> Evidence = int_operands
    ; ( disqualifies_int(Left) ; disqualifies_int(Right) ) -> Evidence = blocked(Left,Right)
    ; Evidence = unknown ).

disqualifies_int(known(T)) :- T \== int.
disqualifies_int(no_result).
disqualifies_int(conflict).

% Retain four different answers: a known type, a proved ill-typed computation
% with no result, conflicting branch results, and a path outside our evidence.
% In particular, an unknown arm cannot stand in for a proved ill-typed arm.
type_evidence(Rules,I,Path,F,Id,Selection,Evidence) :-
    Key = divisor_type(F,Id,Selection),
    ( trie_lookup(I,Key,Cached) ->
        ( Cached == checking ->
            throw(error(invalid_certificate(Path,Id,cyclic_divisor_type_evidence),_))
        ; Evidence = Cached )
    ; trie_insert(I,Key,checking),
      ( once(source_type(Rules,I,Path,F,Id,Selection,Proved)) -> Found = Proved
      ; Found = unknown ),
      trie_update(I,Key,Found), Evidence = Found ).

source_type(Rules,I,Path,F,Id,Selection,Evidence) :-
    trie_lookup(I,node(Id),value(F,Kind,_,_)),
    shape_type(Kind,Rules,I,Path,F,Id,Selection,Evidence).

shape_type(K,_,_,_,_,_,Selection,Evidence) :-
    modeled_feature(literal(K)), !, selected_type(K,Selection,Evidence).
shape_type(local(Key,_),Rules,I,Path,F,Read,Selection,Evidence) :- !,
    ( trie_lookup(I,divisor_vector_read(F,Read),Found) ->
        ( Found = known(T) -> selected_type(T,Selection,Evidence) ; Evidence = Found )
    ; trie_lookup(I,divisor_vector_state(F,Key),_) -> Evidence = unknown
    ; trie_lookup(I,divisor_parameter(F,Key),parameter(Rest,Wire)),
      \+ trie_lookup(I,omitted_parameter(F,Key),true) ->
        parameter_type(Rules,Key,Rest,Wire,Selection,Evidence)
    ; trie_lookup(I,divisor_binding(Key),Binding),
      binding_root(I,Binding,F,Id,Written,Scope,Prefix),
      select_path(Prefix,I,Scope,[],Selection,Selected),
      ( Written == true ->
          trie_lookup(I,resolved_local_annotation(Id),Wire), written_type(Wire,Selected,Evidence)
      ; type_evidence(Rules,I,Path,F,Id,Selected,Evidence) ) ).
shape_type(name(_),_,I,_,_,Id,Selection,Evidence) :-
    trie_lookup(I,selected_constructor(Id),selected(builtin,'Option','None')), !,
    ( Selection == whole -> Evidence = contextual_none
    ; Selection == labels -> Evidence = known(nonrecord)
    ; Selection == constructor_selection -> Evidence = known(constructor(builtin,'Option','None',0)) ).
shape_type(name(_),_,I,_,_,Id,Selection,Evidence) :- !,
    trie_lookup(I,module_value_reference(Id),Key), trie_lookup(I,published_module_value(Key),Wire),
    written_type(Wire,Selection,Evidence).
% The selected owner and tag choose a declaration, not a payload type.
% Only compatible inputs establish a constructor type or its pattern slots.
shape_type(call,Rules,I,Path,F,Id,Selection,Evidence) :-
    source_constructor(I,F,Id,Constructor,Args), !,
    maplist(input_evidence(Rules,I,Path,F),Args,Inputs),
    construction_evidence(Rules,I,Constructor,Inputs,Result),
    ( Result = known(T) -> declared_selection(Rules,I,T,Selection,Evidence)
    ; Result == no_result,
      inferred_payload_conflict(Rules,I,Path,F,Constructor,Args,Selection) -> Evidence = conflict
    ; Evidence = Result ).
shape_type(call,Rules,I,Path,F,Id,Selection,Evidence) :- !,
    source_fixed_call_result(Rules,I,Path,F,Id,Result),
    ( Result = known(T) -> selected_type(T,Selection,Evidence) ; Evidence = Result ).
shape_type(perform(_,Name),Rules,I,_,_,Id,Selection,Evidence) :- !,
    trie_lookup(I,divisor_nullary_perform(Id),true),
    trie_lookup(I,performed(Id),operation(Effect,Name,[],Wire,_)),
    once(observed_type(Wire,T)),
    once(derive(Rules,perform_result(operation(Effect,Name,[],T),T,_),_)),
    selected_type(T,Selection,Evidence).
shape_type(handle(Count),Rules,I,Path,F,Id,Selection,Evidence) :- !,
    trie_lookup(I,divisor_nullary_handle(Id),Body), Count > 0,
    Last is Count - 1,
    forall(between(0,Last,Pos),trie_lookup(I,handler_entry(Id,Pos),entry(_,_,[],_,[],_))),
    % handle_preserves_result: selected nullary handlers need no argument
    % typing, and the body's independent type does not depend on its row
    % or admission. Handlers with construction arguments remain unmodeled here.
    type_evidence(Rules,I,Path,F,Body,Selection,Evidence).
shape_type(field(Label),Rules,I,Path,F,Id,Selection,Evidence) :- !,
    trie_lookup(I,field_base(Id),Base), type_evidence(Rules,I,Path,F,Base,field(Label,Selection),Evidence).
% A label witness is independent of every field's result. The empty brace
% form is not an independently typed record literal.
shape_type(record([Label|Labels]),_,_,_,_,_,labels,known(record_labels(Sorted))) :- !,
    sort([Label|Labels],Sorted), same_length([Label|Labels],Sorted).
shape_type(record([_|_]),Rules,I,Path,F,Id,whole,Evidence) :- !,
    type_evidence(Rules,I,Path,F,Id,labels,known(record_labels(Sorted))),
    maplist(record_field_evidence(Rules,I,Path,F,Id),Sorted,Pairs),
    complete_record(Pairs,Evidence).
shape_type(record(_),Rules,I,Path,F,Id,field(Label,Rest),Evidence) :- !,
    trie_lookup(I,divisor_field(Id,Label),child(Child)),
    type_evidence(Rules,I,Path,F,Child,Rest,Evidence).
shape_type(vec,_,I,_,_,Id,whole,contextual_empty_vector) :-
    trie_lookup(I,divisor_collection(Id),[]), !.
shape_type(vec,Rules,I,Path,F,Id,Selection,Evidence) :- !,
    trie_lookup(I,divisor_collection(Id),Ids), Ids = [_|_],
    maplist(input_evidence(Rules,I,Path,F),Ids,Raw),
    complete_contextual(Rules,contextual_none,Raw,Options),
    complete_contextual(Rules,contextual_empty_vector,Options,Elements),
    collection_type(Rules,I,vec(Elements),Selection,Evidence).
shape_type(dict,Rules,I,Path,F,Id,Selection,Evidence) :- !,
    trie_lookup(I,divisor_collection(Id),Ids), Ids = [_,_|_], columns(Ids,Keys,Values),
    maplist(input_evidence(Rules,I,Path,F),Keys,Ks),
    maplist(input_evidence(Rules,I,Path,F),Values,Vs),
    collection_type(Rules,I,dict(Ks,Vs),Selection,Evidence).
shape_type(K,Rules,I,Path,F,Id,Selection,Evidence) :-
    memberchk(K,[begin,branch]), !,
    trie_lookup(I,numeric_shape_children(Id),Lines),
    ( last(Lines,Tail), \+ trie_lookup(I,decompose(Tail),_), \+ trie_lookup(I,defer_line(Tail),true) ->
        type_evidence(Rules,I,Path,F,Tail,Selection,Evidence)
    ; selected_type(unit,Selection,Evidence) ).
shape_type(if,Rules,I,Path,F,Id,Selection,Evidence) :- !,
    trie_lookup(I,numeric_shape_children(Id),Children),
    Children = [_,_|_], if_parts(Children,Conditions,Branches,Fallback),
    conditional_guards(Rules,I,Path,F,Id,Conditions,Status),
    conditional_result(Status,Fallback,Branches,Rules,I,Path,F,Id,Selection,Evidence).
shape_type(match,Rules,I,Path,F,Id,Selection,Evidence) :- !,
    trie_lookup(I,numeric_shape_children(Id),[Subject|Arms]), Arms = [_|_],
    % The result depends on a typed scrutinee, not its successful evaluation.
    % Apply the gate to every result selection, including fields and payloads.
    type_evidence(Rules,I,Path,F,Subject,whole,Input),
    ( Input = known(_) -> branch_type(Arms,Rules,I,Path,F,Id,Selection,Evidence)
    ; incomplete_evidence(Input) -> Evidence = unknown
    ; Evidence = no_result ).
shape_type(try,Rules,I,Path,F,Id,Selection,Evidence) :- !,
    ( trie_lookup(I,deferred(Id),true) -> Scope = deferred ; Scope = ordinary ),
    once(derive(Rules,propagation_scope(Scope,Permission),_)),
    ( Permission == forbidden -> Evidence = no_result
    ; trie_lookup(I,try_operand(Id),Child),
      type_evidence(Rules,I,Path,F,Child,whole,Operand),
      propagation_type(Rules,I,F,Operand,Selection,Evidence) ).
shape_type(Op,Rules,I,Path,F,Id,Selection,Evidence) :-
    operator_inputs(I,Id,Op,Ids),
    maplist(input_evidence(Rules,I,Path,F),Ids,Raw),
    operator_context(Rules,Op,Raw,Inputs),
    % A conflict in an operand is not a competing result of its operator.
    ( ( memberchk(conflict,Inputs) ; memberchk(no_result,Inputs) ) -> Evidence = no_result
    ; maplist(known,Inputs,Types), modeled_feature(operator(Op,Types,ordinary)) ->
        ( once(derive_scoped(Rules,I,operator(Op,Types,ordinary,T),_)) -> selected_type(T,Selection,Evidence)
        ; Evidence = no_result )
    ; Evidence = unknown ).

% Only source evidence can establish the operand and enclosing error type.
% The operand may be independently typed even if some of its evaluation was
% refused. That does not admit the evaluation or publish call constraints.
propagation_type(Rules,I,F,known(R),Selection,Evidence) :- !,
    ( once(derive(Rules,result_parts(R,_,Error),_)) ->
        propagation_environment(Rules,I,F,Env),
        ( Env = propagate(Target), \+ scoped_comparable(I,Error,Target) -> Evidence = unknown
        ; once(derive_scoped(Rules,I,synth(Env,try(R),T,row([],[])),_)) ->
            selected_type(T,Selection,Evidence)
        ; Evidence = no_result )
    ; Evidence = no_result ).
propagation_type(_,_,_,unknown,_,unknown) :- !.
propagation_type(_,_,_,_,_,no_result).

propagation_environment(Rules,I,F,Env) :-
    ( trie_lookup(I,inferred_result(F),true) -> Env = []
    ; ( trie_lookup(I,signature(F),signature(_,_,Wire,_))
      ; trie_lookup(I,divisor_handler_return(F),Wire) ),
      once(observed_type(Wire,Return)),
      ( once(derive(Rules,result_parts(Return,_,Target),_)) -> Env = propagate(Target)
      ; Env = [] ) ).

% Every member of a collection must establish a type. Use the existing
% synthesis rules for nonempty columns, not a contextual collection type or
% the admission of an operation inside a member.
collection_type(Rules,I,Expr,Selection,Evidence) :-
    ( collection_inputs(Expr,Typed) ->
        ( once(derive_scoped(Rules,I,synth([],Typed,T,row([],[])),_)) ->
            selected_type(T,Selection,Evidence)
        ; Evidence = no_result )
    ; collection_member(Expr,Member), memberchk(Member,[no_result,conflict]) -> Evidence = no_result
    ; Evidence = unknown ).

collection_member(vec(Elements),Member) :- member(Member,Elements).
collection_member(dict(Keys,Values),Member) :- ( member(Member,Keys) ; member(Member,Values) ).

collection_inputs(vec(Elements),vec(Ts)) :- known_column(Elements,Ts).
collection_inputs(dict(Keys,Values),dict(Ks,Vs)) :-
    known_column(Keys,Ks), known_column(Values,Vs).

known_column(Elements,Ts) :-
    maplist(known,Elements,Ts), modeled_feature(elements(Ts)).

record_field_evidence(Rules,I,Path,F,Id,Label,Label-Evidence) :-
    type_evidence(Rules,I,Path,F,Id,field(Label,whole),Evidence).

complete_record(Pairs,Evidence) :-
    ( maplist(known_field,Pairs,Fields) -> Evidence = known(record(Fields))
    ; memberchk(_-conflict,Pairs) -> Evidence = conflict
    ; memberchk(_-no_result,Pairs) -> Evidence = no_result
    ; Evidence = unknown ).

known_field(Label-known(T),Label-T).

binding_root(_,root(F,Id,Written),F,Id,Written,local,[]).
binding_root(I,local(arm(Match,Arm),false,Path),F,Id,false,arm(Match,Arm),Path) :- !,
    trie_lookup(I,divisor_arm_subject(Match,Arm),subject(F,Id)).
binding_root(_,local(Id,Written,Path),_,Id,Written,local,Path).

% The signature retains the element type, but a read uses the body binding.
parameter_type(_,_,false,Wire,Selection,Evidence) :- written_type(Wire,Selection,Evidence).
parameter_type(Rules,Key,true,Wire,Selection,Evidence) :-
    once(observed_type(Wire,Element)),
    once(derive(Rules,synth(variadic(Key,Element),local(Key),T,row([],[])),_)),
    selected_type(T,Selection,Evidence).

written_type(Wire,Selection,Evidence) :- once(observed_type(Wire,T)), selected_type(T,Selection,Evidence).
selected_type(T,whole,known(T)).
selected_type(record(Fields),labels,known(record_labels(Labels))) :- !, pairs_keys(Fields,Labels).
selected_type(_,labels,known(nonrecord)).
selected_type(record(Fields),field(Name,Rest),Evidence) :- !,
    memberchk(Name-T,Fields), selected_type(T,Rest,Evidence).
selected_type(_,field(_,_),conflict).

select_path([],_,_,_,Selection,Selection).
select_path([field(Label)|Rest],I,Scope,Before,Selection,field(Label,Field)) :-
    select_path(Rest,I,Scope,[field(Label)|Before],Selection,Field).
select_path([payload(Names,Arity,N)|Rest],I,arm(M,A),Before,Selection,payload(Pattern,Arity,N,Payload)) :-
    ( trie_lookup(I,selected_pattern(M,A,Before),selected(Owner,Tag)) -> Pattern = nominal(Owner,Tag)
    ; Names = [Tag], Pattern = bare(Tag) ),
    select_path(Rest,I,arm(M,A),[payload(N)|Before],Selection,Payload).

source_constructor(I,F,Id,constructor(Owner,Name,Tag,Arity),Args) :-
    trie_lookup(I,selected_constructor(Id),selected(Owner,Name,Tag)),
    \+ trie_lookup(I,decision(Id),_),
    trie_lookup(I,call_callee(Id),C), trie_lookup(I,node(C),value(F,name(_),_,_)),
    \+ trie_lookup(I,pipeline_rhs(Id),true),
    trie_lookup(I,divisor_call_arguments(Id),Args), length(Args,Arity).

% An argument with a type may have failed evaluation. This check only
% retains the constructor's type; it does not check or publish admission.
construction_evidence(Rules,I,Constructor,Inputs,Evidence) :-
    ( maplist(known,Inputs,Types), constructor_base(Rules,I,Constructor,Types,Base,Slots),
      maplist(scoped_comparable(I),Types,Slots) ->
        Constructor = constructor(_,_,Tag,_),
        ( once(derive_scoped(Rules,I,inputs(Slots,Types),_)) -> Evidence = known(singleton(Base,Tag))
        ; Evidence = no_result )
    ; member(Input,Inputs), memberchk(Input,[no_result,conflict]) -> Evidence = no_result
    ; Evidence = unknown ).

constructor_base(Rules,_,constructor(builtin,'Option','Some',1),[T],Base,[T]) :-
    once(derive(Rules,inferred_constructor(builtin('Some'),[T],singleton(Base,'Some')),_)).
constructor_base(Rules,I,constructor(resolved(Owner),_,Tag,Arity),Types,Base,Slots) :-
    Declaration = source(Owner,Tag,Bs,Templates),
    trie_lookup(I,payloads(Owner,Tag),descriptor(Owner,Tag,_,Bs,Templates)),
    ( Bs == [] -> Base = adt(owner(resolved,Owner),Owner,[])
    ; modeled_feature(inferred_declaration(Declaration)),
      once(derive(Rules,inferred_constructor(Declaration,Types,singleton(Base,Tag)),_)) ),
    selected_payloads(Rules,I,Base,Owner,Tag,Slots), length(Slots,Arity).

% A direct inferred binder contributes only its own payload. Failure to
% infer its whole type does not erase a conflict proved at a selected field.
% This is negative evidence only: no known slot can bypass applicability.
inferred_payload_conflict(Rules,I,Path,F,Constructor,Args,payload(Pattern,Arity,N,Rest)) :-
    Constructor = constructor(resolved(Owner),_,Tag,Arity),
    matches_pattern(Pattern,Arity,Constructor),
    trie_lookup(I,payloads(Owner,Tag),descriptor(Owner,Tag,_,Bs,Templates)),
    modeled_feature(inferred_declaration(source(Owner,Tag,Bs,Templates))),
    nth0(N,Args,Arg), type_evidence(Rules,I,Path,F,Arg,Rest,conflict).

% Follow positions in the resolved payload type, including nested patterns.
% A qualified pattern must identify the same declaration as the selected type.
declared_selection(Rules,I,T,payload(Pattern,Arity,N,Rest),Evidence) :- !,
    constructor_slots(Rules,I,T,Constructor,Slots),
    matches_pattern(Pattern,Arity,Constructor), nth0(N,Slots,Slot),
    declared_selection(Rules,I,Slot,Rest,Evidence).
declared_selection(Rules,I,T,constructor_selection,known(Constructor)) :- !,
    constructor_slots(Rules,I,T,Constructor,_).
declared_selection(Rules,I,record(Fields),field(Label,Rest),Evidence) :- !,
    memberchk(Label-T,Fields), declared_selection(Rules,I,T,Rest,Evidence).
declared_selection(_,_,T,Selection,Evidence) :- selected_type(T,Selection,Evidence).

constructor_slots(Rules,_,singleton(B,Tag),constructor(builtin,Name,Tag,Arity),Slots) :-
    B = adt(builtin,Name,_), once(derive(Rules,constructor_payloads(B,Tag,Slots),_)), length(Slots,Arity).
constructor_slots(Rules,I,T,constructor(resolved(Owner),Owner,Tag,Arity),Slots) :-
    T = singleton(adt(owner(resolved,Owner),Owner,_),Tag),
    selected_payloads(Rules,I,T,Owner,Tag,Slots), length(Slots,Arity).

% Only bare tags resolve relative to the known scrutinee constructor. A
% qualified pattern needs its own resolution fact, including the full owner.
matches_pattern(bare(Tag),Arity,constructor(_,_,Tag,Arity)).
matches_pattern(nominal(Owner,Tag),Arity,constructor(resolved(Owner),_,Tag,Arity)).

if_parts([],[],[],omitted).
if_parts([Else],[],[],Else).
if_parts([Guard,Then|Rest],[Guard|Guards],[Then|Branches],Fallback) :-
    if_parts(Rest,Guards,Branches,Fallback).

% Every selection from the same conditional needs the same guard evidence.
% Prove that premise before looking at branch results, including when a
% well-typed guard was refused. Missing source evidence stays unknown.
conditional_guards(Rules,I,Path,F,Id,Conditions,Status) :-
    Key = divisor_conditional_guards(F,Id),
    ( trie_lookup(I,Key,Status) -> true
    ; maplist(input_evidence(Rules,I,Path,F),Conditions,Guards),
      required_type(Guards,bool,Status), trie_insert(I,Key,Status) ).

conditional_result(invalid,_,_,_,_,_,_,_,_,no_result) :- !.
conditional_result(Guards,omitted,Branches,Rules,I,Path,F,_,Selection,Evidence) :- !,
    % The implicit fallback cannot supply a result on its own. Each written
    % branch must also establish unit.
    maplist(input_evidence(Rules,I,Path,F),Branches,Bodies),
    required_type(Bodies,unit,BodyStatus),
    ( BodyStatus == invalid -> Evidence = no_result
    ; Guards = known(Cs), BodyStatus = known(Ts) ->
        once(derive(Rules,synth([],conditional(Cs,Ts,unit),T,row([],[])),_)),
        selected_type(T,Selection,Evidence)
    ; Evidence = unknown ).
conditional_result(unknown,_,_,_,_,_,_,_,_,unknown).
conditional_result(known(_),Fallback,Branches,Rules,I,Path,F,Id,Selection,Evidence) :-
    append(Branches,[Fallback],Arms), branch_type(Arms,Rules,I,Path,F,Id,Selection,Evidence).

required_type(Evidence,Required,Status) :-
    ( member(Type,Evidence), disproves_type(Type,Required) -> Status = invalid
    ; maplist(known,Evidence,Types) -> Status = known(Types)
    ; Status = unknown ).

disproves_type(known(Type),Required) :- Type \== Required.
disproves_type(no_result,_).
disproves_type(conflict,_).

% Whole-record evidence from a branch needs one established label set. Join
% those fields independently so a proved resultless field in one arm cannot
% hide a typed field in another. A projection need not ask about other labels.
branch_type(Arms,Rules,I,Path,F,Id,Selection,Evidence) :-
    ( Selection == whole ->
        type_evidence(Rules,I,Path,F,Id,labels,Shape),
        ( Shape = known(record_labels(Labels)) ->
            maplist(record_field_evidence(Rules,I,Path,F,Id),Labels,Pairs),
            complete_record(Pairs,Evidence)
        ; Shape == conflict -> width_branch_type(Arms,Rules,I,Path,F,Evidence)
        ; arms_type(Arms,Rules,I,Path,F,whole,Evidence) )
    ; Selection = payload(Pattern,Arity,_,_) ->
        % A bare tag alone cannot join payloads of different owners.
        type_evidence(Rules,I,Path,F,Id,constructor_selection,known(Constructor)),
        matches_pattern(Pattern,Arity,Constructor),
        arms_type(Arms,Rules,I,Path,F,Selection,Evidence)
    ; arms_type(Arms,Rules,I,Path,F,Selection,Evidence) ).

% Differing label sets cannot be merged field by field. A width join must
% select an original arm type that accepts every arm. Keep field selections
% on their separate evidence path, including proved resultless fields.
width_branch_type(Arms,Rules,I,Path,F,Evidence) :-
    maplist(arm_type(Rules,I,Path,F,labels),Arms,Shapes),
    ( maplist(record_labels,Shapes,LabelSets), \+ width_candidate_labels(LabelSets) -> Evidence = conflict
    ; maplist(arm_type(Rules,I,Path,F,whole),Arms,Inputs), maplist(known,Inputs,Types) ->
        ( maplist(record_width,Types,Widths) -> width_record_join(Rules,I,Types,Widths,Evidence)
        ; Evidence = conflict )
    ; Evidence = unknown ).

record_labels(known(record_labels(Labels)),Labels).
width_candidate_labels(Sets) :-
    map_list_to_pairs(length,Sets,Sized), min_member(_-Labels,Sized),
    maplist(ord_subset(Labels),Sets).

record_width(record(Fields),Width-record(Fields)) :- length(Fields,Width).

width_record_join(Rules,I,Types,Widths,Evidence) :-
    min_member(Min-_,Widths),
    findall(T,member(Min-T,Widths),Narrowest), sort(Narrowest,Candidates),
    ( maplist(comparable_bound(I,Types),Candidates) ->
        findall(T,(member(T,Candidates),once(derive_scoped(Rules,I,contributed_bound(Types,T),_))),Bounds),
        ( Bounds = [T] -> Evidence = known(T)
        ; Bounds == [] -> Evidence = conflict
        ; Evidence = unknown )
    ; Evidence = unknown ).

comparable_bound(I,Types,T) :- forall(member(A,Types),scoped_comparable(I,A,T)).

arms_type(Arms,Rules,I,Path,F,Selection,Evidence) :-
    maplist(arm_type(Rules,I,Path,F,Selection),Arms,Raw),
    complete_contextual(Rules,contextual_none,Raw,Options),
    complete_contextual(Rules,contextual_empty_vector,Options,Alternatives),
    ( memberchk(conflict,Alternatives) -> Evidence = conflict
    ; findall(T,member(known(T),Alternatives),Types),
      ( Types = [] -> Join = no_result
      ; joined_branch_types(Rules,I,Types,T) -> Join = known(T)
      ; unsupported_nominal_join(Types) -> Join = unknown
      ; Join = conflict ),
      ( Join == conflict -> Evidence = conflict
      ; memberchk(unknown,Alternatives) -> Evidence = unknown
      ; Evidence = Join ) ).

% A contextual source form needs a matching, independently typed sibling.
% Neither the observed aggregate type nor an expected type fills these holes.
complete_contextual(Rules,Hole,Raw,Alternatives) :-
    ( memberchk(Hole,Raw) ->
        ( member(known(T),Raw), contextual_sibling(Rules,Hole,T,Type) -> Completion = known(Type)
        ; Completion = unknown ),
        maplist(complete_hole(Hole,Completion),Raw,Alternatives)
    ; Alternatives = Raw ).

contextual_sibling(Rules,contextual_none,T,None) :-
    variant_base(T,Base), Base = adt(builtin,'Option',[_]),
    once(derive(Rules,contextual_constructor(Base,'None',[],None),_)).
contextual_sibling(Rules,contextual_empty_vector,T,T) :-
    T = adt(builtin,'Vec',[_]), once(derive(Rules,delayed_vector_context(T),_)).

complete_hole(Hole,Completion,Hole,Completion) :- !.
complete_hole(_,_,Evidence,Evidence).

incomplete_evidence(unknown).
incomplete_evidence(contextual_none).
incomplete_evidence(contextual_empty_vector).

% Equal witnesses include non-type shape selections (labels and constructor
% identities). Different type witnesses can join, but only by the ordinary
% nominal contribution rules, not by filling holes from compiler recovery.
joined_branch_types(_,_,[T|Rest],T) :- maplist(==(T),Rest), !.
joined_branch_types(Rules,I,Types,T) :-
    Types = [First|Rest], variant_base(First,_),
    ( source_inference(I,arms(Types),Goal,T) -> once(derive(Rules,Goal,_))
    ; once(derive(Rules,contributions(Rest,First,T),_)) ).

% The comparison has no complete rule for structural joins of different
% nominal instantiations. A shared owner with different arguments may still
% join in the compiler; failure to derive a join is not conflict evidence.
unsupported_nominal_join([First|Rest]) :-
    variant_base(First,adt(Owner,Id,Args)),
    maplist(variant_of_owner(Owner,Id),Rest,OtherArgs),
    member(Other,OtherArgs), Other \== Args.

variant_of_owner(Owner,Id,T,Args) :- variant_base(T,adt(Owner,Id,Args)).

arm_type(Rules,I,Path,F,Selection,Arm,Evidence) :- type_evidence(Rules,I,Path,F,Arm,Selection,Evidence).

% Equality completes a literal empty vector only from an independently
% typed vector peer. A pending *local read* is not this source form.
operator_context(Rules,binary(Op),Raw,Inputs) :-
    memberchk(Op,['Equal','NotEqual']), !,
    ( memberchk(contextual_empty_vector,Raw), member(known(T),Raw), T \= adt(builtin,'Vec',[_]) ->
        Inputs = [no_result]
    ; complete_contextual(Rules,contextual_empty_vector,Raw,Inputs) ).
operator_context(_,_,Inputs,Inputs).

operator_inputs(I,Id,binary(Op),[L,R]) :-
    Op \== 'PipeGreater', trie_lookup(I,numeric_shape_children(Id),[L,R]).
operator_inputs(I,Id,prefix(_),[Child]) :- trie_lookup(I,prefix_operand(Id),Child).
input_evidence(Rules,I,Path,F,Id,Type) :- type_evidence(Rules,I,Path,F,Id,whole,Type).
known(known(T),T).
