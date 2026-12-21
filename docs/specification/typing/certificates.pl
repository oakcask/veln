:- module(certificates, [check_certificates/2]).
:- use_module('typing-facts-v56.pl').
:- use_module('typing-model.pl').
:- use_module('fixed-helpers.pl').
:- use_module('direct-calls.pl').
:- use_module('private-flow.pl').
:- use_module('function-values.pl').
:- use_module('record-certificates.pl').
:- use_module('collection-certificates.pl').
:- use_module('delayed-vector-certificates.pl').
:- use_module('constructor-certificates.pl').
:- use_module('conditional-certificates.pl').
:- use_module('propagation-certificates.pl',[check_try/7]).
:- use_module('type-terms.pl').
:- use_module('pattern-certificates.pl').
:- use_module('observed-types.pl').
:- use_module('operator-certificates.pl').
:- use_module('divisor-type-evidence.pl',[index_divisor_vector_reads/4]).
:- use_module('hole-certificates.pl').
:- use_module('arm-read-certificates.pl').
:- use_module('perform-certificates.pl').
:- use_module('handler-certificates.pl').
:- use_module('schema-certificates.pl').
:- use_module('schema-record-completion.pl').
:- use_module('coverage-gaps.pl').
:- use_module(library(assoc)).
:- use_module(library(pairs)).

check_certificates(Source, Stream) :-
    index_rules(Source,Rules),
    % Scalar literals and reads have a finite domain. The actual declaration
    % key is resolved before this lookup, so one representative key suffices.
    findall(Form-T, (leaf(Form,Env,E), modeled_feature(literal(T)),
                     outcome(Rules,synth(Env,E,T,row([],[])),accepted)), Synthesis),
    findall(Form-T-Result, (leaf(Form,Env,E), modeled_feature(literal(T)),
                            outcome(Rules,check(Env,E,T,row([],[])),Result)), Checks),
    setup_call_cleanup(trie_new(Counts),
        ( fold_corpus(Stream, check_source(Rules,model(Synthesis,Checks)), Counts, Counts, Totals),
          report(Totals,Counts) ),
        trie_destroy(Counts)).

leaf(literal(K),[],literal(K)) :- modeled_feature(literal(K)).
leaf(local(T),bound(key,T),local(key)) :- modeled_feature(literal(T)).

check_source(Rules,Model,source(Path,Facts),Counts,Counts) :-
    setup_call_cleanup(trie_new(Index),
        ( index_calls(Index,Path,Facts),
          index_divisor_vector_reads(Rules,Index,Path,Facts),
          check_divisor_observations(Rules,Index,Path,Facts),
          index_hole_roots(Index,Facts),
          index_delayed_vectors(Index,Facts),
          index_vector_rollbacks(Rules,Index,Path,Facts),
          index_schema_record_completion(Index,Facts),
          check_recovery(Rules,Index,Path,Facts),
          private_slots(Rules,Index,Path,Facts,Slots),
          maplist(count_slot(Counts),Slots),
          foldl(step(Path,Rules,Index,Model,Counts),Facts,state(none,none),state(_,Pending)),
          ( Pending == none -> true
          ; Pending = root(_,_,Id), mismatch(Path,Id,missing_root_node) ) ),
        trie_destroy(Index)).

