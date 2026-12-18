% Wire vocabulary for typing_facts(57). Add a new version for a changed shape.
:- module(typing_facts_v57, [read_header/1, read_fact/2, fold_corpus/5]).
:- meta_predicate fold_corpus(+,3,+,-,-).

read_header(Stream) :-
    read_term(Stream, Header, []),
    ( Header == typing_facts(57) -> true
    ; throw(error(domain_error(typing_facts_version, Header),
                  'Select the matching reader before interpreting typing facts')) ).

read_fact(Stream, Fact) :-
    read_term(Stream, Term, []),
    ( ground(Term), acyclic_term(Term), Term = fact(Value), once(valid(Value)) -> Fact = Value
    ; throw(error(domain_error(typing_facts_v57, Term),
                  'Correct the serializer or bump the version and add a corresponding reader')) ).

valid(case(Path)) :- atom(Path).
valid(source(Path, Diagnostics)) :- atom(Path), uint(Diagnostics).
valid(invalid_utf8(Path)) :- atom(Path).
valid(end_source).
valid(end_corpus(Cases, Sources)) :- uint(Cases), uint(Sources).
valid(source_adt(Id,Parameters,Variants)) :-
    atom(Id), Id \== '', distinct_names(Parameters), length(Parameters,Arity),
    Variants = [_|_], maplist(source_variant(Arity),Variants,Names), distinct_names(Names).
valid(signature(Id, Name, Params, Return, Effects, Failed)) :-
    uint(Id), atom(Name), maplist(param, Params), optional(Return), atoms(Effects), boolean(Failed).
valid(declared_nominal_row(Id,Builtin,Nominal)) :-
    uint(Id), distinct_names(Builtin), distinct_names(Nominal), Nominal = [_|_],
    maplist(builtin_label,Builtin), maplist(nominal_label,Nominal).
valid(published_module_value(Key,Type)) :- module_value_key(Key), type(Type).
valid(module_value_reference(Id, Key)) :- uint(Id), module_value_key(Key).
valid(module_initializer(Id,Return,Failed)) :-
    uint(Id), type(Return), boolean(Failed).
valid(handler_clause(Id, Effect, Operation, Params, Return, Failed)) :-
    uint(Id), atom(Effect), Effect \== '', atom(Operation), Operation \== '', maplist(clause_param,Params), type(Return), boolean(Failed).
valid(external_signature(Id, Path, Name, Params, Return, Effects)) :-
    uint(Id), atom(Path), Path \== '', atom(Name), Name \== '',
    maplist(external_param, Params), type(Return), atoms(Effects).
valid(declaration_owner(Id, Package, Module)) :-
    uint(Id), atom(Package), Package \== '', atom(Module), Module \== ''.
valid(prelude_scheme(Name, Names, Effect, Fn)) :-
    atom(Name), Name \== '', distinct_names(Names), Names = [_|_], effect_binder(Effect),
    Fn = fn(_,_,_,_), type(Fn).
valid(binders(Id, Names, Effect)) :-
    uint(Id), atoms(Names), effect_binder(Effect), ( Effect \== none ; Names \== [] ).
valid(omitted(Id,Params,Result)) :-
    uint(Id), atoms(Params), boolean(Result), ( Result == true -> true ; Params \== [] ),
    sort(Params,Unique), same_length(Unique,Params).
valid(deferred(Id)) :- uint(Id).
valid(defer_layout(Container,Lines)) :- uint(Container), maplist(statement,Lines).
valid(refused_operator_operand(Id)) :- uint(Id).
valid(operator_integer_token(Id,Value)) :-
    uint(Id), integer(Value), between(0,9223372036854775807,Value).
valid(refused_literal_operand(Id,Reason)) :-
    uint(Id), Reason == shift_out_of_range.
valid(refused_divisor(Id,Op)) :- uint(Id), memberchk(Op,['Divide','Remainder']).
valid(refused_pipeline_target(Id)) :- uint(Id).
valid(blocked_selection(Id,Namespace,Reason)) :- uint(Id),
    memberchk(Namespace,[value,call_target]), memberchk(Reason,[unresolved,ambiguous]).
