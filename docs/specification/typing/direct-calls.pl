:- module(direct_calls, [index_calls/3, check_call/6, check_pipeline/7, fixed_pipeline_declaration/6, ground_signature_result/3, check_recovery/4, check_argument_block_refusal/6, remember_refused_callable/3, explicit/2]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('source-payloads.pl').
:- use_module('source-variance.pl').
:- use_module('handler-certificates.pl').
:- use_module('fixed-helpers.pl', [check_selected_query/9]).
:- use_module('schema-certificates.pl',[schema_comparable/3]).
:- use_module('operator-certificates.pl',[direct_divisor_refusal/5, static_value_refusal/5]).
:- use_module('selection-boundary.pl').
:- use_module('pattern-visibility.pl',[index_pattern_visibility/2]).
:- use_module(library(dcg/basics),[blanks//0]).

% A local callable can shadow a same-named function. Use the selected
% declaration identity, never a lookup by spelling.
index_calls(Index,Path,Facts) :-
    maplist(index(Index,Path),Facts), index_source_classes(Index,Facts),
    index_pattern_visibility(Index,Facts).

% Duplicate labels have their own diagnostic; type recovery selects the
% first occurrence in the written literal.
index_literal_fields(_,_,[],[]) :- !.
index_literal_fields(I,N,[Label|Labels],[Child|Children]) :-
    Slot = literal_field(N,Label),
    ( trie_lookup(I,Slot,_) -> true ; trie_insert(I,Slot,child(Child)) ),
    index_literal_fields(I,N,Labels,Children).

index(Index,Path,Fact) :-
    ( Fact = signature(Id,Name,Params,T,Effects,Failed) ->
        store(Index,Path,signature(Id),signature(Name,Params,T,Effects)),
        trie_insert(Index,signature_name(Id),Name),
        index_divisor_parameters(Index,Path,Id,Params),
        store(Index,Path,body_failure(Id),Failed)
    ; Fact = external_signature(Id,_,Name,Params,T,Effects) ->
        store(Index,Path,signature(Id),signature(Name,Params,T,Effects)),
        trie_insert(Index,signature_name(Id),Name),
        store(Index,Path,external_declaration(Id),true)
    ; Fact = declared_nominal_row(Id,Builtins,Nominals) ->
        store(Index,Path,declared_nominal_row(Id),row(Builtins,Nominals))
    ; Fact = declaration_owner(Id,Package,Module) ->
        store(Index,Path,declaration_owner(Id),owner(Package,Module))
    ; Fact = source_adt(Id,Params,Variants) ->
        findall(V,member(variant(V,_),Variants),Names), sort(Names,Tags),
        length(Params,Arity), store(Index,Path,source_adt(Id),universe(Arity,Tags)),
        index_variants(Index,Id,Params,Variants),
        % Loaded projects include scoped declarations alongside short
        % prelude IDs. A short ID there does not establish local visibility.
        ( sub_atom(Id,_,_,_,'::') -> trie_update(Index,scoped_source_types,true) ; true )
    ; Fact = omitted(Id,Keys,Result) ->
        ( Result == true -> store(Index,Path,inferred_result(Id),true) ; true ),
        forall(member(Key,Keys),store(Index,Path,omitted_parameter(Id,Key),true))
    ; Fact = binders(Id,Ns,E) -> store(Index,Path,binders(Id),binders(Ns,E))
    ; Fact = node(F,Id,K,Children,E,A,_) -> store(Index,Path,node(Id),value(F,K,E,A)),
        index_handler_node(Index,Fact),
        ( Fact = node(_,_,binary('PipeGreater'),[_,Right],_,_,_) ->
            store(Index,Path,pipeline_rhs(Right),true),
            store(Index,Path,pipeline_children(Id),Children)
        ; K = prefix(Op), Children = [Child] ->
            store(Index,Path,prefix_operand(Id),Child),
            ( Op == 'Negate' -> store(Index,Path,negated_operand(Id),Child) ; true )
        ; ( K = binary(_) ; memberchk(K,[begin,branch,if,match]) ) ->
            store(Index,Path,numeric_shape_children(Id),Children),
            ( K = binary(Op), Children = [Left,Right], modeled_feature(divisor(Op,dynamic)) ->
                store(Index,Path,divisor_parent(Right),parent(F,Op,Left)) ; true )
        ; K = record(Labels) -> index_literal_fields(Index,Id,Labels,Children)
        ; Fact = node(_,_,field(_),[Base],_,_,_) -> store(Index,Path,field_base(Id),Base)
        ; Fact = node(_,_,apply(_),[Child],_,_,_) -> store(Index,Path,applied(Id),Child), trie_update(Index,applied_by(Child),Id)
        ; Fact = node(_,_,call,[C|Args],_,_,Labels) ->
            trie_update(Index,consumer(C),Id),
            store(Index,Path,call_callee(Id),C),
            store(Index,Path,constructor_arguments(Id),Args),
            ( trie_lookup(Index,pipeline_rhs(Id),true) ->
                store(Index,Path,pipeline_call(Id),site(C,Args,Labels)) ; true ),
            ( Args = [Arg] -> store(Index,Path,unary(Id),invocation(C,Arg,Labels)) ; true )
        ; true )
    ; Fact = decision(Id,Name,Declaration,Arity,Admitted,Args) ->
        store(Index,Path,decision(Id),decision(Name,Declaration,Arity,Admitted,Args))
    ; Fact = refused_pipeline_target(Id) ->
        store(Index,Path,refused_pipeline_target(Id),true)
    ; Fact = refused_operator_operand(Id) ->
        store(Index,Path,refused_operator_operand(Id),true)
    ; Fact = operator_integer_token(Id,Value) ->
        store(Index,Path,operator_integer_token(Id),Value)
    ; Fact = refused_literal_operand(Id,Reason) ->
        store(Index,Path,refused_literal_operand(Id),Reason)
    ; Fact = refused_divisor(Id,Op) ->
        store(Index,Path,refused_divisor(Id),Op)
    ; Fact = blocked_selection(Id,Namespace,Reason) ->
        store(Index,Path,blocked_selection(Id,Namespace,Reason),true)
    ; Fact = selected_constructor(Id,Owner,Type,Variant) ->
        store(Index,Path,selected_constructor(Id),selected(Owner,Type,Variant))
    ; Fact = runtime_constructor(Id,Payloads) ->
        store(Index,Path,runtime_constructor(Id),Payloads)
    ; Fact = runtime_constructor_template(Id,Arity,Payloads) ->
        store(Index,Path,runtime_constructor_template(Id),template(Arity,Payloads))
    ; Fact = selected_constructor_alias(Id,Terminal) ->
        store(Index,Path,selected_constructor_alias(Id),Terminal)
    ; Fact = exposed_constructor_payloads(Id,Types) ->
        store(Index,Path,exposed_constructor_payloads(Id),Types)
    ; Fact = projected_constructor(Id,Committed) ->
        store(Index,Path,projected_constructor(Id),Committed)
    ; Fact = schema_callable(Id,Identity,Direction,Format,Record) ->
        store(Index,Path,schema_callable(Id),schema(Identity,Direction,Format,Record))
    ; Fact = schema_operation(Id,Identity,Shape,Admitted) ->
        store(Index,Path,schema_operation(Id),resolved(Identity,Shape,Admitted))
    ; Fact = schema_selection_failure(Id,Reason) ->
        store(Index,Path,schema_selection_failure(Id),Reason)
    ; Fact = handler_entry(Id,Pos,Name,Effect,Ps,Retained,Args,Admitted) ->
        store(Index,Path,handler_entry(Id,Pos),entry(Name,Effect,Ps,Retained,Args,Admitted)),
        trie_update(Index,nominal_effect(Effect),true),
        index_handler_arguments(Index,Id,Pos,Args,Admitted)
    ; Fact = handler_selection_failure(Id,Pos,Reason) ->
        store(Index,Path,handler_selection_failure(Id,Pos),Reason)
    ; Fact = handler_signature_gap(Id,Pos,Reason) ->
        store(Index,Path,handler_signature_gap(Id,Pos),Reason)
    ; Fact = performed(Id,Effect,Name,Ps,Return,Admitted) ->
        store(Index,Path,performed(Id),operation(Effect,Name,Admitted)),
        index_operation_signature(Index,Path,Id,Effect,Name,Ps,Return),
        trie_update(Index,nominal_effect(Effect),true)
    ; Fact = operation_selection_failure(Id,Reason) ->
        store(Index,Path,operation_selection_failure(Id),Reason)
    ; Fact = operation_signature_gap(Id,Reason) ->
        store(Index,Path,operation_signature_gap(Id),Reason)
    ; Fact = pipeline_decision(Id,Name,Declaration,Arity,Admitted,Args) ->
        store(Index,Path,pipeline_decision(Id),decision(Name,Declaration,Arity,Admitted,Args))
    ; Fact = arm(Id,Arm,P) -> store(Index,Path,arm(Id,Arm),P),
        index_divisor_pattern(Index,Path,P,subject(Id,Arm),[])
    ; Fact = selected_pattern(Id,Arm,Steps,Owner,Tag) ->
        reverse(Steps,Reversed), store(Index,Path,selected_pattern(Id,Arm,Reversed),selected(Owner,Tag))
    ; Fact = match_binding(F,Key,T) -> store(Index,Path,match_binding(F,Key),T)
    ; Fact = completed_local(F,Key,T) -> store(Index,Path,completed_local(F,Key),T)
    ; Fact = deferred(Id) -> store(Index,Path,defer_line(Id),true)
    ; Fact = decompose(Id,Annotated,P) -> store(Index,Path,decompose(Id),let(Annotated,P)),
        index_divisor_pattern(Index,Path,P,let(Id,Annotated),[])
    ; Fact = written_local_annotation(Id,Text) -> store(Index,Path,written_local_annotation(Id),Text)
    ; Fact = resolved_local_annotation(Id,Type) -> store(Index,Path,resolved_local_annotation(Id),Type)
    ; Fact = helper(Id,Name) -> store(Index,Path,helper(Id),Name)
    ; Fact = local_target(Id,K) -> store(Index,Path,local_target(Id),K)
    ; Fact = root(F,let(P,Annotation),Init), P = binding(Key,Name) ->
        ( Annotation == none -> store(Index,Path,alias_candidate(F,Key),Name), Annotated = false
        ; Annotated = true ),
        index_divisor_pattern(Index,Path,P,let(Init,Annotated),[])
    ; Fact = scheme_alias_binding(F,K,D) -> store(Index,Path,scheme_alias_binding(F,K),D)
    ; Fact = resolved_type_arguments(Id,Types) -> store(Index,Path,resolved_type_arguments(Id),Types)
    ; Fact = selected_fixed_alias(Id,D,Name) -> store(Index,Path,selected_fixed_alias(Id),alias(D,Name))
    ; Fact = selected_scheme_alias(Id,D,Source) -> store(Index,Path,selected_scheme_alias(Id),alias(D,Source))
    ; Fact = scheme_alias_initializer(Id,D,Source) -> store(Index,Path,scheme_alias_initializer(Id),alias(D,Source))
    ; Fact = handler_clause(F,_,_,Params,_,Failed) ->
        index_divisor_parameters(Index,Path,F,Params),
        store(Index,Path,body_failure(F),Failed)
    ; Fact = module_initializer(F,_,Failed) ->
        store(Index,Path,module_initializer(F),true),
        store(Index,Path,body_failure(F),Failed)
    ; Fact = published_module_value(Key,T) -> store(Index,Path,published_module_value(Key),T)
    ; Fact = module_value_reference(Id,Key) -> store(Index,Path,module_value_reference(Id),Key)
    ; Fact = reference(Id,Key) -> store(Index,Path,reference(Id),Key)
    ; Fact = value_instance(Id,Ts,T) -> store(Index,Path,value_instance(Id),selection(Ts,T))
    ; Fact = instance(Id,Ts,Rows,T) -> store(Index,Path,instance(Id),instance(Ts,Rows,T))
    ; true ).

% The wire repeats the declaration at every selection. Compare its ground
% signature explicitly: SWI-Prolog versions differ on reinserting a trie key
% with the same value. The shared type view still decodes the result once.
index_operation_signature(I,Path,Id,Effect,Name,Params,Result) :-
    Key = operation_signature(Effect,Name), Signature = signature(Params,Result),
    ( trie_lookup(I,Key,Previous) ->
        ( Previous == Signature -> true
        ; invalid(Path,Id,conflicting_operation_signature(Effect,Name)) )
    ; trie_insert(I,Key,Signature) ).

% Type evidence uses lexical declaration keys, not the types of pattern reads.
% These origins must be available before checking diagnostic observations.
index_divisor_parameters(I,Path,F,Params) :-
    forall(member(param(Key,_,false,Wire),Params),
           ( Slot = divisor_parameter(F,Key),
             ( trie_lookup(I,Slot,_) -> throw(error(invalid_certificate(Path,Key,duplicate_declaration),
                         'Compare the resolved parameter keys with the declarations in this body'))
             ; trie_insert(I,Slot,Wire) ) )).

index_divisor_pattern(I,Path,Pattern,Origin,Reversed) :-
    index_divisor_pattern(I,Path,Pattern,Origin,Reversed,outside).

index_divisor_pattern(I,Path,binding(Key,_),Origin,Reversed,Scope) :- !,
    reverse(Reversed,Steps),
    ( Scope == repeated_field -> Check = incompatible
    ; Scope = constructor(Check) -> true
    ; Check = none ),
    store(I,Path,divisor_binding(Key),binding(Origin,Steps,Check)).
index_divisor_pattern(I,Path,fields(Fields),Origin,Reversed,Scope) :- !,
    forall(member(Label-P,Fields),
           ( record_pattern_scope(I,Origin,Reversed,Label,Scope,ChildScope),
             index_divisor_pattern(I,Path,P,Origin,[field(Label)|Reversed],ChildScope) )).
index_divisor_pattern(I,Path,variant(Names,Args),Origin,Reversed,Scope) :- !,
    constructor_pattern_scope(I,Origin,Reversed,Names,Args,Scope,ChildScope),
    length(Args,Arity),
    forall(nth0(N,Args,P),
           index_divisor_pattern(I,Path,P,Origin,[payload(Names,Arity,N)|Reversed],ChildScope)).
index_divisor_pattern(_,_,_,_,_,_).

% Outside a constructor, only the first occurrence of a record field can
% supply independent type evidence. Inside a constructor its entire pattern
% is checked, including duplicate fields, before selecting any payload.
record_pattern_scope(I,Origin,Reversed,Label,outside,Scope) :- !,
    Slot = divisor_pattern_field(Origin,Reversed,Label),
    ( trie_lookup(I,Slot,true) -> Scope = repeated_field
    ; trie_insert(I,Slot,true), Scope = outside ).
record_pattern_scope(_,_,_,_,Scope,Scope).

constructor_pattern_scope(I,Origin,Reversed,Names,Args,outside,constructor(branch(Fields))) :- !,
    reverse(Reversed,Fields),
    trie_insert(I,divisor_pattern_branch(Origin,Fields),variant(Names,Args)).
constructor_pattern_scope(_,_,_,_,_,repeated_field,constructor(incompatible)) :- !.
constructor_pattern_scope(_,_,_,_,_,Scope,Scope).

store(Index,Path,Key,Value) :-
    ( trie_lookup(Index,Key,_) -> invalid(Path,Key,duplicate_fact)
    ; trie_insert(Index,Key,Value) ).

% A retained decision distinguishes parameter checking from a malformed
% type list that exited before the consumer supplied any context. One
% independently readable argument suffices; the other need not resolve.
check_recovery(Rules,I,Path,Facts) :-
    forall((member(node(F,N,call,[C,A],_,_,Effects),Facts),
            trie_lookup(I,decision(N),decision(_,some(D),Arity,Ok,Es)),
            trie_lookup(I,node(C),value(F,apply(Written),_,_)),
            trie_lookup(I,binders(D),binders([X,Y],none)), Written = [_,_],
            trie_lookup(I,signature(D),signature(_,[param(_,_,false,rigid(_,B))],_,_)),
            nth0(J,[X,Y],B), nth0(J,Written,Text), explicit(Text,T), modeled_feature(literal(T)),
            trie_lookup(I,unary(A),invocation(Inner,Arg,Row)),
            trie_lookup(I,decision(A),decision(_,some(H),InnerArity,InnerOk,InnerEs)),
            trie_lookup(I,node(Inner),value(F,apply([S]),_,_)),
            trie_lookup(I,binders(H),binders([K],some(_))),
            trie_lookup(I,signature(H),signature(_,[param(_,_,false,V)],V,_)), V = rigid(_,K),
            explicit(S,U), modeled_feature(literal(U)), T \== U,
            trie_lookup(I,node(Arg),value(F,_,_,U))),
        ( trie_lookup(I,node(A),value(F,call,Expected,Actual)),
          trie_lookup(I,node(Arg),value(F,_,Hint,_)),
          ( Arity == true, InnerArity == true, InnerOk == true, InnerEs == [evidence(Arg,accepted)],
            Hint == U, Actual == none, Ok == false, Es = [evidence(A,Status)],
            \+ trie_lookup(I,instance(C),_), \+ trie_lookup(I,instance(Inner),_),
            derive(Rules,recovered_argument(T,U,Expected,Status,Row,Effects),_) -> true
          ; invalid(Path,N,recovered_argument(A,T,U,Expected)) ) )).

check_call(Rules,Index,Path,Body,Fact,Status) :-
    Fact = node(_,Id,call,_,_,_,_),
    ( trie_lookup(Index,decision(Id),Decision) ->
        check_invocation(Rules,Index,Path,Body,Decision,Fact,Status)
    ; Status = unsupported ).

% The RHS has the invocation's own effects and decision. Its standalone
% syntax does not have a separately synthesized type.
check_pipeline(Rules,I,Path,Body,node(F,N,binary('PipeGreater'),Children,Context,Actual,PipeEffects),Role,Status) :-
    ( Children = [_,Right], trie_lookup(I,refused_pipeline_target(Right),true) ->
        Role = none,
        ( trie_lookup(I,node(Right),value(F,missing,_,_)) -> Status = unsupported
        ; Body = body(F,_,true,_), Actual == none, PipeEffects == [],
          pipeline_target_form(I,F,Right,Shape),
          once(derive(Rules,pipeline_target_refusal(Shape),_)) -> Status = refused
        ; invalid(Path,N,pipeline_target_refusal(Right,Actual,PipeEffects)) )
    ; pipeline_invocation(Rules,I,F,Children,rhs(Right,C,Decision),Arguments,Effects) ->
        check_invocation(Rules,I,Path,Body,Decision,node(F,N,call,[C|Arguments],Context,Actual,Effects),Status),
        ( memberchk(Status,[admitted,refused]) ->
            trie_lookup(I,node(Right),value(F,call,RightContext,RightActual)),
            ( RightContext == none, RightActual == none, PipeEffects == [] -> true
            ; invalid(Path,N,pipeline_observation(RightContext,RightActual,PipeEffects)) )
        ; true ),
        Role = rhs(Right,C,Decision)
    ; Status = unsupported, Role = none ).

pipeline_invocation(Rules,I,F,[Left,Right],rhs(Right,C,Decision),Arguments,Effects) :-
    \+ trie_lookup(I,refused_pipeline_target(Right),true),
    trie_lookup(I,pipeline_call(Right),site(C,Written,Effects)),
    trie_lookup(I,node(Right),value(F,call,_,_)),
    trie_lookup(I,node(C),value(F,name([_|_]),_,_)),
    trie_lookup(I,pipeline_decision(Right),Decision),
    once(derive(Rules,pipeline_arguments(Left,Written,Arguments),_)).

% Check target eligibility at each pipeline. Only the resolved fixed
% declaration supplies the type, independently of argument admission and
% the pipeline's reported types or hints.
fixed_pipeline_declaration(Rules,I,Path,F,N,D) :-
    trie_lookup(I,pipeline_children(N),Children),
    pipeline_invocation(Rules,I,F,Children,rhs(_,C,decision(Symbol,some(D),_,_,_)),_,_),
    \+ trie_lookup(I,local_target(C),_),
    \+ trie_lookup(I,binders(D),_), \+ trie_lookup(I,inferred_result(D),true),
    invocation_name(I,Path,F,C,some(D),Symbol,Name),
    trie_lookup(I,signature_name(D),Name),
    declared_target(Rules,I,F,C,D,Name).

ground_signature_result(I,D,Result) :-
    trie_lookup(I,signature(D),signature(_,_,Return,_)),
    ground_type(Return,Result).

% Syntactic eligibility uses resolved core forms, not the right-hand
% expression's type or the checker diagnostic's textual reason.
pipeline_target_form(I,F,Right,Shape) :-
    trie_lookup(I,node(Right),value(F,Form,_,_)),
    ( Form == call ->
        trie_lookup(I,pipeline_call(Right),site(C,_,_)),
        trie_lookup(I,node(C),value(F,Callee,_,_)),
        ( ( Callee = name(_) ; Callee = local(_,_) ) -> Shape = call(name)
        ; Shape = call(other) )
    ; Shape = expression ).

check_invocation(Rules,Index,Path,Body,DecisionFact,node(F,Id,call,Children,Context,Actual,Effects),Status) :-
    ( check_explicit_arity(Rules,Index,Path,node(F,Id,call,Children,Context,Actual,Effects),DecisionFact) -> Status = refused
    ; check_omitted_alias_arity(Rules,Index,Path,node(F,Id,call,Children,Context,Actual,Effects),DecisionFact) -> Status = refused
    ; check_argument_block_refusal(Rules,Index,Path,Body,node(F,Id,call,Children,Context,Actual,Effects),DecisionFact) -> Status = refused
    ; check_uncommitted_argument(Rules,Index,Path,Body,node(F,Id,call,Children,Context,Actual,Effects),DecisionFact) -> Status = refused
    ; DecisionFact = decision(_,some(D),_,_,_),
      trie_lookup(Index,declaration_owner(D),owner(std,'std::prelude')),
      trie_lookup(Index,signature(D),signature(H,_,_,[])),
      memberchk(H,[vec_len,vec_is_empty,list_is_empty]),
      Children = [C|Args], declared_target(Rules,Index,F,C,D,H) ->
        check_selected_query(Rules,Index,Path,F,Id,H,Args,invocation(Actual,Effects,DecisionFact),Status)
    ; DecisionFact = decision(_,some(D),_,_,_), provider_state_declaration(Index,D,Operation) ->
        check_provider_state(Rules,Index,Path,F,Id,Operation,Children,Context,Actual,Effects,DecisionFact,Status)
    ; DecisionFact = decision('channel::bounded',runtime,_,_,_) ->
        check_bounded(Rules,Index,Path,F,Id,Children,Context,Actual,Effects,DecisionFact,Status)
    ; DecisionFact = decision('channel::recv',runtime,_,_,_) ->
        check_receive(Rules,Index,Path,F,Id,Children,Context,Actual,Effects,DecisionFact,Status)
    ; DecisionFact = decision(Symbol,Origin,Arity,Admitted,Evidence),
      Children = [Callee|Ids],
      invocation_name(Index,Path,F,Callee,Origin,Symbol,Name),
      invocation_signature(Rules,Index,Path,Body,F,Id,Callee,Name,Origin,Ids,Evidence,Key,Raw,Open),
      close_signature(Rules,Index,Path,Id,F,Key,Callee,Ids,Raw,Open,Source,Declared),
      sort(Declared,Labels),
      invocation_row(Index,Path,site(F,Id,Body),Origin,Labels,Row,RowKind),
      call_types(Rules,Index,Path,Id,F,selected(Key,Name),Callee,Source,Mode,Ps,Result),
      ( RowKind == builtin ; Mode == fixed ) ->
        ( matches_arity(Ps,Ids) -> Count = true ; Count = false ),
        ( Count == Arity -> true ; invalid(Path,Id,arity(Count,Arity)) ),
        ( Key = local(K), trie_lookup(Index,refused_callable(F,K),Initializer) ->
            check_refused_local_call(Index,Path,Id,K,Initializer,Actual,Result,Admitted,Effects),
            Status = refused
        ; ( arguments(Index,F,Ids,Ps,Evidence,Mode,Args) -> true
          ; invalid(Path,Id,arguments(Name,Ids,Ps,Evidence)) ),
          check_fixed_divisor_arguments(Rules,Index,Path,F,Id,Mode,Admitted,Evidence),
          ( Actual == none -> Status = missing
          ; \+ complete(Actual,Result) -> invalid(Path,Id,result(Result,Actual))
          ; maplist(argument,Args,As), invocation_inputs(Index,Key,Ps,Result,As),
            supported(Mode,Ps,Result,As,Context) ->
            Goal = synth(direct(Key,Ps,Result,Row),call(Key,As),Result,Row),
            ( once(derive_scoped(Rules,Index,Goal,_)) -> Decision = accepted ; Decision = rejected ),
            ( Decision == accepted, Admitted == true -> Status = admitted,
                expected_call_effects(Rules,RowKind,Labels,Expected),
                index_fixed_arguments(Index,F,Id,Mode,Ids,Ps)
            ; Decision == rejected, Admitted == false -> Status = refused, Expected = []
            ; invalid(Path,Id,admission(Goal,Decision,Admitted)) ),
            sort(Effects,Observed),
            ( Observed == Expected -> true
            ; invalid(Path,Id,direct_effects(Expected,Observed)) )
          ; Status = unsupported ) )
    ; Status = unsupported ).

% Evidence is already aligned with the effective argument list. That list
% includes the injected argument of a pipeline. This proof does not trace
% value provenance through blocks, bindings or enclosing operators.
check_fixed_divisor_arguments(Rules,I,Path,F,N,fixed,Admitted,Evidence) :- !,
    forall(member(evidence(Arg,S),Evidence),
           ( direct_divisor_refusal(Rules,I,Path,F,Arg) ->
               ( S == rejected, Admitted == false -> record_direct_divisor_refusal(I,F,N)
               ; invalid(Path,N,divisor_argument_refusal(Arg,S,Admitted)) )
           ; true )).
check_fixed_divisor_arguments(_,_,_,_,_,_,_,_).

% Only an ordinary call can supply the annotated-initializer witness below.
% A synthetic invocation uses the pipeline node ID for reporting instead.
record_direct_divisor_refusal(I,F,N) :-
    ( trie_lookup(I,node(N),value(F,call,_,_)) -> trie_update(I,divisor_refused_call(N),true)
    ; true ).

% Publish the refusal witness only after visiting the exact annotated root.
% The callable's written type still supplies context, not an evaluated value.
remember_refused_callable(I,root(F,let(binding(K,_),some(_)),N),node(F,N,call,_,_,_,_)) :-
    trie_lookup(I,divisor_refused_call(N),true),
    trie_lookup(I,resolved_local_annotation(N),fn(_,_,_,_)),
    trie_lookup(I,decision(N),decision(_,some(_),_,_,_)), !,
    trie_insert(I,refused_callable(F,K),N).
remember_refused_callable(_,_,_).

check_refused_local_call(I,Path,N,K,Initializer,Actual,Result,Admitted,Effects) :-
    ( Admitted == false, Effects == [] -> true
    ; invalid(Path,N,local_callable_refusal(K,Initializer,Admitted,Effects)) ),
    ( ( Actual == none ; complete(Actual,Result) ) -> true
    ; invalid(Path,N,result(Result,Actual)) ),
    check_refused_handler_argument(I,Path,N).

% A selected source signature fixes value arity before substitution or row
% solving. The result, instance and invocation effects are observations,
% never premises for deciding whether the supplied slots match.
check_explicit_arity(Rules,I,Path,node(F,N,call,[C|Ids],_,Actual,Effects),
        decision(Symbol,some(D),Arity,Admitted,_)) :-
    trie_lookup(I,node(C),value(F,apply(Texts),_,_)), trie_lookup(I,applied(C),Leaf),
    trie_lookup(I,binders(D),binders(Names,_)), Names = [_|_], same_length(Names,Texts),
    decision_name(I,some(D),Symbol,H),
    trie_lookup(I,signature(D),signature(H,Parameters,_,_)),
    maplist(fixed_template,Parameters,Params),
    \+ same_length(Params,Ids),
    maplist(explicit,Texts,_), scheme_target(Rules,I,Path,F,Leaf,D,H),
    once(derive(Rules,fixed_arity_refusal(Params,Ids),_)),
    ( trie_lookup(I,instance(C),_) -> Committed = true ; Committed = false ),
    ( Arity == false, Admitted == false, Actual == none, Effects == [], Committed == false -> true
    ; invalid(Path,N,explicit_value_arity(Arity,Admitted,Actual,Effects,Committed)) ).

% Ordinary value arity still follows the selected declaration when its
% type arguments are omitted. Restrict this check to ordinary-only aliases;
% joint schemes have a separate refusal boundary for omitted arguments.
check_omitted_alias_arity(Rules,I,Path,node(F,N,call,[C|Ids],_,Actual,Effects),
        decision(Symbol,some(D),Arity,Admitted,_)) :-
    trie_lookup(I,selected_scheme_alias(C),_),
    trie_lookup(I,binders(D),binders([_|_],none)),
    decision_name(I,some(D),Symbol,H),
    trie_lookup(I,signature(D),signature(H,Parameters,_,_)),
    maplist(fixed_template,Parameters,Params),
    \+ same_length(Params,Ids),
    scheme_target(Rules,I,Path,F,C,D,H),
    once(derive(Rules,fixed_arity_refusal(Params,Ids),_)),
    ( trie_lookup(I,instance(C),_) -> Committed = true ; Committed = false ),
    ( Arity == false, Admitted == false, Actual == none, Effects == [], Committed == false -> true
    ; invalid(Path,N,omitted_alias_value_arity(Arity,Admitted,Actual,Effects,Committed)) ).

% A refused non-tail line in an ordinary argument block rules out admission
% before the block's tail type, callback rows, or pending locals can matter.
check_argument_block_refusal(Rules,I,Path,body(F,_,Failed,_),node(F,N,call,[C|Ids],_,_,Effects),
        decision(Symbol,some(D),Arity,Admitted,Evidence)) :-
    trie_lookup(I,node(N),value(F,call,_,_)), \+ trie_lookup(I,pipeline_rhs(N),true),
    trie_lookup(I,node(C),value(F,apply(Texts),_,_)), trie_lookup(I,applied(C),Leaf),
    trie_lookup(I,binders(D),binders(Names,_)), Names = [_|_], same_length(Names,Texts),
    decision_name(I,some(D),Symbol,H),
    trie_lookup(I,signature(D),signature(H,Params,_,_)),
    same_length(Params,Ids), maplist(fixed_template,Params,_), maplist(explicit,Texts,_),
    once((member(A,Ids), rejected_argument_block(Rules,I,Path,F,A))),
    scheme_target(Rules,I,Path,F,Leaf,D,H),
    ( trie_lookup(I,instance(C),_) -> Committed = true ; Committed = false ),
    ( Failed == true, Arity == true, Admitted == false, Effects == [], Committed == false,
      nth0(J,Ids,A), nth0(J,Evidence,evidence(A,rejected)) -> true
    ; invalid(Path,N,argument_block_refusal(A,Failed,Arity,Admitted,Effects,Committed,Evidence)) ).

rejected_argument_block(Rules,I,Path,F,A) :-
    trie_lookup(I,node(A),value(F,begin,_,_)),
    trie_lookup(I,numeric_shape_children(A),Lines),
    length(Lines,Count), Count =< 32,
    append(Before,[Line,Next|After],Lines),
    \+ trie_lookup(I,defer_line(Line),true),
    refused_argument_line(Rules,I,Path,F,Line),
    same_length(Before,Unchecked), maplist(=(unexamined),Unchecked),
    append(Unchecked,[refused,Next|After],Witness),
    once(derive(Rules,refused_argument_prefix(Witness),_)).

refused_argument_line(Rules,I,Path,F,Line) :-
    static_value_refusal(Rules,I,Path,F,Line).
refused_argument_line(_,I,_,F,Line) :-
    trie_lookup(I,node(Line),value(F,K,_,_)),
    ( K == call ->
        \+ trie_lookup(I,pipeline_rhs(Line),true),
        trie_lookup(I,call_callee(Line),Callee), blocked_call(I,F,Line,Callee,_)
    ; ( K = name(_) ; K = apply(_) ), blocked_value(I,F,Line,_) ).

% Read the type constructor and its written ordinary arguments, not any
% type recovered for the initializer. Only compiler-owned unqualified
% constructors and lists of primitive arguments are in this comparison.
refused_argument_line(Rules,I,_,F,Line) :-
    trie_lookup(I,written_local_annotation(Line),Text),
    trie_lookup(I,decompose(Line),let(true,_)),
    trie_lookup(I,node(Line),value(F,_,_,_)),
    atom_length(Text,Size), Size =< 128,
    atom_codes(Text,Codes),
    phrase(written_annotation_arguments(Name,Arguments),Codes),
    modeled_feature(immutable(Name,Arity)),
    length(Parameters,Arity), maplist(=(parameter),Parameters),
    once(derive(Rules,fixed_arity_refusal(Parameters,Arguments),_)).

written_annotation_arguments(Name,Args) -->
    ( unary_name(Name) ; binary_name(Name) ), blanks,
    ( "<", blanks, written_primitive_arguments(Args), ">" ; { Args = [] } ).

written_primitive_arguments([T|Ts]) --> written_primitive(T), blanks,
    ( ",", blanks, written_primitive_arguments(Ts) ; { Ts = [] } ).

% One incompatible closed argument refutes an explicit application even
% when another parameter depends on an unsolved row. The recovered result
% is not a committed type instance, and is not compared by this rule.
check_uncommitted_argument(Rules,I,Path,body(F,_,_,_),node(F,N,call,[C|Ids],_,_,Effects),
        decision(Symbol,some(D),Arity,Admitted,_)) :-
    \+ trie_lookup(I,instance(C),_),
    trie_lookup(I,node(C),value(F,apply(Texts),_,_)), trie_lookup(I,applied(C),Leaf),
    maplist(explicit,Texts,Ts),
    trie_lookup(I,binders(D),binders(Names,_)), Names = [_|_], same_length(Names,Ts),
    decision_name(I,some(D),Symbol,H),
    trie_lookup(I,signature(D),signature(H,Parameters,R,_)),
    same_length(Parameters,Ids), maplist(fixed_template,Parameters,Params),
    declaration_binders(Names,[R|Params],Keys), maplist(observed_type,Keys,Bs),
    once((nth0(J,Ids,A), nth0(J,Params,Raw), complete(Raw,Template),
          modeled_feature(ordered(Bs,Ts,[Template])),
          once(derive(Rules,instantiate(Bs,Ts,Template,P),_)),
          independent_closed_argument(Rules,I,F,A,U),
          scoped_comparable(I,U,P), \+ once(derive_scoped(Rules,I,assignable(U,P),_)))),
    scheme_target(Rules,I,Path,F,Leaf,D,H),
    ( Arity == true, Admitted == false, Effects == [] -> true
    ; invalid(Path,N,explicit_refusal(A,P,U,Arity,Admitted,Effects)) ).

fixed_template(param(_,_,false,T),T).

independent_closed_argument(Rules,I,F,A,T) :-
    trie_lookup(I,node(A),value(F,K,_,Wire)),
    ( modeled_feature(literal(K)) -> once(derive(Rules,synth([],literal(K),T,row([],[])),_))
    ; K = local(Key,Name), \+ trie_lookup(I,omitted_parameter(F,Key),true),
      trie_lookup(I,signature(F),signature(_,Params,_,_)), memberchk(param(Key,Name,false,Declared),Params),
      complete(Declared,T), modeled_feature(literal(T)) ),
    complete(Wire,T).

invocation_inputs(I,schema(_,_),Ps,R,Args) :- !,
    type_term(R), maplist(schema_argument(I),Args,Ps).
invocation_inputs(I,runtime([channel,Kind]),Ps,R,Args) :-
    ( modeled_feature(receiver_list_selection(Kind)) -> true
    ; modeled_feature(receiver_pair_selection(Kind)) ), !,
    type_term(R), selection_inputs(I,Args,Ps).
invocation_inputs(I,_,Ps,R,Args) :- modeled_feature(scoped_direct(I,Ps,R,Args)).


% The selected runtime Receiver is invariant even though it has no source
% payload descriptor. This is local to signatures with verified ownership.
selection_inputs(_, [], _).
selection_inputs(_, [arg(A,extra)|As], []) :-
    type_term(A), selection_inputs(_,As,[]).
selection_inputs(I,[arg(A,accepted)|As],[P|Ps]) :-
    ( scoped_comparable(I,A,P) -> true
    ; selection_endpoint(Family,AI,A), selection_endpoint(Family,PI,P),
      maplist(type_term,[AI,PI]) ),
    selection_inputs(I,As,Ps).

schema_argument(I,arg(A,_),P) :- type_term(P), schema_comparable(I,A,P).

index_fixed_arguments(I,F,N,fixed,Ids,Ps) :- trie_lookup(I,standalone_call(N),true), !,
    index_fixed_arguments(I,F,Ids,Ps).
index_fixed_arguments(_,_,_,_,_,_).

index_fixed_arguments(I,F,[Id|Ids],[P|Ps]) :- !,
    ( P = rest(T) -> Rest = [P] ; T = P, Rest = Ps ),
    ( trie_lookup(I,node(Id),value(F,local(_,_),_,_)) -> trie_insert(I,fixed_argument(Id),T)
    ; true ),
    index_fixed_arguments(I,F,Ids,Rest).
index_fixed_arguments(_,_,[],_).

% A generated declaration supplies its direction-specific record, independently
% of the observed operands and result. The pure signature fixes the wrapper.
invocation_signature(Rules,I,_,_,F,N,C,Name,none,_,_,schema(Identity,Names),runtime(Ps,R),[]) :-
    trie_lookup(I,schema_callable(N),schema(Identity,Direction,Format,Wire)), !,
    trie_lookup(I,node(C),value(F,name(Names),_,_)),
    atomic_list_concat(Names,'::',Name),
    \+ trie_lookup(I,local_target(C),_),
    schema_callable_input(Direction,Format,Wire,Kind,Opaque),
    \+ ( member(Type,Opaque), trie_lookup(I,source_adt(Type),_) ),
    once(derive(Rules,schema_signature(Kind,_,Ps,R),_)).

% The selected send uses the ordinary fixed-call comparison once the
% independently typed sender fixes its item. Do not use a recovered endpoint
% or a source declaration that shares a runtime type's opaque identity.
invocation_signature(Rules,I,_,_,F,_,_, 'channel::send',runtime,[Sender,Value],
        [evidence(Sender,accepted),evidence(Value,accepted)],runtime([channel,send]),runtime(Ps,T),Labels) :-
    trie_lookup(I,node(Sender),value(F,_,_,Wire)), ground_type(Wire,Endpoint),
    \+ trie_lookup(I,source_adt('Sender'),_), \+ trie_lookup(I,source_adt('SendError'),_),
    once(derive(Rules,send_signature(Endpoint,Ps,T,Labels),_)).
% Unary sender calls infer the parameter from the already checked operand.
% In this mode an absent hint is valid and cannot complete a pending local.
invocation_signature(Rules,I,_,_,F,_,C,Symbol,runtime,[Sender|_],
        [evidence(Sender,accepted)],runtime([channel,Kind]),inferred_operand(Ps,T),Labels) :-
    trie_lookup(I,node(C),value(F,name([channel,Kind]),_,_)),
    memberchk(Kind,[clone,close]), atomic_list_concat([channel,Kind],'::',Symbol),
    trie_lookup(I,node(Sender),value(F,_,_,Wire)), ground_type(Wire,Endpoint),
    \+ trie_lookup(I,source_adt('Sender'),_),
    once(derive(Rules,sender_signature(Kind,Endpoint,Ps,T,Labels),_)).
% Select from independently known receiver operands before checking the result
% context. The conflict path uses the context only to check refusal.
invocation_signature(Rules,I,_,_,F,N,C,Symbol,runtime,[First|_],Evidence,
        runtime([channel,Kind]),receiver_selection(Ps,T),Labels) :-
    trie_lookup(I,node(C),value(F,name([channel,Kind]),_,_)),
    selection_family(Symbol,Kind,Family),
    \+ memberchk(evidence(_,recovery),Evidence),
    selection_seed(I,F,Family,First,Evidence,Seed),
    once(selection_signature(Family,Rules,Kind,Seed,OperandPs,OperandT,Labels)),
    \+ ( sub_term(adt(owner(resolved,Id),_,_),[OperandT|OperandPs]),
         memberchk(Id,['Receiver','SelectError','CancelToken']), trie_lookup(I,source_adt(Id),_) ),
    trie_lookup(I,node(N),value(F,call,Hint,_)),
    ( result_context_accepts(Rules,I,Hint,OperandT) -> Ps = OperandPs, T = OperandT
    ; ground_type(Hint,Expected), scoped_comparable(I,OperandT,Expected),
      selection_context_item(Family,OperandT,Expected,ContextSeed),
      once(selection_signature(Family,Rules,Kind,ContextSeed,Ps,T,Labels)),
      Ps \== OperandPs, result_context_accepts(Rules,I,Hint,T) ).
invocation_signature(Rules,I,_,_,F,_,_, 'task::join',runtime,[Handle|_],
        [evidence(Handle,accepted)],runtime([task,join]),runtime(Ps,T),Labels) :-
    trie_lookup(I,node(Handle),value(F,_,_,Wire)), ground_type(Wire,Task),
    \+ trie_lookup(I,source_adt('Task'),_), \+ trie_lookup(I,source_adt('JoinError'),_),
    once(derive(Rules,task_join_signature(Task,Ps,T,Labels),_)).
% Do not use a reported Task item, a nominal/open job row, or a retained
% effect in a conditional transaction to choose the job signature.
invocation_signature(Rules,I,_,body(F,_,_,_),F,N,C,Symbol,runtime,[J|_],_,
        runtime([task,Kind]),task_job(Ps,T),Labels) :-
    memberchk(Symbol,['task::spawn','task::spawn_with']),
    trie_lookup(I,node(N),value(F,call,Hint,_)),
    \+ trie_lookup(I,conditional_effect(N),true), \+ trie_lookup(I,deferred(N),true),
    \+ trie_lookup(I,source_adt('Task'),_),
    task_creation_target(I,F,C,Kind,TypeArgs),
    atomic_list_concat([task,Kind],'::',Symbol),
    trie_lookup(I,node(J),value(F,_,_,Wire)),
    ground_type(Wire,Job), Job = fn(_,none,_,row(Refs,[])),
    task_creation_types(Rules,Kind,TypeArgs,Job,Ps,T),
    ( Hint == none ; complete(Hint,T) ),
    maplist(effect_ref,Effects,Refs), sort([concurrency|Effects],Labels).

% Like sender close, cancel does not context-type a pending operand. The
% complete handle is a prerequisite, never recovered from the unit result.
invocation_signature(Rules,I,_,_,F,_,C,'task::cancel',runtime,[Handle|_],
        [evidence(Handle,accepted)],runtime([task,cancel]),inferred_operand(Ps,T),Labels) :-
    trie_lookup(I,node(C),value(F,name([task,cancel]),_,_)),
    trie_lookup(I,node(Handle),value(F,_,_,Wire)), ground_type(Wire,Task),
    \+ trie_lookup(I,source_adt('Task'),_),
    once(derive(Rules,task_cancel_signature(Task,Ps,T,Labels),_)).
invocation_signature(Rules,I,Path,Body,F,_,Callee,Name,Origin,_,_,Key,Raw,Open) :-
    callable(Rules,I,Path,Body,F,Callee,Name,Origin,Key,Raw,Open).

% Written ordinary arguments fix their slots before the actual job is
% compared. Do not recover them from the task, job hint or argument type.
task_creation_target(I,F,C,Kind,omitted) :-
    trie_lookup(I,node(C),value(F,name([task,Kind]),_,_)).
task_creation_target(I,F,C,Kind,written(Types)) :-
    trie_lookup(I,node(C),value(F,apply([Text|Texts]),_,_)),
    trie_lookup(I,applied(C),Leaf),
    trie_lookup(I,node(Leaf),value(F,name([task,Kind]),_,_)),
    maplist(explicit,[Text|Texts],Types).

task_creation_types(Rules,Kind,omitted,Job,Ps,T) :-
    once(derive(Rules,task_creation_signature(Kind,Job,Ps,T),_)).
task_creation_types(Rules,Kind,written(Types),Job,Ps,T) :-
    once(derive(Rules,task_explicit_signature(Kind,Types,Job,Ps,T),_)).

selection_family(Symbol,Kind,Family) :-
    ( modeled_feature(receiver_list_selection(Kind)) -> Family = list
    ; modeled_feature(receiver_pair_selection(Kind)), Family = pair ),
    atomic_list_concat([channel,Kind],'::',Symbol).

selection_signature(list,Rules,Kind,Seed,Ps,T,Labels) :-
    derive(Rules,select_many_signature(Kind,Seed,Ps,T,Labels),_).
selection_signature(pair,Rules,Kind,Seed,Ps,T,Labels) :-
    derive(Rules,select_pair_signature(Kind,Seed,Ps,T,Labels),_).


selection_seed(I,F,Family,First,Evidence,Seed) :-
    ( selection_operand(I,F,Family,First,Seed) -> true
    ; Family == pair, Evidence = [_,evidence(Second,accepted)|_],
      selection_operand(I,F,pair,Second,Seed) ).

selection_operand(I,F,Family,N,Seed) :-
    trie_lookup(I,node(N),value(F,_,_,Wire)), ground_type(Wire,Seed),
    selection_endpoint(Family,_,Seed).

selection_endpoint(pair,Item,adt(owner(resolved,'Receiver'),'Receiver',[Item])).
selection_endpoint(list,Item,adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[Item])])).