% A root immediately precedes its node. Add a let key only after checking
% its initializer. Reset the declaration index at every signature.
step(Path, Rules, Index, Model, Counts, Fact, state(Sig,Pending), state(S,R)) :-
    ( Pending = root(F,_,Id), Fact \= node(F,Id,_,_,_,_,_) ->
        mismatch(Path,Id,missing_root_node)
    ; Fact = signature(F,_,Params,Return,_,Failed) ->
        empty_assoc(Empty), foldl(parameter(Path),Params,Empty,Bindings),
        index_parameter_roots(Index,F,Params),
        S = body(F,Return,Failed,Bindings), R = none
    ; Fact = handler_clause(F,_,_,Params,Return,Failed) ->
        empty_assoc(Empty), foldl(parameter(Path),Params,Empty,Bindings),
        index_parameter_roots(Index,F,Params),
        S = body(F,Return,Failed,Bindings), R = none
    ; Fact = module_initializer(F,Return,Failed) ->
        empty_assoc(Bindings), S = body(F,Return,Failed,Bindings), R = none
    ; Fact = root(F,_,Id) ->
        ( Sig = body(F,_,_,_) -> true ; mismatch(Path,Id,missing_signature) ),
        S = Sig, R = Fact
    ; Fact = node(_,Id,Kind,_,_,_,_) ->
        R = none,
        mark_standalone_call(Index,Pending,Fact),
        mark_arm_reads(Index,Fact),
        mark_handler_body_scope(Index,Fact),
        mark_effect_children(Index,Fact),
        ( trie_lookup(Index,target(Id),Role) ->
            check_target(Rules,Index,Path,Role,Fact), Status = target
        ; scheme_initializer_role(Index,Path,Pending,Fact,Sig,Role) ->
            check_target(Rules,Index,Path,Role,Fact), Status = target
        ; trie_lookup(Index,checked_pipeline_rhs(Id),true) -> Status = target
        ; Kind = name(_), trie_lookup(Index,module_value_reference(Id),Identity) ->
            check_module_value(Rules,Index,Path,Fact,Identity,Synthesis),
            module_value_root(Rules,Index,Path,Fact,Sig,Pending,Synthesis,Status)
        ; Kind = name(_), trie_lookup(Index,reference(Id),Key),
          reference_mode(Index,Fact,Sig,Pending,Mode) ->
            check_reference(Rules,Index,Path,Key,Mode,Fact,Synthesis),
            reference_root(Rules,Index,Path,Fact,Sig,Mode,Synthesis,Status)
        ; Kind = name(_), Sig = body(_,_,Failed,_), trie_lookup(Index,selected_constructor(Id),_) ->
            check_selected_nullary(Rules,Index,Path,Fact,Failed,Synthesis),
            nullary_root(Rules,Index,Path,Fact,Sig,Pending,Synthesis,Status)
        ; Kind == call, trie_lookup(Index,projected_constructor(Id),Constructed),
          trie_lookup(Index,selected_constructor(Id),selected(builtin,'Option','Some')) ->
            check_projected_some(Rules,Index,Path,Fact,Constructed,Status)
        ; Fact = node(F,Id,call,[ConstructorTarget|_],none,_,_), Sig = body(F,_,Failed,_),
          trie_lookup(Index,selected_constructor(Id),_) ->
            check_inferred_constructor(Rules,Index,Path,Fact,Failed,Role,Status),
            ( Status == contextual -> trie_insert(Index,target(ConstructorTarget),role(F,Role)) ; true )
        ; constructor_node(Index,Fact,Base,V,Args), Sig = body(_,_,Failed,_) ->
            check_constructor(Rules,Index,Path,Fact,ctor(Base,V,Args),Failed,Status)
        ; Fact = node(_,_,call,[Callee|_],_,_,_), trie_lookup(Index,helper(Callee),H) ->
            check_helper(Rules,Index,Path,H,Fact,Status)
        ; Kind = binary('PipeGreater') ->
            check_pipeline(Rules,Index,Path,Sig,Fact,Pipeline,Status),
            mark_pipeline(Index,Fact,Pipeline,Status)
        ; Kind == call -> check_call(Rules,Index,Path,Sig,Fact,Status)
        ; Kind = field(_), Sig = body(_,_,Failed,_) -> check_selection(Rules,Index,Path,Fact,Failed,Status)
        ; ( Fact = node(_,_,vec,[],_,_,_) ; Kind = record([_|_]) ),
          check_schema_record_completion(Rules,Index,Path,Fact,Sig,Pending,Status) -> true
        ; Kind == vec, check_delayed_vector(Rules,Index,Path,Fact,Sig,Pending,Status) -> true
        ; Kind == vec, Sig = body(_,_,Failed,_) -> check_vector(Rules,Index,Path,Fact,Failed,Status)
        ; ( Kind = binary(_) ; Kind = prefix(_) ), Sig = body(F,_,Failed,_), Fact = node(F,_,_,_,_,_,_) ->
            check_operator(Rules,Index,Path,Fact,Failed,Status)
        ; Kind = handle(_), Sig = body(F,_,Failed,_), Fact = node(F,_,_,_,_,_,_) ->
            check_handle(Rules,Index,Path,Fact,Failed,Status)
        ; Kind = perform(_,_), Sig = body(_,_,Failed,_) ->
            check_perform(Rules,Index,Path,Fact,Failed,Status)
        ; memberchk(Kind,[decode,encode,validate]), Sig = body(_,_,Failed,_) ->
            check_schema(Rules,Index,Path,Fact,Failed,Status)
        ; Kind == hole -> check_hole(Rules,Index,Path,Fact,Sig,Pending,Status)
        ; Kind == try, Sig = body(F,Return,Failed,_), Fact = node(F,_,_,_,_,_,_) ->
            check_try(Rules,Index,Path,Fact,Return,Failed,Status)
        ; memberchk(Kind,[begin,branch]) -> check_body(Rules,Index,Path,Fact,Status)
        ; memberchk(Kind,[if,match]), Sig = body(_,_,Failed,_) -> check_conditional(Rules,Index,Path,Fact,Failed,Status)
        ; memberchk(Kind,[dict,record([])]), Sig = body(_,_,Failed,_) -> check_dictionary(Rules,Index,Path,Fact,Failed,Status)
        ; Kind = record([_|_]), Sig = body(_,_,Failed,_) -> check_initializer(Rules,Index,Path,Fact,Failed,Status)
        ; classify(Rules,Model,Index,Path,Id,Fact,Sig,Pending,Status) ),
        ( Fact = node(Caller,Id,call,[Dest|_],_,_,_) -> mark_target(Index,Caller,Id,Dest,Status) ; true ),
        extend(Index,Path,Pending,Fact,Sig,WithRoot),
        remember_root(Index,Pending,Fact),
        ( Sig = body(_,_,Clean,_) -> remember_handler_root(Rules,Index,Path,Pending,Fact,Clean) ; true ),
        ( WithRoot = body(Owner,Result,FailedBody,Before), Fact = node(Owner,_,_,_,_,_,_) ->
            ( FailedBody == false ->
                pattern_bindings(Rules,Index,Fact,New), foldl(bind(Path),New,Before,Derived)
            ; Derived = Before ),
            committed_arm_bindings(Index,Fact,Committed), foldl(bind_input(Path),Committed,Derived,Arms),
            completed_decomposition(Index,Fact,Completed), foldl(bind_completed(Path),Completed,Arms,After),
            S = body(Owner,Result,FailedBody,After)
        ; S = WithRoot ),
        functor(Kind,Form,_), count(Status,Form,Counts),
        ( gap(Status,Index,Fact,Sig,Class,Detail) ->
            increment(gap(Status,Form,Class,Detail),Counts),
            ( Status == unsupported, callable_route(Index,Fact,GapRole,Origin) ->
                increment(callable_gap(Form,GapRole,Origin,Class,Detail),Counts)
            ; true )
        ; true )
    ; S = Sig, R = none ).