valid(root(Owner, Form, Id)) :- uint(Owner), root_form(Form), uint(Id).
valid(node(Owner, Id, Form, Children, Expected, Actual, Effects)) :-
    uint(Owner), uint(Id), form(Form), maplist(uint, Children),
    optional(Expected), optional(Actual), atoms(Effects).
valid(arm(Match, Result, Pattern)) :- uint(Match), uint(Result), pattern(Pattern).
valid(selected_pattern(Match,Arm,Steps,Owner,Variant)) :-
    uint(Match), uint(Arm), maplist(pattern_step,Steps),
    atom(Owner), Owner \== '', atom(Variant), Variant \== ''.
valid(match_binding(Owner,Key,Type)) :-
    uint(Owner), atom(Key), Key \== '', type(Type).
valid(completed_local(Owner,Key,Type)) :-
    uint(Owner), atom(Key), Key \== '', type(Type).
valid(decompose(Id, Annotated, Pattern)) :- uint(Id), boolean(Annotated), pattern(Pattern).
valid(written_local_annotation(Id,Text)) :- uint(Id), atom(Text), Text \== ''.
valid(resolved_local_annotation(Id,Type)) :- uint(Id), type(Type).
valid(helper(Id, Name)) :- uint(Id), atom(Name), Name \= ''.
valid(scheme_alias_binding(Owner, Key, Decl)) :-
    uint(Owner), atom(Key), Key \== '', uint(Decl).
valid(selected_fixed_alias(Id,Decl,Name)) :- uint(Id), uint(Decl), atom(Name), Name \== ''.
valid(selected_scheme_alias(Id, Decl, Source)) :- alias_selection(Id, Decl, Source).
valid(scheme_alias_initializer(Id, Decl, Source)) :- alias_selection(Id, Decl, Source).
valid(local_target(Id, Key)) :- uint(Id), atom(Key), Key \== ''.
valid(reference(Id, Declaration)) :- uint(Id), uint(Declaration).
valid(value_instance(Id, Types, Callable)) :-
    uint(Id), maplist(type, Types), Callable = fn(_,_,_,_), type(Callable).
valid(resolved_type_arguments(Id, Types)) :- uint(Id), maplist(type, Types).
valid(instance(Id, Types, Rows, Return)) :-
    uint(Id), maplist(type, Types), maplist(row, Rows), type(Return).
valid(decision(Id, Target, Declaration, Arity, Admitted, Evidence)) :-
    uint(Id), atom(Target), declaration(Declaration), boolean(Arity), boolean(Admitted), maplist(evidence, Evidence).
valid(selected_constructor(Id, Owner, Type, Variant)) :-
    uint(Id), owner(Owner), Owner \== resolved(''), atom(Type), Type \== '', atom(Variant), Variant \== ''.
valid(runtime_constructor(Id,Payloads)) :- uint(Id), maplist(type,Payloads).
valid(runtime_constructor_template(Id,Arity,Payloads)) :-
    uint(Id), uint(Arity), Arity > 0, maplist(payload(Arity),Payloads).
valid(selected_constructor_alias(Id,Terminal)) :- uint(Id), atom(Terminal), Terminal \== ''.
valid(exposed_constructor_payloads(Id,Types)) :- uint(Id), maplist(type,Types).
valid(projected_constructor(Id, Committed)) :- uint(Id), boolean(Committed).
valid(handler_entry(Id, Position, Target, Effect, Params, Retained, Args, Admitted)) :-
    uint(Id), uint(Position), atom(Target), Target \== '', atom(Effect), Effect \== '',
    maplist(type,Params), atoms(Retained), maplist(uint,Args), boolean(Admitted).
valid(handler_selection_failure(Id, Position, Reason)) :- uint(Id), uint(Position),
    memberchk(Reason,[unresolved,private_companion_target,quarantined_import]).
valid(handler_signature_gap(Id,Position,Reason)) :- uint(Id), uint(Position),
    memberchk(Reason,[quarantined,incomplete_type]).
valid(performed(Id, Effect, Name, Params, Return, Admitted)) :-
    uint(Id), atom(Effect), Effect \== '', atom(Name), Name \== '',
    maplist(type,Params), type(Return), boolean(Admitted).
valid(operation_selection_failure(Id,Reason)) :- uint(Id),
    memberchk(Reason,[unknown_effect,unknown_operation,private_companion_target]).