selection_context_item(Family,Operand,Expected,Seed) :-
    ( Operand = adt(builtin,'Result',[_,_]) -> Expected = adt(builtin,'Result',[Option,_])
    ; Option = Expected ),
    Option = adt(builtin,'Option',[record(Fields)]), memberchk(value-Item,Fields),
    selection_endpoint(Family,Item,Seed).

result_context_accepts(_,_,none,_) :- !.
result_context_accepts(Rules,I,Hint,Actual) :-
    ground_type(Hint,Expected), scoped_comparable(I,Actual,Expected),
    once(derive_scoped(Rules,I,channel_result_assignment(Actual,Expected),_)).

schema_callable_input(validate,neutral,refined_validate(A,B),refined_validate(Erased,Refined),
        ['ByteOffset','DecodeError']) :- !,
    observed_type(A,Erased), type_term(Erased), observed_type(B,Refined), type_term(Refined).
schema_callable_input(Direction,Format,Wire,Kind,Opaque) :-
    observed_type(Wire,Record), type_term(Record),
    schema_callable_kind(Direction,Format,Record,Kind,Opaque).

schema_callable_kind(decode,binary,Record,decoder(binary,Record),['ByteView']).
schema_callable_kind(step,binary,Record,binary_decode(Record),['ByteView','ByteOffset','DecodeStep']).
schema_callable_kind(decode,neutral,Record,decoder(neutral,Record),[]).
schema_callable_kind(encode,binary,Record,binary_encode(Record),['ByteChunk','EncodeError']).
schema_callable_kind(encode,neutral,Record,neutral_encode(Record),[]).