% A published value with no active refinement reads at its declaration type.
% The occurrence neither selects the type from its hint nor evaluates the initializer.
check_module_value(Rules,I,Path,node(_,N,_,Cs,_,A,Effects),Key,Status) :-
    ( trie_lookup(I,published_module_value(Key),Wire) ->
        ( observed_type(Wire,T), modeled_feature(published_value(T)) ->
            ( A == none -> Status = missing
            ; Cs == [], derive(Rules,synth(published_value(Key,T),reference(Key),T,row([],[])),_),
              observed_type(A,T), Effects == [] -> Status = synthesized
            ; mismatch(Path,N,module_value_read(Key,T,A,Effects)) )
        ; Status = unsupported )
    ; mismatch(Path,N,missing_published_value(Key)) ).

% A whole initializer's written annotation is independent of its selected
% dependency. This comparison does not infer publication of the initializer.
module_value_root(Rules,I,Path,node(F,N,Kind,[],E,A,[]),body(F,Return,Failed,_),root(F,expr,N),synthesized,Status) :-
    trie_lookup(I,module_initializer(F),true), !,
    ( observed_type(Return,T), observed_type(E,T) -> true
    ; mismatch(Path,N,module_initializer_context(Return,E)) ),
    observed_type(A,U),
    ( scoped_comparable(I,U,T) ->
        ( once(derive_scoped(Rules,I,assignable(U,T),_)) -> Result = accepted ; Result = rejected ),
        root_status(Result,Failed,Path,N,Kind,T,Status)
    ; Status = synthesized ).