valid(operation_signature_gap(Id,Reason)) :- uint(Id),
    memberchk(Reason,[quarantined,incomplete_type]).
valid(schema_callable(Id, Identity, Direction, Format, Record)) :-
    uint(Id), atom(Identity), Identity \== '',
    ( Direction == validate, Format == neutral ->
        Record = refined_validate(_,_), schema_shape(Record)
    ; memberchk(Direction-Format,[decode-binary,decode-neutral,encode-binary,encode-neutral,step-binary]),
      Record = record(_), type(Record) ).
valid(schema_selection_failure(Id,Reason)) :- uint(Id),
    memberchk(Reason,[unresolved,private,wrong_kind,ambiguous,selected_without_helper]).
valid(schema_operation(Id, Identity, Shape, Admitted)) :-
    uint(Id), atom(Identity), Identity \== '', schema_shape(Shape), boolean(Admitted).
valid(pipeline_decision(Id, Target, Declaration, Arity, Admitted, Evidence)) :-
    valid(decision(Id, Target, Declaration, Arity, Admitted, Evidence)).

module_value_key(ref(owner(Package,Module),Name)) :-
    atom(Package), atom(Module), atom(Name), Name \== ''.

schema_shape(binary_decode(record(Fs))) :- type(record(Fs)).
schema_shape(binary_encode(record(Fs))) :- type(record(Fs)).
schema_shape(neutral_encode(record(Fs))) :- type(record(Fs)).
schema_shape(refined_validate(record(Es),record(Fs))) :- type(record(Es)), type(record(Fs)).

builtin_label(L) :- memberchk(L,[stdio,fs,net,db,time,random,process,concurrency]).
nominal_label(L) :- \+ builtin_label(L), \+ sub_atom(L,0,3,_,'...').

distinct_names(Names) :-
    atoms(Names), \+ memberchk('',Names), sort(Names,Unique), same_length(Names,Unique).
source_variant(Arity,variant(Name,Fields),Name) :- maplist(payload(Arity),Fields).
payload(_,self_type).
payload(Arity,T) :- type(Arity,T).

alias_selection(Id, Decl, Source) :-
    uint(Id), uint(Decl), ( Source = local(Name) ; Source = public_alias(Name) ),
    atom(Name), Name \== ''.

pattern(binding(Key,Name)) :- atom(Key), atom(Name).
pattern(fields(Fields)) :- maplist(pattern_field,Fields).
pattern(variant(Path,Args)) :- atoms(Path), maplist(pattern,Args).
pattern(Kind) :- memberchk(Kind,[wildcard,int,bool,float,string,unit]).
pattern_field(Label-P) :- atom(Label), pattern(P).
pattern_step(field(Label)) :- atom(Label), Label \== ''.
pattern_step(payload(Index)) :- uint(Index).

effect_binder(none).
effect_binder(some(E)) :- atom(E).

declaration(none).
declaration(prelude).
declaration(runtime).
declaration(some(Id)) :- uint(Id).
uint(N) :- integer(N), N >= 0.
boolean(B) :- memberchk(B, [false,true]).
atoms(Names) :- maplist(atom, Names).
param(param(Key, Name, Rest, T)) :- atom(Key), atom(Name), boolean(Rest), optional(T).
clause_param(param(Key,Name,false,T)) :- atom(Key), Key \== '', atom(Name), Name \== '', optional(T).
external_param(param(Key, Name, Rest, T)) :- atom(Key), atom(Name), boolean(Rest), type(T).
row(bind(Name, Labels)) :- atom(Name), atoms(Labels).
evidence(evidence(Id,S)) :- uint(Id), memberchk(S, [accepted,rejected,recovery]).
statement(line(Id)) :- uint(Id).
statement(defer(Lines)) :- maplist(statement,Lines).
root_form(expr).
root_form(let(Target, Annotation)) :- target(Target), annotation(Annotation).
target(pattern).
target(binding(Key, Name)) :- atom(Key), atom(Name).
annotation(none).
annotation(some(T)) :- atom(T).
form(K) :- memberchk(K, [missing,hole,string,int,float,bool,unit,call,decode,encode,
                         validate,try,dict,vec,match,if,begin,branch]).