provider_state_declaration(I,D,Operation) :-
    trie_lookup(I,declaration_owner(D),owner(std,'std::io_provider')),
    trie_lookup(I,signature(D),signature(Operation,_,_,[concurrency])),
    memberchk(Operation,[state,update]).

check_provider_state(Rules,I,Path,F,N,state,[C,A],Hint,Actual,Effects,Decision,Status) :-
    Decision = decision(_,some(D),Arity,Admitted,Evidence),
    ( declared_target(Rules,I,F,C,D,state),
      trie_lookup(I,node(A),value(F,_,ObservedExpected,Wire)), ground_type(Wire,Initial),
      provider_state_hint(Rules,Hint,Context), provider_state_initial(Initial,Seed),
      once(derive(Rules,provider_state_types(Context,Seed,Parameter,Result,Row),_)),
      scoped_comparable(I,Initial,Parameter),
      ( once(derive_scoped(Rules,I,assignable(Initial,Parameter),_)) ->
          Admit = true, Invocation = Row, Checked = admitted,
          Evidence = [evidence(A,accepted)]
      ; Admit = false, Invocation = [], Checked = refused,
        Evidence = [evidence(A,Independent)], memberchk(Independent,[accepted,rejected]) ) ->
        ( Context == none -> Expected = none ; Expected = some(Parameter) ),
        ( Arity == true, Admitted == Admit, provider_parameter(Expected,ObservedExpected),
          complete(Actual,Result), Effects == Invocation -> Status = Checked
        ; invalid(Path,N,provider_state(Initial,Expected,Result,Admit,Invocation,ObservedExpected,Actual,Decision,Effects)) )
    ; Status = unsupported ).