module_value_root(_,_,_,_,_,_,Status,Status).

% A standalone declared root cannot be retyped by a rejected invocation.
reference_mode(_,node(F,_,_,_,_,_,_),body(F,_,false,_),_,completed).
reference_mode(I,node(F,N,_,_,E,_,_),body(F,R,true,_),root(F,expr,N),return_root) :-
    obligation(I,N,expr,R,E), observed_type(E,T), type_term(T), !.
reference_mode(I,node(F,N,_,_,_,_,_),body(F,_,true,_),root(F,Kind,N),standalone) :-
    \+ trie_lookup(I,deferred(N),true),
    ( Kind = expr ; Kind = let(binding(_,_),_) ).

% A written local annotation's syntax alone does not identify its resolved
% type; for local declarations compare synthesis only, not assignment.
reference_root(Rules,I,Path,node(_,N,K,_,E,Actual,_),body(_,_,true,_),return_root,synthesized,Status) :- !,
    observed_type(E,T), observed_type(Actual,U),
    ( scoped_comparable(I,U,T) ->
        ( once(derive_scoped(Rules,I,assignable(U,T),_)) -> Result = accepted ; Result = rejected ),
        root_status(Result,true,Path,N,K,T,Status)
    ; Status = synthesized ).
reference_root(_,_,_,_,_,_,S,S).

% A mismatching constructor can still have a valid singleton type. Compare
% assignment only when the declared result independently fixes the obligation.
nullary_root(Rules,I,Path,node(F,N,Kind,[],E,A,_),body(F,Return,Failed,_),root(F,expr,N),contextual,Status) :-
    obligation(I,N,expr,Return,E),
    observed_type(E,T), observed_type(A,U), scoped_comparable(I,U,T),
    \+ once(derive_scoped(Rules,I,assignable(U,T),_)), !,
    root_status(rejected,Failed,Path,N,Kind,T,Status).
nullary_root(_,_,_,_,_,_,S,S).

% A certified application identifies its callee independently of the
% callee's value observations. Do not resolve an arbitrary name by spelling.
mark_target(I,F,Id,C,Status) :-
    ( memberchk(Status,[admitted,refused]), trie_lookup(I,decision(Id),decision(H,Origin,_,_,_)) ->
        ( trie_lookup(I,schema_callable(Id),_) ->
            atomic_list_concat(Names,'::',H), trie_insert(I,target(C),role(F,schema_callable(Names)))
        ; mark_invocation_target(I,F,C,H,Origin) )
    ; Status == contextual, trie_lookup(I,helper(C),H) ->
        trie_insert(I,target(C),role(F,helper(H)))
    ; Status == contextual, trie_lookup(I,selected_constructor(Id),selected(_,_,V)) ->
        ( trie_lookup(I,target(C),_) -> true
        ; trie_insert(I,target(C),role(F,selected_variant(V))) )
    ; true ).