form(local(Key, Name)) :- atom(Key), atom(Name).
form(name(Path)) :- atoms(Path).
form(apply(Types)) :- atoms(Types).
form(handle(Count)) :- uint(Count).
form(perform(Path, Op)) :- atoms(Path), atom(Op).
form(field(Name)) :- atom(Name).
form(record(Names)) :- atoms(Names).
form(prefix(Op)) :- atom(Op).
form(binary(Op)) :- atom(Op).

optional(none).
optional(T) :- type(T).
% Parameter indices are local to a declaration, never ordinary node types.
type(T) :- type(0,T).
type(N,parameter(I)) :- uint(I), I < N.
type(_,T) :- memberchk(T, [int,string,bool,float,unit]).
type(_,rigid(Id, Name)) :- atom(Id), atom(Name).
type(N,adt(Owner, Name, Args)) :- owner(Owner), atom(Name), maplist(type(N), Args).
type(N,singleton(Base, Variant)) :- type(N,Base), atom(Variant).
type(N,finite_set(Base, Variants)) :- type(N,Base), atoms(Variants).
type(N,unresolved(Base, Variants, Others)) :- type(N,Base), atoms(Variants), maplist(alternative(N), Others).
type(N,record(Fields)) :- maplist(field(N), Fields).
type(N,fn(Params, Rest, Return, effects(Labels))) :-
    maplist(type(N), Params), rest(N,Rest), type(N,Return), atoms(Labels).
owner(builtin).
owner(resolved(Id)) :- atom(Id).
field(N,Name-T) :- atom(Name), type(N,T).
alternative(N,alternative(Name, Args, Variant)) :- atom(Name), maplist(type(N), Args), atom(Variant).
rest(_,none).
rest(N,some(T)) :- type(N,T).

% Hold at most one source so forward references and child observations are
% available together. Only the outer loop accepts file and case boundaries.
fold_corpus(Stream, Step, Initial, Final, Totals) :-
    read_header(Stream),
    ( consume(Stream, Step, totals(0,0,0), Totals, Initial, Final) -> true
    ; throw(error(invalid_corpus, 'Check source boundaries and counts in --corpus output')) ).

consume(Stream, Step, totals(C,S,N), Totals, State, Final) :-
    read_fact(Stream, Fact),
    ( Fact = end_corpus(C,S) ->
        C > 0, S > 0, N > 0,
        read_term(Stream,Tail,[]), Tail == end_of_file, at_end_of_stream(Stream),
        Totals = totals(C,S,N), Final = State
    ; ( Fact = case(_) -> C1 is C+1, S1 = S, N1 = N, Updated = State
      ; Fact = invalid_utf8(_) -> C1 = C, S1 is S+1, N1 = N, Updated = State
      ; Fact = source(Path,_) -> C1 = C, S1 is S+1,
        read_source(Stream,Facts,N,N1),
        once(call(Step,source(Path,Facts),State,Updated)) ),
      consume(Stream,Step,totals(C1,S1,N1),Totals,Updated,Final) ).

read_source(Stream,Facts,N,Total) :-
    read_fact(Stream,Fact),
    ( Fact == end_source -> Facts = [], Total = N
    ; functor(Fact,Kind,_), memberchk(Kind,[node,root,deferred,defer_layout,source_adt,prelude_scheme,signature,handler_clause,module_initializer,published_module_value,module_value_reference,external_signature,declared_nominal_row,declaration_owner,binders,omitted,arm,selected_pattern,match_binding,completed_local,decompose,written_local_annotation,resolved_local_annotation,decision,pipeline_decision,refused_pipeline_target,refused_operator_operand,operator_integer_token,refused_literal_operand,refused_divisor,blocked_selection,performed,operation_selection_failure,operation_signature_gap,handler_entry,handler_selection_failure,handler_signature_gap,selected_constructor,runtime_constructor,runtime_constructor_template,selected_constructor_alias,exposed_constructor_payloads,projected_constructor,schema_callable,schema_operation,schema_selection_failure,resolved_type_arguments,instance,helper,local_target,scheme_alias_binding,selected_fixed_alias,selected_scheme_alias,scheme_alias_initializer,reference,value_instance]),
      ( Kind == node -> Next is N+1 ; Next = N ),
      Facts = [Fact|Rest], read_source(Stream,Rest,Next,Total) ).