check_provider_state(Rules,I,Path,F,N,update,[C,A,B,H],_,Actual,Effects,Decision,Status) :-
    Decision = decision(_,some(D),Arity,Admitted,Evidence),
    ( declared_target(Rules,I,F,C,D,update),
      provider_operand(I,F,A,CellKind,CellExpected,Cell),
      provider_operand(I,F,B,_,ContextExpected,Context),
      provider_operand(I,F,H,_,CallbackExpected,Callback),
      once(derive(Rules,provider_update_types(Cell,Context,Callback,[Cell,Context,Required],Result,Row),_)),
      scoped_comparable(I,Callback,Required),
      Evidence = [evidence(A,EA),evidence(B,EB),evidence(H,EH)],
      maplist(provider_complete_evidence,[EA,EB,EH]),
      ( once(derive_scoped(Rules,I,assignable(Callback,Required),_)) ->
          Admit = true, Invocation = Row, Checked = admitted, [EA,EB,EH] == [accepted,accepted,accepted]
      ; Admit = false, Invocation = [], Checked = refused ) ->
        ( Arity == true, Admitted == Admit,
          ContextExpected == none, CallbackExpected == none,
          provider_update_cell_context(CellKind,Cell,CellExpected),
          complete(Actual,Result), Effects == Invocation -> Status = Checked
        ; invalid(Path,N,provider_update(Required,Result,Admit,Invocation,Actual,Decision,Effects)) )
    ; Status = unsupported ).