mark_pipeline(I,node(F,_,_,_,_,_,_),rhs(Right,C,decision(H,Origin,_,_,_)),Status) :-
    memberchk(Status,[admitted,refused]), !,
    trie_insert(I,checked_pipeline_rhs(Right),true),
    mark_invocation_target(I,F,C,H,Origin).
mark_pipeline(_,_,_,_).

mark_invocation_target(I,F,C,H,Origin) :-
    ( trie_lookup(I,local_target(C),K) ->
        trie_insert(I,target(C),role(F,local(K,H)))
    ; mark_direct(I,F,C,H,Origin) ).

mark_direct(I,F,C,H,Origin) :-
    ( trie_lookup(I,applied(C),Child) ->
        trie_insert(I,target(C),role(F,application)), N = Child
    ; N = C ),
    ( trie_lookup(I,selected_alias_role(N),Selected) -> Role = Selected
    ; Origin = some(D), trie_lookup(I,selected_fixed_alias(N),alias(D,Alias)) -> Role = public_alias(Alias)
    ; Origin == runtime -> atomic_list_concat(Names,'::',H), Role = runtime(Names)
    ; Origin = some(Key), trie_lookup(I,external_declaration(Key),true),
      trie_lookup(I,node(N),value(F,name([_,_|_]),_,_)),
      trie_lookup(I,signature(Key),signature(Declared,_,_,_)) -> Role = imported(Declared)
    ; Role = direct(H) ),
    trie_insert(I,target(N),role(F,Role)).

% A transparent initializer does not instantiate its selected declaration.
% A renamed source alias has a separate selection from the destination's
% retained scheme. For local sources check that the binding is already visible.
scheme_initializer_role(I,Path,root(F,let(binding(Key,_),none),N),
        node(F,N,name(Names),_,_,_,_),body(F,_,Failed,Bindings),role(F,Role)) :-
    trie_lookup(I,scheme_alias_binding(F,Key),D),
    trie_lookup(I,binders(D),binders([_|_],_)),
    trie_lookup(I,signature(D),signature(Name,_,_,_)),
    ( trie_lookup(I,scheme_alias_initializer(N),alias(Decl,Source)) ->
        ( Decl == D -> true ; mismatch(Path,N,scheme_initializer_origin(Decl,D)) ),
        ( Source = local(K) ->
            ( get_assoc(K,Bindings,binding(Alias,_)), trie_lookup(I,scheme_alias_binding(F,K),D) ->
                Role = local(K,Alias)
            ; mismatch(Path,N,scheme_initializer_binding(K,D)) )
        ; Role = Source )
    ; Failed == false, last(Names,Name),
      ( Names = [_] -> Role = direct(Name) ; Role = imported(Name) ) ).

check_target(Rules,I,Path,role(F,Role),node(Owner,N,K,Cs,E,A,Effects)) :-
    ( Owner == F, \+ trie_lookup(I,reference(N),_), \+ trie_lookup(I,module_value_reference(N),_), \+ trie_lookup(I,value_instance(N),_),
      ( Role == application -> K = apply([_|_]), Cs = [_], Target = application
      ; K = name(Names), Cs == [], Target = name(Names) ),
      derive(Rules,target(Role,Target,E,A,Effects),_) -> true
    ; mismatch(Path,N,target(Role,K,E,A,Effects)) ).

bind(Path,binding(Key,Name,T),Before,After) :-
    ( modeled_feature(literal(T)) -> Value = T ; Value = derived(T) ),
    declare(Path,Key,Name,Value,Before,After).

% Keep independently derived projections ahead of declaration-only inputs.
bind_input(Path,binding(Key,Name,T),Before,After) :-
    ( get_assoc(Key,Before,_) -> After = Before
    ; bind(Path,binding(Key,Name,T),Before,After) ).

parameter(Path,param(Key,Name,Rest,T),Before,After) :-
    ( Rest == false -> Value = T ; T == none -> Value = none ; Value = rest(T) ),
    declare(Path,Key,Name,Value,Before,After).