check_provider_state(_,_,_,_,_,Operation,Children,_,_,_,_,unsupported) :-
    provider_state_arity(Operation,Size), length(Children,N), N =\= Size.

provider_state_arity(state,2).
provider_state_arity(update,4).

provider_operand(I,F,N,Kind,Expected,T) :-
    trie_lookup(I,node(N),value(F,Kind,Expected,Wire)), ground_type(Wire,T).
provider_complete_evidence(accepted).
provider_complete_evidence(rejected).
provider_update_cell_context(local(_,_),Cell,Wire) :- !, complete(Wire,Cell).
provider_update_cell_context(name(_),Cell,Wire) :- !, complete(Wire,Cell).
provider_update_cell_context(_,_,none).

provider_state_hint(_,none,none) :- !.
provider_state_hint(Rules,Wire,Context) :-
    ground_type(Wire,Type),
    ( once(derive(Rules,provider_state_type(Item,Type),_)) -> Context = some(Item)
    ; Context = none ).
provider_state_initial(singleton(Base,_),variant(Base)) :- !.
provider_state_initial(T,value(T)) :- T \= finite_set(_,_).
provider_parameter(none,none).
provider_parameter(some(T),Wire) :- complete(Wire,T).

% Receiver identity is independent of the observed invocation result. A
% complete parameter hint and independently typed operand are both needed
% to compare refusal. Recovery-only evidence is not a channel witness.
check_receive(Rules,I,Path,F,N,Cs,Hint,Actual,Effects,Decision,Status) :-
    ( Cs = [C,A], trie_lookup(I,node(C),value(F,name([channel,recv]),_,_)),
      trie_lookup(I,node(A),value(F,_,Expected,Wire)), ground_type(Wire,Receiver),
      once(derive(Rules,recv_types(_,Receiver,_),_)), \+ trie_lookup(I,source_adt('Receiver'),_),
      once(derive(Rules,recv_signature(from_receiver,Receiver,Receiver,OperandResult),_)),
      ( result_context_accepts(Rules,I,Hint,OperandResult) -> Parameter = Receiver, Result = OperandResult
      ; ground_type(Hint,adt(builtin,'Option',[Item])),
        scoped_comparable(I,OperandResult,adt(builtin,'Option',[Item])),
        once(derive(Rules,recv_types(Item,Parameter,Result),_)) ),
      Decision = decision(_,_,Arity,Admitted,Evidence), Evidence \= [evidence(A,recovery)] ->
        ( Arity == true, complete(Expected,Parameter), complete(Actual,Result) -> true
        ; invalid(Path,N,receive_signature(Parameter,Result,Expected,Actual,Arity)) ),
        ( once(derive(Rules,recv_admission(Parameter,Receiver,Row),_)) -> Ok = true
        ; Ok = false, Row = [] ),
        ( Evidence == [evidence(A,accepted)], Admitted == Ok, Effects == Row ->
            ( Ok == true -> Status = admitted ; Status = refused )
        ; invalid(Path,N,receive_admission(Ok,Admitted,Row,Effects,Evidence)) )
    ; Status = unsupported ).

% The item is chosen before inspecting the result, from a closed
% written annotation or a complete pair expectation. Two complete
% conflicting witnesses are outside this comparison.
check_bounded(Rules,I,Path,F,N,Cs,Hint,Actual,Effects,Decision,Status) :-
    ( Cs = [C,A], bounded_item(Rules,I,F,C,Hint,Item),
      \+ trie_lookup(I,source_adt('Sender'),_), \+ trie_lookup(I,source_adt('Receiver'),_),
      once(derive(Rules,bounded_signature(Item,Ps,Result,Labels),_)),
      trie_lookup(I,node(A),value(F,_,Expected,Wire)), ground_type(Wire,Capacity),
      Decision = decision(_,_,Arity,Admitted,Evidence), Evidence \= [evidence(A,recovery)] ->
        ( Arity == true, Ps = [P], complete(Expected,P), complete(Actual,Result) -> true
        ; invalid(Path,N,bounded_signature(Item,Result,Expected,Actual,Arity)) ),
        maplist(effect_ref,Labels,Refs), Row = row(Refs,[]),
        Goal = synth(direct(bounded,Ps,Result,Row),call(bounded,[arg(Capacity,accepted)]),Result,Row),
        ( once(derive(Rules,Goal,_)) -> Ok = true, ExpectedRow = Labels
        ; Ok = false, ExpectedRow = [] ),
        ( Evidence == [evidence(A,accepted)], Admitted == Ok, Effects == ExpectedRow ->
            ( Ok == true -> Status = admitted ; Status = refused )
        ; invalid(Path,N,bounded_admission(Ok,Admitted,ExpectedRow,Effects,Evidence)) )
    ; Status = unsupported ).

bounded_item(Rules,I,F,C,Hint,Item) :-
    ( bounded_context(Rules,Hint,T) -> Context = some(T) ; Context = none ),
    ( trie_lookup(I,node(C),value(F,apply([Written]),_,_)), trie_lookup(I,applied(C),N),
      trie_lookup(I,node(N),value(F,name([channel,bounded]),_,_)) ->
        written_type_arguments(I,C,[Written],[Item]), ( Context == none ; Context == some(Item) )
    ; trie_lookup(I,node(C),value(F,name([channel,bounded]),_,_)), Context = some(Item) ).

bounded_context(Rules,Hint,Item) :-
    ground_type(Hint,Pair), once(derive(Rules,bounded_signature(Item,[int],Pair,[concurrency]),_)).