declare(Path,Key,Name,T,Before,After) :-
    ( get_assoc(Key,Before,_) -> mismatch(Path,Key,duplicate_declaration)
    ; put_assoc(Key,Before,binding(Name,T),After) ).

extend(Index,Path,Root,node(_,_,_,_,Expected,Actual,_),Sig,Next) :-
    ( Root = root(F,let(binding(Key,Name),Annotation),_), Sig = body(F,T,Failed,Before) ->
        ( Annotation \== none -> Value = Expected
        ; trie_lookup(Index,completed_local(F,Key),Complete) -> Value = completed(Complete)
        ; Actual == record([]) -> Value = pending
        ; Actual = fn(_,_,_,_) -> Value = pending
        ; Value = Actual ),
        declare(Path,Key,Name,Value,Before,After), Next = body(F,T,Failed,After)
    ; Next = Sig ).

% The hidden source-location local is resolved by its owner key, not its spelling.
resolve(_,_,_,_,K,_,literal(K)) :- modeled_feature(literal(K)).
resolve(Rules,Path,Id,F,local(Key,Name),body(F,_,_,Bindings),local(T)) :-
    ( ( get_assoc(Key,Bindings,binding(Declared,T))
      ; atomic_list_concat([callsite,F],'-',Key), Declared = callsite,
        once(derive(Rules,callsite_type(Type),_)), T = derived(Type) ) ->
        ( Name == Declared -> true ; mismatch(Path,Id,wrong_name(Key,Name,Declared)) )
    ; T = absent ).

classify(Rules,model(Synthesis,Checks),Index,Path,Id,node(F,Id,K,Children,Expected,Actual,Effects),Sig,Root,Status) :-
    ( resolve(Rules,Path,Id,F,K,Sig,Form) ->
        ( Form == local(absent) -> Status = no_declaration
        ; Form == local(none) -> Status = no_binding_type
        ; ( Children \== [] ; Effects \== [] ) -> mismatch(Path,Id,invalid_leaf(K,Children,Effects))
        ; Actual == none -> Status = missing
        ; Form = local(completed(_)), \+ completed_read(Rules,Index,Id,Sig,Root,Expected,Actual) ->
            Status = unsupported
        ; Form = local(Wire), \+ modeled_feature(literal(Wire)) ->
            Sig = body(F,_,Failed,_),
            composite_read(Rules,Index,Path,Id,K,Wire,Actual,Failed,Read),
            remember_completion(Index,F,Id,K,Wire,Expected,Read),
            ( Read = synthesized(Env), K = local(Key,_), Root = root(F,Kind,Id),
              Sig = body(F,Return,Failed,_), obligation(Index,Id,Kind,Return,Expected),
              observed_type(Expected,Target), type_term(Target),
              observed_type(Actual,Source), scoped_comparable(Index,Source,Target) ->
                ( once(derive_scoped(Rules,Index,check(Env,local(Key),Target,row([],[])),_)) ->
                    Result = accepted
                ; Result = rejected ),
                root_status(Result,Failed,Path,Id,K,Target,Status)
            ; Read == unsupported -> Status = unsupported
            ; Status = synthesized )
        ; \+ memberchk(Form-Actual,Synthesis) -> mismatch(Path,Id,synthesis(K,Actual))
        ; Root = root(F,RootKind,Id), Sig = body(F,Return,Failed,_),
          modeled_feature(literal(Expected)), obligation(Index,Id,RootKind,Return,Expected) ->
            memberchk(Form-Expected-Result,Checks),
            root_status(Result,Failed,Path,Id,K,Expected,Status)
        ; Status = synthesized )
    ; Status = unsupported ).

mark_standalone_call(I,root(F,_,Id),node(F,Id,call,_,_,_,_)) :- !,
    ( trie_lookup(I,deferred(Id),true) -> true
    ; trie_insert(I,standalone_call(Id),true) ).
mark_standalone_call(_,_,_).

% A fixed parameter confirms the completion context only at an admitted
% standalone invocation. Neither a speculative inner call nor a narrowed
% read under a match arm establishes this declaration-typed presentation.
completed_read(Rules,I,Id,body(F,_,Failed,Bindings),_,Expected,_) :-
    trie_lookup(I,node(Id),value(F,local(Key,_),_,_)),
    get_assoc(Key,Bindings,binding(_,completed(Wire))),
    ( completion_witness(I,Id,Expected,Wire,_)
    ; Failed == false, trie_lookup(I,verified_completion(F,Key),T),
      \+ trie_lookup(I,deferred(Id),true), arm_keeps_binding(Rules,I,Id,Key),
      observed_type(Wire,T) ).
% A rejected surrounding expression can provisionally constrain the local.
% A standalone typed read supplies its own obligation without an invocation.
completed_read(_,Index,Id,body(F,Return,_,_),root(F,Kind,Id),Expected,Actual) :-
    Actual \== record([]), observed_type(Actual,T), type_term(T),
    obligation(Index,Id,Kind,Return,Expected), observed_type(Expected,Target), type_term(Target).

fixed_completion(I,Id,Expected,Wire,T) :-
    trie_lookup(I,fixed_argument(Id),T), \+ trie_lookup(I,arm(Id),_),
    observed_type(Expected,T), observed_type(Wire,T).

completion_witness(I,Id,_,Wire,T) :-
    ( trie_lookup(I,vector_completion(Id),T)
    ; trie_lookup(I,schema_record_completion(Id),T) ),
    observed_type(Wire,T), !.
completion_witness(I,Id,Expected,Wire,T) :- fixed_completion(I,Id,Expected,Wire,T).

% The completion context and the witness read have both been compared. The
% preorder walk has not visited subsequent body lines yet. Only a later read
% of this key can use this evidence; no earlier read can acquire it retroactively.
remember_completion(I,F,Id,local(Key,_),completed(Wire),Expected,synthesized(_)) :-
    completion_witness(I,Id,Expected,Wire,T), !,
    trie_update(I,verified_completion(F,Key),T).
remember_completion(_,_,_,_,_,_,_).

bind_completed(Path,binding(Key,Name,Type),Before,After) :-
    ( get_assoc(Key,Before,_) -> After = Before
    ; declare(Path,Key,Name,completed(Type),Before,After) ).

composite_read(Rules,Index,Path,Id,K,Completed,Actual,Failed,Status) :-
    ( Completed = completed(Wire) -> true ; Wire = Completed ),
    K = local(Key,_),
    ( Wire = rest(Element) -> Input = Element, Env = variadic(Key,T)
    ; Input = Wire, Env = bound(Key,T) ),
    ( Input = derived(Base) -> Shape = Base ; Shape = Input ),
    ( ( Input = derived(Base) ; observed_type(Input,Base) ), type_term(Base),
      ( refinable(Shape), \+ arm_keeps_binding(Rules,Index,Id,Key) ->
          Failed == false, Env = bound(Key,T), arm_constructor_type(Rules,Index,Id,Key,Base,T)
      ; T = Base ) ->
        ( observed_type(Actual,Type), type_term(Type),
          outcome(Rules,synth(Env,local(Key),Type,row([],[])),accepted) -> Status = synthesized(Env)
        ; mismatch(Path,Id,synthesis(K,Actual)) )
    ; Status = unsupported ).

% A root can also be a discarded expression or part of a deferred body.
% Only use a result expectation that agrees with the enclosing signature.
obligation(Index,Id,expr,T,T) :- \+ trie_lookup(Index,deferred(Id),true).
obligation(_,_,let(binding(_,_),some(_)),_,_).

root_status(Result,Failed,Path,Id,K,Target,Status) :-
    ( Result == unmodeled -> Status = synthesized
    ; Result == accepted -> Status = compatible
    ; Result == rejected, Failed == true -> Status = incompatible
    ; mismatch(Path,Id,root(K,Target,Result,failed(Failed))) ).