% Alias selection and the terminal signature are independent of the observed
% invocation result. The emitted path must identify this exact callee.
invocation_name(I,Path,F,C,Origin,Symbol,Name) :-
    ( trie_lookup(I,selected_fixed_alias(C),alias(D,Alias)) ->
        ( Origin == some(D), trie_lookup(I,node(C),value(F,name(Names),_,_)),
          last(Names,Alias), atomic_list_concat(Names,'::',Symbol) -> true
        ; invalid(Path,C,fixed_alias_target(Origin,Symbol,D,Alias)) ),
        trie_lookup(I,signature_name(D),Name),
        \+ trie_lookup(I,binders(D),_)
    ; decision_name(I,Origin,Symbol,Name) ).

% Rejected qualified calls may retain the written path as the decision symbol.
% Use the selected declaration's name for the shared invocation judgement.
decision_name(I,some(Key),Symbol,Name) :-
    trie_lookup(I,external_declaration(Key),true), !,
    trie_lookup(I,signature_name(Key),Name),
    atomic_list_concat(Segments,'::',Symbol), last(Segments,Name).
decision_name(_,_,Name,Name).

% Only a declaration-owned row in positive callback position is solved here.
% Nested/negative bounds and open argument rows are not closed observations.
close_signature(Rules,I,Path,Id,F,Key,C,Ids,source(Ps,R),Declared,source(Closed,R),Labels) :-
    trie_lookup(I,binders(Key),binders(_,some(Binder))), !,
    trie_lookup(I,instance(C),instance(_,[bind(B,Observed)],_)),
    atom_concat('...',Binder,Tail),
    maplist(lower_bound(I,F,Tail),Ps,Ids,Bounds),
    exclude(==(none),Bounds,Inputs),
    callback_scope(Inputs,Tail,Ps,R), modeled_feature(callback_bounds(Inputs)),
    once(derive(Rules,callback_solution(Inputs,Bits),_)),
    builtin_labels(Universe),
    findall(L,(nth1(N,Bits,yes),nth1(N,Universe,L)),Solved),
    ( trie_lookup(I,applied(C),_) -> Expected = '$explicit_call_row' ; Expected = Binder ),
    sort(Observed,Actual), sort(Solved,Least),
    ( B == Expected, Actual == Least -> true ; invalid(Path,Id,row_argument(Expected,Least,B,Observed)) ),
    maplist(close_callback(Tail,Least),Ps,Closed),
    close_labels(Tail,Least,Declared,Labels).
close_signature(_,_,_,_,_,_,_,_,Source,Declared,Source,Declared).

% With no callback witness, emptiness follows only when the declaration
% cannot constrain the row through any parameter. A missing observation for
% a declared callback is not an empty constraint set. Result substitutions
% beneath a function type are not included in this comparison.
callback_scope([_|_],_,_,_).
callback_scope([],Tail,Ps,R) :- \+ sub_term(Tail,[R|Ps]).

lower_bound(I,F,Tail,fn(_,_,_,effects(Row)),N,bound(A,P)) :-
    selectchk(Tail,Row,Fixed), !,
    trie_lookup(I,node(N),value(F,_,_,fn(_,_,_,effects(Labels)))),
    observed_row(Fixed,_), observed_row(Labels,_),
    builtin_labels(Universe),
    maplist(bits(Labels,Fixed),Universe,A,P).
lower_bound(_,_,_,_,_,none).

bits(Labels,Fixed,L,A,P) :-
    ( memberchk(L,Labels) -> A = yes ; A = no ),
    ( memberchk(L,Fixed) -> P = yes ; P = no ).

close_callback(Tail,S,fn(P,V,T,effects(Row)),fn(P,V,T,effects(Closed))) :- !,
    close_labels(Tail,S,Row,Closed).
close_callback(_,_,T,T).

close_labels(Tail,S,Row,Closed) :-
    ( selectchk(Tail,Row,Fixed) -> append(Fixed,S,All), sort(All,Closed) ; Closed = Row ).

% A nominal label needs a resolved declaration, operation or handler witness.
% Its invocation row is observable only where an outer effect boundary cannot
% have changed it. Generic and callback rows have separate closure rules.
invocation_row(I,Path,Site,Origin,Labels,row(Refs,[]),Kind) :-
    builtin_labels(Builtins),
    ( Origin = some(D), trie_lookup(I,declared_nominal_row(D),row(Builtin,Nominal)) ->
        append(Builtin,Nominal,All), sort(All,Resolved),
        ( Labels == Resolved -> true ; invalid(Path,D,declared_effects(Resolved,Labels)) ),
        nominal_call_scope(I,Site,Removed),
        maplist(effect_ref,Builtin,Fixed), maplist(nominal_ref,Nominal,Selected),
        append(Fixed,Selected,Combined), sort(Combined,Refs), Kind = nominal(Removed)
    ; maplist(builtin_label(Builtins),Labels) -> Kind = builtin, maplist(effect_ref,Labels,Refs)
    ; Origin = some(_), nominal_call_scope(I,Site,Removed),
      maplist(resolved_effect(I,Builtins),Labels,Raw), sort(Raw,Refs), Kind = nominal(Removed) ).

nominal_call_scope(I,site(F,N,Body),Removed) :-
    ( trie_lookup(I,conditional_effect(N),true) ->
        Body = body(F,_,false,_), \+ trie_lookup(I,deferred(N),true),
        ( trie_lookup(I,handler_body_scope(N),Removed) -> true
        ; trie_lookup(I,committed_argument_effect(N),true), Removed = [] )
    ; Removed = [] ).

expected_call_effects(Rules,nominal([Label|Labels]),Declared,Residual) :- !,
    residual_call_effects(Rules,Declared,[Label|Labels],Residual).
expected_call_effects(_,_,Declared,Declared).

builtin_label(Builtins,L) :- memberchk(L,Builtins).
resolved_effect(I,Builtins,L,Ref) :-
    ( builtin_label(Builtins,L) -> effect_ref(L,Ref)
    ; trie_lookup(I,nominal_effect(L),true), Ref = ref(nominal,L) ).

effect_ref(Name,ref(builtin,Name)).
nominal_ref(Identity,ref(nominal,Identity)).

% Resolve through the same lexical binding map as a value read. The key
% and the declaration slot are independent observations of the target.
callable(_,I,Path,body(F,_,_,Bindings),F,C,Name,Origin,local(K),source(Ps,R),Labels) :-
    trie_lookup(I,local_target(C),K), !,
    \+ trie_lookup(I,instance(C),_),
    ( Origin == none, \+ trie_lookup(I,reference(C),_) -> true
    ; invalid(Path,C,local_origin(K,Origin)) ),
    get_assoc(K,Bindings,binding(Declared,Type)),
    ( Declared == Name, trie_lookup(I,node(C),value(F,name([Name]),_,_)) -> true
    ; invalid(Path,C,local_name(K,Name,Declared)) ),
    Type = fn(Fixed,Rest,R,effects(Labels)),
    ( Rest == none -> Ps = Fixed ; Rest = some(E), append(Fixed,[rest(E)],Ps) ).
callable(Rules,I,_,_,_,_,Name,runtime,runtime(Names),runtime(Ps,T),Labels) :-
    atomic_list_concat(Names,'::',Name),
    once(derive(Rules,runtime_signature(Names,Ps,T,Labels),_)),
    \+ ( sub_term(adt(owner(resolved,Id),_,_),[T|Ps]),
         trie_lookup(I,source_adt(Id),_) ).
callable(_,I,_,_,_,_,Name,Origin,Key,Raw,Open) :- signature(I,Origin,Name,Key,Raw,Open).

signature(Index,some(Key),Name,Key,source(Templates,Return),Declared) :-
    trie_lookup(Index,signature(Key),signature(Name,Params,Return,Declared)),
    parameters(Params,Templates).
signature(_,prelude,Name,prelude(Name),prelude,[]).

call_types(Rules,Index,_,_,F,selected(Key,Name),Callee,runtime(Ps,T),fixed,Ps,T) :-
    \+ trie_lookup(Index,instance(Callee),_),
    declared_target(Rules,Index,F,Callee,Key,Name).
call_types(_,Index,_,_,_,_,Callee,task_job(Ps,T),task_job,Ps,T) :-
    \+ trie_lookup(Index,instance(Callee),_).
call_types(_,Index,_,_,_,_,Callee,inferred_operand(Ps,T),inferred_operand,Ps,T) :-
    \+ trie_lookup(Index,instance(Callee),_).
call_types(_,Index,_,_,_,_,Callee,receiver_selection(Ps,T),receiver_selection,Ps,T) :-
    \+ trie_lookup(Index,instance(Callee),_).
call_types(Rules,Index,Path,Id,F,selected(Key,Name),Callee,source(Templates,Return),row_only,Ps,T) :-
    trie_lookup(Index,binders(Key),binders([],some(_))),
    trie_lookup(Index,instance(Callee),instance([],_,Reported)),
    declared_target(Rules,Index,F,Callee,Key,Name),
    ground_type(Return,T), maplist(ground_parameter,Templates,Ps),
    ( complete(Reported,T) -> true ; invalid(Path,Id,instance_result(T,Reported)) ).
call_types(Rules,Index,_,_,F,selected(Key,Name),Callee,source(Templates,Return),fixed,Ps,T) :-
    \+ trie_lookup(Index,binders(Key),_),
    \+ trie_lookup(Index,instance(Callee),_),
    declared_target(Rules,Index,F,Callee,Key,Name),
    ground_type(Return,T),
    % An omitted result may retain a provisional callback row during recovery.
    ( trie_lookup(Index,inferred_result(Key),true) -> \+ sub_term(fn(_,_,_,_),T) ; true ),
    maplist(ground_parameter,Templates,Ps).
call_types(Rules,Index,Path,Id,F,selected(Key,Name),Callee,Source,Mode,Ps,T) :-
    trie_lookup(Index,instance(Callee),instance(Xs,Rows,Reported)),
    ( trie_lookup(Index,binders(Key),binders(_,some(_))) -> true ; Rows == [] ),
    maplist(complete,Xs,Args),
    scheme(Rules,Index,Key,Source,Names,Bs,Types),
    ( same_length(Bs,Args) -> true ; invalid(Path,Id,type_arguments(Names,Args)) ),
    modeled_feature(ordered(Bs,Args,Types)),
    ( scheme_target(Rules,Index,Path,F,Callee,Key,Name) -> Mode = inferred(Bs,Types)
    ; trie_lookup(Index,node(Callee),value(F,apply(Texts),_,_)),
      trie_lookup(Index,applied(Callee),Child),
      scheme_target(Rules,Index,Path,F,Child,Key,Name),
      written_type_arguments(Index,Callee,Texts,Expected),
      ( Rows == [] -> Mode = explicit ; Mode = explicit_row ),
      ( same_length(Expected,Args) -> maplist(check_argument(Path,Id),Expected,Args)
      ; invalid(Path,Id,type_arguments(Expected,Args)) ) ),
    once(derive(Rules,instantiate_all(Bs,Args,Types,[T|Ps]),_)),
    ( complete(Reported,T) -> true ; invalid(Path,Id,instance_result(T,Reported)) ).

% Compact immutable forms retain the independent syntax translation. Outside
% that subset, only the checked caller annotation (not an instance) can supply
% a resolved input. Matching enclosing rigids needs a separate scope proof.
written_type_arguments(I,C,Texts,Types) :-
    ( maplist(explicit,Texts,Types) -> true
    ; trie_lookup(I,resolved_type_arguments(C),Resolved),
      same_length(Texts,Resolved), maplist(observed_type,Resolved,Types),
      maplist(closed_written_type,Types) ).

closed_written_type(T) :- type_term(T), \+ sub_term(rigid(_,_),T).

% The selected alias is a resolution input, separate from the instance.
% A local alias must also belong to a retained unannotated binding in this body.
scheme_target(Rules,I,Path,F,C,D,H) :-
    ( trie_lookup(I,selected_scheme_alias(C),alias(Decl,Source)) ->
        ( D == Decl -> true ; invalid(Path,C,scheme_alias_origin(Decl,D)) ),
        ( Source = local(K) ->
            trie_lookup(I,scheme_alias_binding(F,K),Original),
            ( Original == D -> true ; invalid(Path,C,scheme_alias_binding(K,Original,D)) ),
            trie_lookup(I,alias_candidate(F,K),Name), Role = local(K,Name)
        ; Role = Source ),
        trie_lookup(I,node(C),value(F,name(Names),_,_)),
        ( once(derive(Rules,target(Role,name(Names),none,none,[]),_)) ->
            trie_update(I,selected_alias_role(C),Role)
        ; invalid(Path,C,scheme_alias_target(Role,Names)) )
    ; declared_target(Rules,I,F,C,D,H) ).

declared_target(_,I,F,C,schema(_,Names),_) :- !,
    trie_lookup(I,node(C),value(F,name(Names),_,_)).
declared_target(_,I,F,C,runtime(_),_) :- !,
    trie_lookup(I,node(C),value(F,name([_|_]),_,_)).
declared_target(Rules,I,F,C,D,_) :-
    trie_lookup(I,selected_fixed_alias(C),alias(D,Alias)), !,
    trie_lookup(I,node(C),value(F,name(Names),_,_)),
    once(derive(Rules,target(public_alias(Alias),name(Names),none,none,[]),_)).
declared_target(Rules,I,F,C,D,Name) :-
    trie_lookup(I,node(C),value(F,name(Names),_,_)),
    ( Names == [Name] -> true
    ; trie_lookup(I,external_declaration(D),true),
      once(derive(Rules,target(imported(Name),name(Names),none,none,[]),_)) ).

scheme(_,Index,Key,source(Templates,Return),Names,Bs,Types) :-
    trie_lookup(Index,binders(Key),binders(Names,_)),
    maplist(complete,[Return|Templates],Types), declaration_binders(Names,Types,Bs).
scheme(Rules,_,prelude(Name),prelude,Names,Bs,[Return|Templates]) :-
    modeled_feature(generic_helpers),
    once(derive(Rules,generic_helper(Name,Bs,Templates,Return),_)),
    % Freeze the fresh scheme variables by position before substitution.
    length(Bs,N), numlist(1,N,Positions), maplist(scheme_binder(Name),Positions,Names,Bs).

scheme_binder(Name,I,Key,rigid(ref(builtin,Name),Key)) :- atom_concat(t,I,Key).
check_argument(Path,Id,Expected,Arg) :-
    ( Arg == Expected -> true ; invalid(Path,Id,type_argument(Expected,Arg)) ).

% apply/1 retains compact type spellings, not resolved source names.
% Decode only the closed compiler-owned fragment, consuming the whole atom.
explicit(Text,T) :- atom_codes(Text,Codes), phrase(written_type(T),Codes).

written_type(T) --> written_primitive(T).
written_type(adt(builtin,N,[T])) --> unary_name(N), "<", written_type(T), ">".
written_type(adt(builtin,N,[A,B])) -->
    binary_name(N), "<", written_type(A), ",", written_type(B), ">".

written_primitive(int) --> "Int".
written_primitive(string) --> "String".
written_primitive(bool) --> "Bool".
written_primitive(float) --> "Float".
written_primitive(unit) --> "()".

unary_name('Option') --> "Option".
unary_name('Vec') --> "Vec".
unary_name('List') --> "List".
binary_name('Dict') --> "Dict".
binary_name('Result') --> "Result".

supported(row_only,_,_,_,_).
supported(receiver_selection,_,_,_,_).
supported(inferred_operand,_,_,_,_).
supported(task_job,_,_,_,_).
supported(fixed,_,_,_,_).
supported(explicit_row,_,_,_,_).
supported(explicit,_,_,_,_).
supported(inferred(Bs,[Return|Templates]),Ps,T,Args,Context) :-
    maplist(sourced(Templates,Return,Ps,T,Args,Context),Bs).

sourced(Templates,Return,Ps,T,Args,Context,B) :-
    ( complete(Context,T), sub_term(B,Return) -> true
    ; witness(B,Templates,Ps,Args) ).

witness(B,[P|Templates],[T|Ps],[arg(A,S)|Args]) :-
    ( S == accepted, A == T, sub_term(B,P) -> true
    ; witness(B,Templates,Ps,Args) ).

% A misplaced or duplicate variadic marker is outside this comparison.
parameters([],[]).
parameters([param(_,_,true,T)],[rest(T)]).
parameters([param(_,_,false,T)|Ps],[T|Ts]) :-
    parameters(Ps,Ts).

complete(Wire,T) :- observed_type(Wire,T), type_term(T).

% A refused generic can lack a committed instance. Its declaration is not
% the argument context, even when there is no instance fact.
ground_type(A,T) :- complete(A,T), \+ sub_term(rigid(_,_),T).
ground_parameter(rest(A),rest(T)) :- ground_type(A,T).
ground_parameter(A,T) :- ground_type(A,T).
argument(arg(A,S),arg(T,S)) :- complete(A,T).

matches_arity([],[]).
matches_arity([rest(_)],_).
matches_arity([_|Ps],[_|Ids]) :- matches_arity(Ps,Ids).

% Only an excess argument of a fixed-arity call lacks a parameter context.
% A final variadic parameter supplies the same context at every position.
% Only the callback operand may be checked without an expected type.
arguments(Index,F,[Id|Ids],[P|Ps],[evidence(Id,S)|Evidence],task_job,[arg(A,S)|Args]) :- !,
    trie_lookup(Index,node(Id),value(F,_,E,A)),
    ( E == none ; complete(E,P) ),
    arguments(Index,F,Ids,Ps,Evidence,fixed,Args).
arguments(_,_,[],_,[],_,[]).
arguments(Index,F,[Id|Ids],[P|Ps],[evidence(Id,S)|Evidence],Mode,[arg(A,S)|Args]) :-
    ( P = rest(T) -> Types = [P] ; T = P, Types = Ps ),
    trie_lookup(Index,node(Id),value(F,_,E,A)),
    ( E == none -> ( Mode = inferred(_,_) ; Mode == row_only ; Mode == receiver_selection
                   ; Mode == inferred_operand ; Mode == explicit_row, T = fn(_,_,_,_) )
    ; complete(E,T) ),
    arguments(Index,F,Ids,Types,Evidence,Mode,Args).
arguments(Index,F,[Id|Ids],[],[],Mode,[arg(A,extra)|Args]) :-
    trie_lookup(Index,node(Id),value(F,_,none,A)),
    arguments(Index,F,Ids,[],[],Mode,Args).

invalid(Path,Id,Reason) :-
    throw(error(invalid_certificate(Path,Id,Reason),
        'Compare this call and its ordered arguments with Inference rules in types.md; correct the model or compiler observation before trusting admission')).