mismatch(Path,Id,Failure) :-
    throw(error(invalid_certificate(Path,Id,Failure),
        'Compare this node with Inference rules in types.md; correct the model or the compiler observation before relying on its type')).

count_slot(Counts,Status) :-
    count(private,Status,Counts),
    ( Status == unsupported ->
        increment(gap(unsupported,private_slot,rules,no_independent_witness),Counts)
    ; true ).

count(Status,Kind,Counts) :- increment(Status-Kind,Counts).

% These counters belong to the deterministic stream driver, not the rules.
% No proof queries the reporting trie or backtracks across an update.
increment(Key,Counts) :-
    ( trie_lookup(Counts,Key,N) -> M is N+1 ; M = 1 ),
    trie_update(Counts,Key,M).

total(Pairs,Status,N) :- total_kind(Pairs,Status,_,N).

total_kind(Pairs,Status,Kind,N) :- findall(V,member((Status-Kind)-V,Pairs),Vs), sum_list(Vs,N).

report(totals(Cases,Sources,Nodes),Counts) :-
    findall(Key-Count,trie_gen(Counts,Key,Count),Entries), keysort(Entries,Pairs),
    maplist(total(Pairs),[synthesized,compatible,incompatible,missing,unsupported,
                          no_declaration,no_binding_type,admitted,refused,absent_field,contextual,invalid_record,incompatible_collection,incompatible_conditional,incompatible_propagation,forbidden_propagation,incompatible_payload,delayed_context,blocked],
            [S,A,R,M,U,D,B,Y,N,H,I,J,K,L,P,Q,W,Z,Blocked]),
    total(Pairs,target,Targets),
    Typed is S+A+R+Y+N+H+I+J+K+L+P+Q+W+Z+Blocked, Checked is Typed+Targets, Percent is 100*Checked/Nodes,
    format('### Local typing certificates~n~n~d cases, ~d sources; ~d/~d expressions checked (~2f%).~n~n',
           [Cases,Sources,Checked,Nodes,Percent]),
    format('Of these, ~d value, context or invocation checks and ~d resolved target roles (no standalone type).~n~n',[Typed,Targets]),
    format('Synthesis only: ~d; compatible roots: ~d; incompatible roots in failed bodies: ~d.~n~n',[S,A,R]),
    format('Invocations and operations (including pipelines): ~d admitted, ~d refused.~n~n',[Y,N]),
    format('Integer zero-divisor diagnostics ruled out by independent operand evidence: ~d.~n~n',[Blocked]),
    format('Unmodeled: ~d unsupported, ~d without a synthesized type, ~d without a declaration, ~d without a binding type.~n~n',[U,M,D,B]),
    total(Pairs,private,Slots),
    format('Private signature slots: ~d total (separate from expression counts).~n~n',[Slots]),
    forall(member((Status-Kind)-Count,Pairs),format('- ~w ~w: ~d~n',[Status,Kind,Count])),
    findall(gap(S0,K0,C0,D0)-V,member(gap(S0,K0,C0,D0)-V,Pairs),Gaps),
    report_gaps(Gaps),
    findall(Key-V,
            ( member(Key-V,Pairs), Key = callable_gap(_,_,_,_,_) ), CallableGaps),
    report_callable_gaps(CallableGaps),
    pairs_values(CallableGaps,CallableCounts), sum_list(CallableCounts,CallableTotal),
    maplist(total_kind(Pairs,unsupported),[name,apply,call],CallableKinds),
    sum_list(CallableKinds,ExpectedCallableTotal),
    pairs_values(Gaps,GapCounts), sum_list(GapCounts,GapTotal), total_kind(Pairs,private,unsupported,PrivateUnsupported),
    ( Checked+M+U+D+B =:= Nodes, GapTotal =:= M+U+D+B+PrivateUnsupported,
      CallableTotal =:= ExpectedCallableTotal, A > 0, R > 0 -> true
    ; throw(error(incomplete_certificates,
        'Check corpus counts and retain both compatible and incompatible roots to exercise both outcomes')) ).
