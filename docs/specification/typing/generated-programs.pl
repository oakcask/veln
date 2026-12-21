:- module(generated_programs,[generate/2]).
:- use_module(library(process)).
:- use_module(library(pairs),[pairs_values/2]).
:- use_module(library(filesex),[delete_directory_and_contents/1]).
:- use_module(library(readutil),[read_file_to_string/3]).
:- use_module(library(random)).
:- use_module('typing-rules-export.pl').
:- use_module('typing-model.pl').
:- use_module('private-flow.pl').
:- use_module('direct-calls.pl').
:- use_module('function-values.pl').
:- use_module('handler-certificates.pl').
:- use_module('hole-certificates.pl').
:- use_module('arm-read-certificates.pl', [index_parameter_roots/3]).
:- use_module('perform-certificates.pl', [check_perform/6,mark_effect_children/2]).
:- use_module('operator-certificates.pl').
:- use_module('divisor-type-evidence.pl',[divisor_operand_evidence/7]).
:- use_module('propagation-certificates.pl',[check_try/7]).
:- use_module('delayed-vector-certificates.pl').
:- use_module('schema-record-completion.pl').
:- use_module('constructor-certificates.pl').
:- use_module('source-variance.pl').
:- use_module('observed-types.pl').
:- use_module('typing-facts-v56.pl').
:- ensure_loaded('../source-surface-executable.pl').

% The algorithm chooses a finite grammar and clause order. Types, including
% the intermediate record and identity instances, come from the rule data.
generate(Depth,Seed) :-
    between(0,4,Depth), integer(Seed),
    setup_call_cleanup(
        process_create('target/debug/veln-repo-typing-oracle',['--generated-batch'],
                       [stdin(pipe(In)),stdout(pipe(Out)),process(Pid)]),
        once(( set_stream(In,encoding(utf8)), set_stream(Out,encoding(utf8)),
               generate_programs(observer(In,Out),Depth,Seed) )),
        close_observer(In,Out,Pid)).

close_observer(In,Out,Pid) :-
    close(In), close(Out), process_wait(Pid,Exit),
    ( Exit == exit(0) -> true ; throw(error(generated_observer_exit(Exit),_)) ).

generate_programs(Observer,Depth,Seed) :-
    set_random(seed(Seed)),
    set_prolog_flag(occurs_check,true),
    read_rules('docs/specification/typing/type-relations.pl',Source),
    index_rules(Source,Rules), include(literal_rule,Source,Leaves),
    random_permutation(Leaves,Shuffled),
    findall(T-E,(derive(Shuffled,synth([],E,T,row([],[])),_),scalar(T,_,_)),Literals),
    length(Literals,3),
    check_operator_programs(Observer,Rules),
    check_literal_operators(Observer,Rules),
    check_constant_divisors(Observer,Rules),
    check_divisor_field_evidence(Observer,Rules),
    check_selected_field_divisor_source(Rules),
    check_aggregate_divisor_sources(Rules),
    check_divisor_unit_variadic_evidence(Observer,Rules),
    check_divisor_conditional_guards(Observer,Rules),
    check_divisor_match_bindings(Observer,Rules),
    check_divisor_match_scrutinees(Observer,Rules),
    check_divisor_joined_guards(Observer,Rules),
    check_divisor_option_join(Observer,Rules),
    check_divisor_constructor_patterns(Observer,Rules),
    check_divisor_propagation(Observer,Rules),
    check_divisor_record_equality(Observer,Rules),
    check_divisor_structural_equality(Observer,Rules),
    check_operator_argument_blocks(Observer,Rules),
    check_selection_argument_blocks(Observer,Rules),
    check_annotation_argument_blocks(Observer,Rules),
    check_pipeline_programs(Observer,Rules),
    check_pipeline_refusals(Observer,Rules),
    check_published_module_values(Observer,Rules),
    check_hole_programs(Observer,Rules),
    check_unconstrained_hole_programs(Observer,Rules),
    check_string_concat_programs(Observer,Rules),
    check_text_helper_programs(Observer,Rules),
    check_byte_integer_programs(Observer,Rules),
    check_stdio_programs(Observer,Rules),
    check_time_programs(Observer,Rules),
    check_channel_receive_programs(Observer,Rules),
    check_channel_send_programs(Observer,Rules),
    check_channel_sender_programs(Observer,Rules),
    check_channel_select_many_programs(Observer,Rules),
    check_channel_select_pair_programs(Observer,Rules),
    check_channel_bounded_programs(Observer,Rules),
    check_task_join_programs(Observer,Rules),
    check_task_cancellation_programs(Observer,Rules),
    check_task_creation_programs(Observer,Rules),
    check_nominal_invocation_programs(Observer,Rules),
    check_committed_nominal_call_programs(Observer,Rules),
    check_unconstrained_row_programs(Observer,Rules),
    check_explicit_refusal_programs(Observer,Rules),
    check_explicit_value_arity_programs(Observer,Rules),
    check_selected_fixed_alias_programs(Observer,Rules),
    check_provider_state_programs(Rules),
    check_provider_update_programs(Rules),
    check_selected_scheme_alias_programs(Observer,Rules),
    check_omitted_scheme_alias_programs(Observer,Rules),
    check_resolved_type_argument_programs(Observer,Rules),
    check_handled_invocation_programs(Observer,Rules),
    check_selected_query_programs(Rules),
    check_callsite_programs(Observer,Rules),
    check_completed_argument_programs(Observer,Rules),
    check_delayed_vector_programs(Observer,Rules),
    check_rollback_vector_programs(Observer,Rules),
    check_schema_record_completion_programs(Observer,Rules),
    check_arm_read_programs(Observer,Rules),
    check_residual_arm_programs(Observer,Rules),
    check_pattern_binder_programs(Observer,Rules),
    check_qualified_pattern_programs(Observer,Rules),
    check_field_arm_programs(Observer,Rules),
    check_temporary_field_programs(Observer,Rules),
    check_disjoint_field_programs(Observer,Rules),
    check_nested_field_residual_programs(Observer,Rules),
    check_committed_match_programs(Observer,Rules),
    check_perform_programs(Observer,Rules),
    check_handled_match_programs(Observer,Rules),
    check_handler_programs(Observer,Rules),
    check_construction_operation_programs(Observer,Rules),
    check_clause_programs(Observer,Rules),
    check_clause_pattern_programs(Observer,Rules),
    check_initializer_programs(Observer,Rules,Literals),
    check_published_initializer_programs(Observer,Rules),
    check_handler_block_programs(Observer,Rules),
    check_handler_root_programs(Observer,Rules),
    check_handler_conditional_programs(Observer,Rules),
    check_handler_parameter_programs(Observer,Rules),
    check_handler_nullary_programs(Observer,Rules),
    check_private_explicit_programs(Observer,Rules),
    check_private_callback_programs(Observer,Rules),
    check_private_conditional_programs(Observer,Rules),
    check_private_branch_aggregate_programs(Observer,Rules),
    check_private_constructor_programs(Observer,Rules),
    check_private_vector_payload_programs(Observer,Rules),
    check_private_contributed_vector_programs(Observer,Rules),
    check_private_nested_collection_programs(Observer,Rules),
    check_import_target_paths(Rules),
    check_variance_programs(Observer,Rules),
    check_propagation_programs(Observer,Rules),
    check_projection_programs(Observer,Rules),
    check_literal_propagation_programs(Observer,Rules),
    check_fixed_constructor_programs(Observer,Rules),
    check_runtime_constructor_programs(Observer,Rules),
    check_contextual_runtime_template_programs(Observer,Rules),
    check_constructor_alias_programs(Rules),
    check_exposed_constructor_programs(Rules),
    check_nullary_programs(Observer,Rules),
    check_refined_constructor_programs(Observer,Rules),
    check_inferred_constructor_programs(Observer,Rules),
    check_projected_constructor_programs(Observer,Rules),
    check_schema_programs(Observer,Rules),
    check_schema_decoder_programs(Observer,Rules),
    check_schema_step_programs(Observer,Rules),
    check_schema_validator_programs(Observer,Rules),
    check_schema_encoder_programs(Observer,Rules),
    check_value_variance_programs(Observer,Rules),
    check_fixed_reference_programs(Observer,Rules),
    forall(between(0,Depth,N),level(Observer,Rules,Seed,N,Literals)),
    format('Checked generated expressions, mutations, selected evidence and permutations: depth ~d, seed ~d~n',[Depth,Seed]).

check_initializer_programs(Observer,Rules,Literals) :-
    forall((member(T-literal(K),Literals),scalar(T,_,Text)),
        ( ( once(derive(Rules,check([],literal(K),int,row([],[])),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'let sample: Int = ~s~n',[Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(module_initializer(F,int,Failed),Facts),
            memberchk(root(F,expr,N),Facts), memberchk(node(F,N,K,[],int,T,[]),Facts) -> true
          ; throw(error(generated_initializer_mismatch(T,Source),_)) ) )).

check_published_initializer_programs(Observer,Rules) :-
    forall((member(A-AType-Literal,[int-"Int"-"7",bool-"Bool"-"true"]),
            member(E-EType,[int-"Int",bool-"Bool"])),
        ( Key = ref(owner('',''),fixed), Env = published_value(Key,A), Expr = reference(Key),
          once(derive(Rules,synth(Env,Expr,T,row([],[])),_)),
          ( once(derive(Rules,check(Env,Expr,E,row([],[])),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'let fixed: ~s = ~s~n~nlet sample: ~s = fixed~n',[AType,Literal,EType]),
          ( observe(Observer,Source,Failed,Facts), memberchk(published_module_value(Key,A),Facts),
            memberchk(module_value_reference(N,Key),Facts),
            memberchk(node(F,N,name([fixed]),[],E,T,[]),Facts),
            memberchk(module_initializer(F,E,Failed),Facts), memberchk(root(F,expr,N),Facts) -> true
          ; throw(error(generated_published_initializer_mismatch(A,E,Source),_)) ) )).

check_clause_programs(Observer,Rules) :-
    forall(member(Type-Syntax,[int-"Int",bool-"Bool"]),
        ( once(derive(Rules,synth(bound(key,Type),local(key),T,row([],[])),_)),
          ( once(derive(Rules,assignable(T,int),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'effect Sample~n\tvalue() -> Int~nend~n~nhandler sample(x: ~s) for Sample~n\tvalue() => x~nend~n',[Syntax]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(handler_clause(F,'Sample',value,[param(K,x,false,Type)],int,Failed),Facts),
            memberchk(root(F,expr,N),Facts), memberchk(node(F,N,local(K,x),[],int,T,[]),Facts) -> true
          ; throw(error(generated_clause_result_mismatch(T,Source),_)) ) )).

check_clause_pattern_programs(Observer,Rules) :-
    forall(member(A-Text,[int-"Int",bool-"Bool"]),
        ( P = adt(builtin,'Option',[A]),
          once(derive(Rules,binding_type(P,[payload('Some',only)],T),_)),
          once(derive(Rules,synth(bound(key,T),local(key),U,row([],[])),_)),
          ( once(derive(Rules,assignable(U,int),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'effect Sample~n\tvalue(input: Option<~s>) -> Int~nend~n~nhandler sample() for Sample~n\tvalue(input) => match input~n\t\tSome(item) => item~n\t\tNone => 0~n\tend~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(handler_clause(F,'Sample',value,_,int,Failed),Facts),
            memberchk(arm(_,N,variant(['Some'],[binding(K,item)])),Facts),
            memberchk(match_binding(F,K,T),Facts), memberchk(node(F,N,local(K,item),[],int,U,[]),Facts) -> true
          ; throw(error(generated_clause_pattern_mismatch(A,Source),_)) ) )).

check_callsite_programs(Observer,Rules) :-
    once(derive(Rules,callsite_type(Location),_)),
    forall(member(T-Text,[int-"Int",string-"String"]),
        ( once(derive(Rules,synth(Location,field(start_line),U,row([],[])),_)),
          ( T == U -> Failed = false ; Failed = true ),
          format(string(Source),'fn sample() -> ~s callsite~n\tcallsite.start_line~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(signature(F,sample,[],T,[],Failed),Facts),
            memberchk(node(F,_,local(_,callsite),[],_,Wire,[]),Facts), observed_type(Wire,Location) -> true
          ; throw(error(generated_callsite_mismatch(T,Source),_)) ) )).

check_delayed_vector_programs(Observer,Rules) :-
    forall((scalar(K,Name,Literal),
            member(Mode,[vector_peer,dictionary_peer,annotation,tail,fixed_call,explicit_call,ordinary_alias_call,call_tail,call_branch,
                         branch_tail,branch_annotation,match_tail,match_annotation,nested_match])),
        ( T = adt(builtin,'Vec',[K]), once(derive(Rules,delayed_vector_context(T),_)),
          delayed_vector_source(Mode,Name,Literal,Source),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,_,R,[],false),Facts),
            Root = root(F,let(binding(Key,values),none),N), memberchk(Root,Facts),
            Node = node(F,N,vec,[],none,none,[]), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), index_delayed_vectors(I,Facts),
                  check_delayed_vector(Rules,I,generated,Node,body(F,R,false,none),Root,delayed_context),
                  trie_lookup(I,first_vector_read(F,Key),read(Read,_)),
                  trie_lookup(I,vector_completion(Read),T) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_delayed_vector_mismatch(Mode,K,Source),_)) ) )).

check_rollback_vector_programs(Observer,Rules) :-
    forall((member(Mode,[annotation,call]), member(Old-New-Element,["Int"-"String"-string,"String"-"Int"-int])),
        ( T = adt(builtin,'Vec',[Element]), once(derive(Rules,delayed_vector_context(T),_)),
          ( Mode == annotation -> format(string(Complete),'let fixed: Vec<~s> = values',[New])
          ; format(string(Complete),'keep<~s>(values)',[New]) ),
          ( Mode == annotation -> BadLine = "let bad = 1 % 0"
          ; Old == "Int" -> BadLine = "let _ = absent<Int>(1)"
          ; BadLine = "let _: Vec<Int, String> = [1]" ),
          format(string(Source), 'fn consume<T, effect E>(value: T) -> ()~n\t()~nend~n~nfn keep<T, effect E>(values: Vec<T>) -> Vec<T>~n\tvalues~nend~n~nfn sample() -> ()~n\tlet values = []~n\tconsume<Int>(begin~n\t\t~s~n\t\tkeep<~s>(values)~n\t\t0~n\tend)~n\t~s~n\t()~nend~n',
                 [BadLine,Old,Complete]),
          ( observe(Observer,Source,true,Facts), memberchk(signature(F,sample,_,unit,[],true),Facts),
            Root = root(F,let(binding(Key,values),none),N), memberchk(Root,Facts),
            Node = node(F,N,vec,[],none,none,[]), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), index_delayed_vectors(I,Facts),
                  index_vector_rollbacks(Rules,I,generated,Facts),
                  check_delayed_vector(Rules,I,generated,Node,body(F,unit,true,none),Root,delayed_context),
                  trie_lookup(I,vector_rollback_next(F,Key),read(Read,_)),
                  trie_lookup(I,vector_completion(Read),T) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_rollback_vector_mismatch(Mode,Old,New,Source),_)) ) )).

check_schema_record_completion_programs(Observer,Rules) :-
    forall((scalar(K,Name,_), member(Mode,[vector,scalar])),
        ( T = adt(builtin,'Vec',[K]),
          ( Mode == vector -> format(string(Syntax),'Vec<~s>',[Name]), Field = T
          ; Syntax = Name, Field = K ),
          Record = record([meta-record([items-Field])]),
          once(derive(Rules,schema_signature(neutral_encode(Record),encode,[Record],_),_)),
          ( once(derive(Rules,delayed_vector_context(Field),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'schema Wire~n~n\tmeta: { items : ~s }~nend~n~nfn sample() -> ()~n\tlet packet = { meta: { items: [] } }~n\tlet wrapped = encode Wire from packet~n\t()~nend~n',[Syntax]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(signature(F,sample,[],unit,[],Failed),Facts),
            memberchk(schema_operation(E,'Wire',neutral_encode(Wire),Admitted),Facts),
            observed_type(Wire,Record), schema_decision(Failed,Admitted),
            memberchk(root(F,let(binding(_,wrapped),none),E),Facts),
            memberchk(node(F,E,encode,[Read],_,_,_),Facts),
            Root = root(F,let(binding(_,packet),none),N), memberchk(Root,Facts),
            Node = node(F,N,record([meta]),_,_,_,_), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), index_schema_record_completion(I,Facts),
                  ( Failed == false ->
                      check_schema_record_completion(Rules,I,generated,Node,
                          body(F,unit,Failed,none),Root,delayed_context),
                      trie_lookup(I,schema_record_completion(Read),Record)
                  ; \+ check_schema_record_completion(Rules,I,generated,Node,
                          body(F,unit,Failed,none),Root,_) ) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_schema_record_completion_mismatch(K,Mode,Source),_)) ) )).

delayed_vector_source(vector_peer,_,Literal,Source) :- !,
    format(string(Source),'fn sample()~n\tlet values = []~n\t[[~s], values]~nend~n',[Literal]).
delayed_vector_source(dictionary_peer,_,Literal,Source) :- !,
    format(string(Source),'fn sample() -> ()~n\tlet values = []~n\tlet dictionary = { 1: [~s], 2: values }~n\t()~nend~n',[Literal]).
delayed_vector_source(Mode,Name,_,Source) :- delayed_vector_source(Mode,Name,Source).

delayed_vector_source(annotation,Name,Source) :-
    format(string(Source),'fn sample() -> ()~n\tlet values = []~n\tlet fixed: Vec<~s> = values~n\t()~nend~n',[Name]).
delayed_vector_source(tail,Name,Source) :-
    format(string(Source),'fn sample() -> Vec<~s>~n\tlet values = []~n\tvalues~nend~n',[Name]).
delayed_vector_source(fixed_call,Name,Source) :-
    format(string(Source),'fn keep(values: Vec<~s>, tag: Bool) -> Vec<~s>~n\tvalues~nend~n~nfn sample() -> ()~n\tlet values = []~n\tkeep(values, true)~n\t()~nend~n',[Name,Name]).
delayed_vector_source(explicit_call,Name,Source) :-
    format(string(Source),'fn keep<T>(values: Vec<T>, tag: Bool) -> Vec<T>~n\tvalues~nend~n~nfn sample() -> ()~n\tlet values = []~n\tlet kept = keep<~s>(values, false)~n\t()~nend~n',[Name]).

delayed_vector_source(ordinary_alias_call,Name,Source) :-
    format(string(Source),'fn keep<T>(values: Vec<~s>, tag: T) -> T~n\ttag~nend~n~nfn sample() -> ()~n\tlet pick = keep~n\tlet values = []~n\tlet kept = pick(values, false)~n\t()~nend~n',[Name]).

delayed_vector_source(call_tail,Name,Source) :-
    format(string(Source),'fn take(values: Vec<~s>) -> Int~n\t1~nend~n~nfn sample() -> Int~n\tlet values = []~n\ttake(values)~nend~n',[Name]).
delayed_vector_source(call_branch,Name,Source) :-
    format(string(Source),'fn take(values: Vec<~s>) -> Int~n\t1~nend~n~nfn sample(flag: Bool) -> ()~n\tlet values = []~n\tlet fixed: Int = take(if flag~n\t\tvalues~n\telse~n\t\t[]~n\tend)~n\t()~nend~n',[Name]).

delayed_vector_source(branch_tail,Name,Source) :-
    format(string(Source),'fn sample(flag: Bool) -> Vec<~s>~n\tlet values = []~n\tif flag~n\t\tvalues~n\telse~n\t\t[]~n\tend~nend~n',[Name]).
delayed_vector_source(branch_annotation,Name,Source) :-
    format(string(Source),'fn sample(flag: Bool) -> ()~n\tlet values = []~n\tlet fixed: Vec<~s> = if flag~n\t\t[]~n\telse~n\t\tvalues~n\tend~n\t()~nend~n',[Name]).

delayed_vector_source(match_tail,Name,Source) :-
    format(string(Source),'fn sample(flag: Option<Bool>) -> Vec<~s>~n\tlet values = []~n\tmatch flag~n\t\tSome(_) => values~n\t\tNone => []~n\tend~nend~n',[Name]).
delayed_vector_source(match_annotation,Name,Source) :-
    format(string(Source),'fn sample(flag: Option<Bool>) -> ()~n\tlet values = []~n\tlet fixed: Vec<~s> = match flag~n\t\tSome(_) => []~n\t\tNone => values~n\tend~n\t()~nend~n',[Name]).

delayed_vector_source(nested_match,Name,Source) :-
    format(string(Source),'fn sample(state: Option<Bool>, flag: Bool) -> Vec<~s>~n\tlet values = []~n\tmatch state~n\t\tSome(_) => if flag~n\t\t\tvalues~n\t\telse~n\t\t\t[]~n\t\tend~n\t\tNone => []~n\tend~nend~n',[Name]).

check_completed_argument_programs(Observer,Rules) :-
    forall(member(T-Text,[int-"Int",string-"String"]),
        ( B = adt(builtin,'Option',[T]), Row = row([],[]),
          once(derive(Rules,synth(bound(key,B),local(key),Read,Row),_)),
          once(derive(Rules,synth(direct(accept,[B],unit,Row),call(accept,[arg(Read,accepted)]),unit,Row),_)),
          format(string(Source),'fn fresh<T>() -> Option<T>~n\tNone~nend~n~nfn accept(value: Option<~s>) -> ()~n\t()~nend~n~nfn sample() -> ()~n\tlet value = fresh()~n\taccept(value)~n\tlet _ = value~n\t()~nend~n',[Text]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],unit,[],false),Facts),
            memberchk(completed_local(F,K,B),Facts),
            memberchk(node(F,N,local(K,value),[],B,Read,[]),Facts),
            memberchk(decision(Call,accept,_,true,true,[evidence(N,accepted)]),Facts),
            memberchk(root(F,expr,Call),Facts),
            memberchk(node(F,Later,local(K,value),[],none,Read,[]),Facts), Later \== N -> true
          ; throw(error(generated_completed_argument_mismatch(T,Source),_)) ) )).

% Vary the written payload type, keeping an unrelated result error.
check_committed_match_programs(Observer,Rules) :-
    forall(member(T-Text-Zero,[int-"Int"-"0",bool-"Bool"-"false"]),
        ( once(derive(Rules,binding_type(adt(builtin,'Option',[T]),[payload('Some',only)],U),_)),
          once(derive(Rules,synth(bound(payload,U),local(payload),Read,row([],[])),_)),
          format(string(Source),'fn sample(x: Option<~s>) -> Int~n\tlet y = match x~n\t\tSome(payload) => payload~n\t\tNone => ~s~n\tend~n\t"wrong result"~nend~n',[Text,Zero]),
          ( observe(Observer,Source,true,Facts), memberchk(signature(F,sample,_,int,[],true),Facts),
            memberchk(arm(_,N,variant(['Some'],[binding(Key,payload)])),Facts),
            memberchk(match_binding(F,Key,Type),Facts), observed_type(Type,U),
            memberchk(node(F,N,local(Key,payload),[],_,Actual,[]),Facts), observed_type(Actual,Read) -> true
          ; throw(error(generated_committed_match_mismatch(T,Source),_)) ) )).

check_string_concat_programs(Observer,Rules) :-
    forall(member(T-Text,[string-"\"tail\"",int-"7"]),
        ( once(derive(Rules,runtime_signature([string,concat],Ps,R,[]),_)),
          Row = row([],[]),
          Args = [arg(string,accepted),arg(T,accepted)],
          ( once(derive(Rules,synth(direct(concat,Ps,R,Row),call(concat,Args),R,Row),_)) ->
              Rejected = false, Admitted = true
          ; Rejected = true, Admitted = false ),
          format(string(Source),'fn sample() -> String~n\tstring::concat("prefix", ~s)~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'string::concat',runtime,true,Admitted,[_,_]),Facts),
            memberchk(node(_,N,call,_,_,Wire,[]),Facts), observed_type(Wire,R) -> true
          ; throw(error(generated_string_concat_mismatch(T,Source),_)) ) )).

check_text_helper_programs(Observer,Rules) :-
    forall((member(H-Return-Leading-Types,[
                string_split_once-"Option<{ left : String, right : String }>"-"\"head\", "-[string],
                string_parse_int-"Result<Int, String>"-""-[]]),
            member(T-Text,[string-"\"7\"",bool-"false"])),
        ( append(Types,[T],Args),
          ( once(derive(Rules,synth(prelude,helper(H,Args),R,row([],[])),_)) -> Failed = false
          ; Failed = true ),
          format(string(Source),'fn sample() -> ~s~n\t~w(~s~s)~nend~n',[Return,H,Leading,Text]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(helper(C,H),Facts),
            memberchk(node(_,_,call,[C|_],_,Wire,[]),Facts),
            ( Failed == false -> observed_type(Wire,R) ; true ) -> true
          ; throw(error(generated_text_helper_mismatch(H,T,Source),_)) ) )).

check_byte_integer_programs(Observer,Rules) :-
    View = adt(owner(resolved,'ByteView'),'ByteView',[]),
    forall((member(Direction,[read,write]),
            once(derive(Rules,byte_integer_helpers(Direction,Names),_)),
            member(H,Names), generated_byte_argument(Direction,View,T,Arg,Param,Return)),
        ( ( once(derive(Rules,synth(prelude,helper(H,[T]),R,row([],[])),_)) -> Failed = false
          ; Failed = true ),
          format(string(Source),'fn sample~s -> ~s~n\t~w(~s)~nend~n',[Param,Return,H,Arg]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(helper(C,H),Facts),
            memberchk(node(_,_,call,[C|_],_,Wire,[]),Facts),
            ( Failed == false -> observed_type(Wire,R) ; true ) -> true
          ; throw(error(generated_byte_integer_mismatch(H,T,Source),_)) ) )).

generated_byte_argument(read,View,View,"view","(view: ByteView)","Result<Int, String>").
generated_byte_argument(read,_,int,"7","()","Result<Int, String>").
generated_byte_argument(write,_,int,"7","()","Result<ByteChunk, String>").
generated_byte_argument(write,_,bool,"false","()","Result<ByteChunk, String>").

check_unconstrained_row_programs(Observer,Rules) :-
    B = rigid(ref(builtin,relay),t),
    once(derive(Rules,callback_solution([],Mask),_)),
    type_terms:builtin_labels(Labels),
    findall(L,(nth0(I,Mask,yes),nth0(I,Labels,L)),Solution),
    forall((member(Arg-Text,[int-"7",bool-"false"]), member(Tail,["",", ...E"])),
        ( once(derive(Rules,instantiate_all([B],[int],[B,B],[T,P]),_)),
          Row = row([ref(builtin,stdio)],[]),
          ( once(derive(Rules,synth(direct(relay,[P],T,Row),call(relay,[arg(Arg,accepted)]),T,Row),_)) ->
              Rejected = false, Admitted = true, Result = T, Effects = [stdio]
          ; Rejected = true, Admitted = false, Result = none, Effects = [] ),
          format(string(Source),'fn relay<T, effect E>(value: T) -> T effects [stdio~s]~n\tstdio::println("relay")~n\tvalue~nend~n~nfn sample() -> Int effects [stdio]~n\trelay<Int>(~s)~nend~n',[Tail,Text]),
          ( observe(Observer,Source,Rejected,Facts), memberchk(decision(N,relay,some(_),true,Admitted,[_]),Facts),
            memberchk(node(_,N,call,[C,_],_,Result,Effects),Facts),
            ( Admitted == true -> memberchk(instance(C,[int],[bind('$explicit_call_row',Solution)],T),Facts)
            ; \+ memberchk(instance(C,_,_,_),Facts) ) -> true
          ; throw(error(generated_unconstrained_row_mismatch(Arg,Tail,Source),_)) ) )).

check_explicit_refusal_programs(Observer,Rules) :-
    B = rigid(ref(builtin,relay),t),
    forall(member(Arg-A-Text,[int-"Int"-"x",bool-"Bool"-"x",bool-"Bool"-"false"]),
        ( once(derive(Rules,instantiate_all([B],[int],[B],[P]),_)),
          ( once(derive(Rules,assignable(Arg,P),_)) -> Failed = false, Admitted = true, Row = [stdio]
          ; Failed = true, Admitted = false, Row = [] ),
          format(string(Source),'fn relay<T, effect E>(f: fn(T) -> T effects [...E], value: T) -> T effects [...E]~n\tf(value)~nend~n~nfn traced(value: Int) -> Int effects [stdio]~n\tstdio::println("value")~n\tvalue~nend~n~nfn sample(x: ~s) -> Int effects [stdio]~n\trelay<Int>(traced, ~s)~nend~n',[A,Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(decision(N,relay,some(_),true,Admitted,_),Facts),
            memberchk(node(_,N,call,[C,_,_],_,_,Row),Facts),
            ( Admitted == true -> memberchk(instance(C,[int],[bind('$explicit_call_row',[stdio])],int),Facts)
            ; \+ memberchk(instance(C,_,_,_),Facts) ) -> true
          ; throw(error(generated_explicit_refusal_mismatch(Arg,Source),_)) ) )).

check_explicit_value_arity_programs(Observer,Rules) :-
    forall(member(Args,[[],["traced"],["traced","7"],["traced","7","8"]]),
        ( ( once(derive(Rules,fixed_arity_refusal([callback,value],Args),_)) ->
                Failed = true, Arity = false, Result = none, Effects = []
          ; Failed = false, Arity = true, Result = int, Effects = [stdio] ),
          atomic_list_concat(Args,', ',Arguments),
          format(string(Source),'fn relay<T, effect E>(f: fn(T) -> T effects [...E], value: T) -> T effects [...E]~n\tf(value)~nend~n~nfn traced(value: Int) -> Int effects [stdio]~n\tstdio::println("value")~n\tvalue~nend~n~nfn sample() -> Int effects [stdio]~n\trelay<Int>(~a)~nend~n',[Arguments]),
          ( observe(Observer,Source,Failed,Facts), memberchk(decision(N,relay,some(_),Arity,Arity,_),Facts),
            memberchk(node(_,N,call,[C|_],int,Result,Effects),Facts),
            ( Arity == true -> memberchk(instance(C,[int],[bind('$explicit_call_row',[stdio])],int),Facts)
            ; \+ memberchk(instance(C,_,_,_),Facts) ) -> true
          ; throw(error(generated_explicit_value_arity_mismatch(Args,Source),_)) ) )).

check_provider_state_programs(Rules) :-
    forall((member(Initial-Text,[int-"Int",bool-"Bool"]), member(Mode,[inferred,contextual])),
        ( ( Mode == inferred -> Hint = none, ResultSyntax = "()", End = "\n\t()", Prefix = "let cell = "
          ; Hint = some(int), ResultSyntax = "io_provider::State<Int>", End = "", Prefix = "" ),
          once(derive(Rules,provider_state_types(Hint,value(Initial),Parameter,Result,Labels),_)),
          ( once(derive(Rules,assignable(Initial,Parameter),_)) -> Failed = false, Status = admitted
          ; Failed = true, Status = refused ),
          format(string(Source),'use io_provider from "std"~nfn sample(x: ~s) -> ~s effects [concurrency]~n\t~sio_provider::state(x)~s~nend~n',
              [Text,ResultSyntax,Prefix,End]),
          ( generated_project_facts(Source,Facts), memberchk(signature(F,sample,_,Return,_,Failed),Facts),
            member(Call,Facts), Call = node(F,_,call,_,_,Wire,ObservedLabels), observed_type(Wire,Result),
            ( Status == admitted -> ObservedLabels == Labels ; ObservedLabels == [] ),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,Return,Failed,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_provider_state_mismatch(Initial,Mode,Source),_)) ) )).

check_provider_update_programs(Rules) :-
    once(derive(Rules,provider_state_type(int,Cell),_)),
    forall(member(case(Replacement,Ty,Value,Effect,Print,Refs),
        [case(int,"Int","next","","",[]),
         case(bool,"Bool","false","","",[]),
         case(int,"Int","next"," effects [stdio]","\tstdio::println(\"update\")\n",[ref(builtin,stdio)])]),
        ( Actual = fn([int,int],none,record([result-string,state-Replacement]),row(Refs,[])),
          once(derive(Rules,provider_update_types(Cell,int,Actual,[Cell,int,Required],Result,Labels),_)),
          ( once(derive(Rules,assignable(Actual,Required),_)) -> Failed = false, Status = admitted
          ; Failed = true, Status = refused ),
          format(string(Source),'use io_provider from "std"~nfn action(x: Int, next: Int) -> {state: ~s, result: String}~s~n~s\t{state: ~s, result: "outcome"}~nend~nfn sample(cell: io_provider::State<Int>) -> String effects [concurrency]~n\tio_provider::update(cell, 1, action)~nend~n',
              [Ty,Effect,Print,Value]),
          ( generated_project_facts(Source,Facts), memberchk(signature(F,sample,_,Return,_,Failed),Facts),
            member(Call,Facts), Call = node(F,_,call,_,_,Wire,ObservedLabels), observed_type(Wire,Result),
            ( Status == admitted -> ObservedLabels == Labels ; ObservedLabels == [] ),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,Return,Failed,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_provider_update_mismatch(Replacement,Refs,Source),_)) ) )).

check_selected_fixed_alias_programs(Observer,Rules) :-
    Row = row([],[]),
    forall(member(A-Text,[int-"42",bool-"false"]),
        ( Goal = synth(direct(terminal,[int],int,Row),call(terminal,[arg(A,accepted)]),int,Row),
          ( once(derive(Rules,Goal,_)) -> Failed = false, Admitted = true, Status = admitted
          ; Failed = true, Admitted = false, Status = refused ),
          format(string(Source),'fn terminal(x: Int) -> Int~n\tx~nend~n~npub fn forwarded = terminal~n~nfn sample() -> Int~n\tforwarded(~s)~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(signature(D,terminal,_,int,[],false),Facts),
            memberchk(decision(N,forwarded,some(D),true,Admitted,_),Facts),
            member(Call,Facts), Call = node(F,N,call,[C,_],_,_,[]),
            memberchk(selected_fixed_alias(C,D,forwarded),Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,int,Failed,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_fixed_alias_mismatch(A,Source),_)) ) )).

check_selected_scheme_alias_programs(Observer,Rules) :-
    B = rigid(ref(builtin,relay),t),
    forall(member([First,Second],[[int,string],[string,int]]),
        ( alias_program_argument(Rules,B,First,A,X), alias_program_argument(Rules,B,Second,Z,Y),
          format(string(Source),'fn relay<T, effect E>(value: T) -> T~n\tvalue~nend~n~npub fn forwarded = relay~n~nfn sample() -> ~s~n\tlet again = forwarded~n\tagain<~s>(~s)~n\tforwarded<~s>(~s)~nend~n',[Z,A,X,Z,Y]),
          ( observe(Observer,Source,false,Facts), memberchk(scheme_alias_binding(F,K,D),Facts),
            generated_alias_selection(Rules,Facts,F,D,local(K),local(K,again),[again],First),
            generated_alias_selection(Rules,Facts,F,D,public_alias(forwarded),public_alias(forwarded),[forwarded],Second) -> true
          ; throw(error(generated_scheme_alias_mismatch(First,Second,Source),_)) ) )).

check_omitted_scheme_alias_programs(Observer,Rules) :-
    B = rigid(ref(builtin,relay),t), Row = row([],[]),
    forall(( member(T,[int,string]), alias_program_argument(Rules,B,T,Annotation,Literal),
             member(Name,[again,forwarded]), member(Slots,[[],[T],[T,T]]) ),
        ( ( once(derive(Rules,fixed_arity_refusal([T],Slots),_)) -> Failed = true, Status = refused
          ; once(derive(Rules,synth(direct(relay,[T],T,Row),call(relay,[arg(T,accepted)]),T,Row),_)),
            Failed = false, Status = admitted ),
          same_length(Slots,Texts), maplist(=(Literal),Texts), atomics_to_string(Texts,', ',Args),
          format(string(Source),'fn relay<T>(value: T) -> T~n\tvalue~nend~n~npub fn forwarded = relay~n~nfn sample() -> ~s~n\tlet again = forwarded~n\t~w(~s)~nend~n',[Annotation,Name,Args]),
          ( observe(Observer,Source,Failed,Facts), memberchk(signature(F,sample,_,T,[],Failed),Facts),
            Call = node(F,_,call,[_|_],_,_,[]), memberchk(Call,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,T,Failed,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_omitted_scheme_alias_mismatch(Name,Slots,Source),_)) ) )).

check_resolved_type_argument_programs(Observer,Rules) :-
    B = rigid(ref(builtin,relay),t),
    Cases = [written("{x:Int}","{ x : Int }",record([x-int]),"{ x : Bool }",record([x-bool])),
             written("fn()->Int effects[stdio]","fn() -> Int effects [stdio]",
                 fn([],none,int,row([ref(builtin,stdio)],[])),"fn() -> Bool",fn([],none,bool,row([],[])))],
    forall((member(written(Written,Text,T,Other,U),Cases),
            member(A-Actual,[Text-T,Other-U])),
        ( once(derive(Rules,instantiate_all([B],[T],[B,B],[Result,P]),_)),
          Row = row([],[]),
          ( once(derive(Rules,synth(direct(relay,[P],Result,Row),call(relay,[arg(Actual,accepted)]),Result,Row),_)) ->
              Failed = false, Admitted = true
          ; Failed = true, Admitted = false ),
          format(string(Source),'fn relay<T>(value: T) -> T~n\tvalue~nend~n~nfn sample(value: ~s) -> ~s~n\trelay<~s>(value)~nend~n',[A,Text,Written]),
          ( observe(Observer,Source,Failed,Facts), memberchk(decision(N,relay,some(_),true,Admitted,_),Facts),
            memberchk(node(F,N,call,[C,_],_,Observed,[]),Facts),
            memberchk(resolved_type_arguments(C,[Resolved]),Facts), observed_type(Resolved,T),
            ( Admitted == true ->
                observed_type(Observed,Result),
                setup_call_cleanup(trie_new(I),
                    ( index_calls(I,generated,Facts),
                      Call = node(F,N,call,[C,_],_,Observed,[]), memberchk(Call,Facts),
                      check_call(Rules,I,generated,body(F,Result,false,_),Call,admitted) ),
                    trie_destroy(I))
            ; \+ memberchk(instance(C,_,_,_),Facts) ) -> true
          ; throw(error(generated_resolved_type_argument_mismatch(T,Actual,Source),_)) ) )).

alias_program_argument(Rules,B,T,Annotation,Literal) :-
    memberchk(T-Annotation-Literal,[int-"Int"-"7",string-"String"-"\"ok\""]),
    once(derive(Rules,instantiate_all([B],[T],[B,B],[T,T]),_)).

generated_alias_selection(Rules,Facts,F,D,Source,Role,Names,T) :-
    memberchk(selected_scheme_alias(Leaf,D,Source),Facts),
    memberchk(node(F,Leaf,name(Names),[],none,none,[]),Facts),
    once(derive(Rules,target(Role,name(Names),none,none,[]),_)),
    memberchk(node(F,C,apply([_]),[Leaf],none,none,[]),Facts),
    memberchk(instance(C,[T],[bind('$explicit_call_row',[])],T),Facts),
    memberchk(node(F,N,call,[C,V],_,T,[]),Facts),
    memberchk(decision(N,relay,some(D),true,true,[evidence(V,accepted)]),Facts).

check_stdio_programs(Observer,Rules) :-
    forall(member(T-Text,[string-"\"hello\"",int-"7"]),
        ( once(derive(Rules,runtime_signature([stdio,println],Ps,R,[stdio]),_)),
          Row = row([ref(builtin,stdio)],[]),
          ( once(derive(Rules,synth(direct(println,Ps,R,Row),call(println,[arg(T,accepted)]),R,Row),_)) ->
              Rejected = false, Admitted = true, Effects = [stdio]
          ; Rejected = true, Admitted = false, Effects = [] ),
          format(string(Source),'fn sample() -> () effects [stdio]~n\tstdio::println(~s)~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'stdio::println',runtime,true,Admitted,[_]),Facts),
            memberchk(node(_,N,call,_,_,Wire,Effects),Facts), observed_type(Wire,R) -> true
          ; throw(error(generated_stdio_mismatch(T,Source),_)) ) )).

check_time_programs(Observer,Rules) :-
    forall(member(T-Text,[int-"7",bool-"false"]),
        ( once(derive(Rules,runtime_signature([time,deadline_after_ms],Ps,R,[time]),_)),
          Row = row([ref(builtin,time)],[]),
          ( once(derive(Rules,synth(direct(deadline,Ps,R,Row),call(deadline,[arg(T,accepted)]),R,Row),_)) ->
              Rejected = false, Admitted = true, Effects = [time]
          ; Rejected = true, Admitted = false, Effects = [] ),
          format(string(Source),'fn sample() -> Deadline effects [time]~n\ttime::deadline_after_ms(~s)~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'time::deadline_after_ms',runtime,true,Admitted,[_]),Facts),
            memberchk(node(_,N,call,_,_,Wire,Effects),Facts), observed_type(Wire,R) -> true
          ; throw(error(generated_time_mismatch(T,Source),_)) ) )).

check_channel_receive_programs(Observer,Rules) :-
    State = adt(owner(resolved,'State'),'State',[]),
    forall(member(sample(Item,Text,ExpectedItem,ExpectedText,Declarations),
            [sample(int,"Int",int,"Int",""), sample(string,"String",int,"Int",""),
             sample(singleton(State,'Ready'),"State::Ready",State,"State","type State\n\tReady\n\tClosed\nend\n\n")]),
        ( Receiver = adt(owner(resolved,'Receiver'),'Receiver',[Item]),
          Expected = adt(builtin,'Option',[ExpectedItem]),
          once(derive(Rules,recv_signature(from_receiver,Receiver,Receiver,OperandResult),_)),
          ( once(derive(Rules,channel_result_assignment(OperandResult,Expected),_)) ->
              P = Receiver, T = OperandResult, Rejected = false
          ; once(derive(Rules,recv_signature(expected(ExpectedItem),unknown_receiver,P,T),_)),
            Rejected = true ),
          ( once(derive(Rules,recv_admission(P,Receiver,Row),_)) -> Ok = true
          ; Ok = false, Row = [] ),
          format(string(Source),'~sfn receive(input: Receiver<~s>) -> Option<~s> effects [concurrency]~n\tchannel::recv(input)~nend~n',[Declarations,Text,ExpectedText]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'channel::recv',runtime,true,Ok,[evidence(A,accepted)]),Facts),
            memberchk(node(_,N,call,_,Context,Wire,Row),Facts),
            observed_type(Context,Expected), observed_type(Wire,T),
            memberchk(node(_,A,local(_,input),[],Hint,Operand,[]),Facts),
            observed_type(Hint,P), observed_type(Operand,Receiver) -> true
          ; throw(error(generated_channel_receive_mismatch(Item,Source),_)) ) )).

check_channel_send_programs(Observer,Rules) :-
    Sender = adt(owner(resolved,'Sender'),'Sender',[int]),
    once(derive(Rules,send_signature(Sender,Ps,T,[concurrency]),_)),
    forall(member(Value-Text,[int-"1",bool-"false"]),
        ( Effects = row([ref(builtin,concurrency)],[]),
          Goal = synth(direct(send,Ps,T,Effects),call(send,[arg(Sender,accepted),arg(Value,accepted)]),T,Effects),
          ( once(derive(Rules,Goal,_)) -> Rejected = false, Ok = true, Row = [concurrency]
          ; Rejected = true, Ok = false, Row = [] ),
          format(string(Source),'fn send(tx: Sender<Int>) -> Result<(), SendError> effects [concurrency]~n\tchannel::send(tx, ~s)~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'channel::send',runtime,true,Ok,[evidence(_,accepted),evidence(V,accepted)]),Facts),
            memberchk(node(_,N,call,_,_,Wire,Row),Facts), observed_type(Wire,T),
            memberchk(node(_,V,_,[],int,Value,[]),Facts) -> true
          ; throw(error(generated_channel_send_mismatch(Value,Source),_)) ) )).

check_channel_sender_programs(Observer,Rules) :-
    forall((member(Item-Type,[int-"Int",string-"String"]), member(Kind,[close,clone]), member(Extra,[false,true])),
        ( Sender = adt(owner(resolved,'Sender'),'Sender',[Item]),
          once(derive(Rules,sender_signature(Kind,Sender,Ps,T,[concurrency]),_)),
          Row = row([ref(builtin,concurrency)],[]), A = arg(Sender,accepted),
          ( Extra == true -> Args = [A,arg(int,extra)], Tail = ", 0" ; Args = [A], Tail = "" ),
          ( once(derive(Rules,synth(direct(Kind,Ps,T,Row),call(Kind,Args),T,Row),_)) ->
              Ok = true, Status = admitted, Effects = [concurrency]
          ; Ok = false, Status = refused, Effects = [] ),
          ( Kind == close -> Return = "()" ; format(string(Return),'Sender<~s>',[Type]) ),
          atomic_list_concat([channel,Kind],'::',Symbol),
          format(string(Source),'fn use_endpoint(tx: Sender<~s>) -> ~s effects [concurrency]~n\t~a(tx~s)~nend~n',[Type,Return,Symbol,Tail]),
          % The arity flag precedes Core's diagnostic for the extra operand.
          ( observe(Observer,Source,false,Facts), memberchk(decision(N,Symbol,runtime,Ok,Ok,_),Facts),
            Call = node(F,N,call,_,_,Wire,Effects), memberchk(Call,Facts), observed_type(Wire,T),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,T,_,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_channel_sender_mismatch(Kind,Item,Extra,Source),_)) ) )).

check_channel_select_many_programs(Observer,Rules) :-
    forall((member(Item-Type,[int-"Int",string-"String"]),
            member(Kind-Extra-Tail,[select_many_priority-[]-"",
                select_many_timeout-[arg(int,accepted)]-", 0",
                select_many_timeout-[arg(bool,accepted)]-", false"])),
        ( Receivers = adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[Item])]),
          once(derive(Rules,select_many_signature(Kind,Receivers,Ps,T,[concurrency]),_)),
          Row = row([ref(builtin,concurrency)],[]), Args = [arg(Receivers,accepted)|Extra],
          ( once(derive(Rules,synth(direct(Kind,Ps,T,Row),call(Kind,Args),T,Row),_)) ->
              Rejected = false, Ok = true, Status = admitted
          ; Rejected = true, Ok = false, Status = refused ),
          format(string(Source),'fn choose(list: List<Receiver<~s>>) -> Option<{ index : Int, value : ~s }> effects [concurrency]~n\tchannel::~w(list~s)~nend~n',[Type,Type,Kind,Tail]),
          atomic_list_concat([channel,Kind],'::',Symbol),
          ( observe(Observer,Source,Rejected,Facts), memberchk(decision(N,Symbol,runtime,true,Ok,_),Facts),
            Call = node(F,N,call,_,_,Wire,_), memberchk(Call,Facts), observed_type(Wire,T),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  check_call(Rules,I,generated,body(F,T,Rejected,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_channel_select_many_mismatch(Item,Kind,Source),_)) ) )).

check_channel_select_pair_programs(Observer,Rules) :-
    forall((member(Item-Type,[int-"Int",string-"String"]),
            member(Extra-Tail,[arg(int,accepted)-", 0",arg(bool,accepted)-", false"])),
        ( Receiver = adt(owner(resolved,'Receiver'),'Receiver',[Item]),
          once(derive(Rules,select_pair_signature(select_timeout,Receiver,Ps,T,[concurrency]),_)),
          Row = row([ref(builtin,concurrency)],[]),
          Args = [arg(Receiver,accepted),arg(Receiver,accepted),Extra],
          ( once(derive(Rules,synth(direct(select_timeout,Ps,T,Row),call(select_timeout,Args),T,Row),_)) ->
              Rejected = false, Ok = true, Status = admitted
          ; Rejected = true, Ok = false, Status = refused ),
          format(string(Source),'fn choose(left: Receiver<~s>, right: Receiver<~s>) -> Option<{ index : Int, value : ~s }> effects [concurrency]~n\tchannel::select_timeout(left, right~s)~nend~n',[Type,Type,Type,Tail]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'channel::select_timeout',runtime,true,Ok,_),Facts),
            Call = node(F,N,call,_,_,Wire,_), memberchk(Call,Facts), observed_type(Wire,T),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  check_call(Rules,I,generated,body(F,T,Rejected,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_channel_select_pair_mismatch(Item,Extra,Source),_)) ) )).

check_channel_bounded_programs(Observer,Rules) :-
    forall((member(Item-Written,[int-"Int",record([item-int])-"{item:Int}"]),
            member(Cap-Text,[int-"1",bool-"false"])),
        ( once(derive(Rules,bounded_signature(Item,Ps,T,[concurrency]),_)),
          Row = row([ref(builtin,concurrency)],[]),
          ( once(derive(Rules,synth(direct(bounded,Ps,T,Row),call(bounded,[arg(Cap,accepted)]),T,Row),_)) ->
            Rejected = false, Ok = true, Effects = [concurrency]
          ; Rejected = true, Ok = false, Effects = [] ),
          format(string(Source),'fn make() -> () effects [concurrency]~n\tlet pair = channel::bounded<~s>(~s)~n\t()~nend~n',[Written,Text]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(decision(N,'channel::bounded',runtime,true,Ok,_),Facts),
            memberchk(node(F,N,call,[C,_],none,Wire,Effects),Facts), observed_type(Wire,T),
            memberchk(resolved_type_arguments(C,[Resolved]),Facts), observed_type(Resolved,Item),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  Call = node(F,N,call,[C,_],none,Wire,Effects), memberchk(Call,Facts),
                  ( Ok == true -> Status = admitted ; Status = refused ),
                  check_call(Rules,I,generated,body(F,unit,Rejected,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_channel_bounded_mismatch(Cap,Source),_)) ) )).

check_task_join_programs(Observer,Rules) :-
    forall((member(Item-Type,[int-"Int",string-"String"]), member(Extra,[false,true])),
        ( Task = adt(owner(resolved,'Task'),'Task',[Item]),
          once(derive(Rules,task_join_signature(Task,Ps,T,[concurrency]),_)),
          Row = row([ref(builtin,concurrency)],[]), A = arg(Task,accepted),
          ( Extra == true -> Args = [A,arg(int,extra)], Tail = ", 0" ; Args = [A], Tail = "" ),
          ( once(derive(Rules,synth(direct(join,Ps,T,Row),call(join,Args),T,Row),_)) ->
              Ok = true, Status = admitted, Effects = [concurrency]
          ; Ok = false, Status = refused, Effects = [] ),
          format(string(Source),'fn wait(work: Task<~s>) -> Result<~s, JoinError> effects [concurrency]~n\ttask::join(work~s)~nend~n',[Type,Type,Tail]),
          % The source observation ends before Core's arity diagnostic.
          % Here the call decision, not the body diagnostic flag, is compared.
          ( observe(Observer,Source,false,Facts), memberchk(decision(N,'task::join',runtime,Ok,Ok,_),Facts),
            Call = node(F,N,call,_,_,Wire,Effects), memberchk(Call,Facts), observed_type(Wire,T),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,T,_,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_task_join_mismatch(Item,Extra,Source),_)) ) )).

check_task_cancellation_programs(Observer,Rules) :-
    forall((member(Item-Type,[int-"Int",string-"String"]), member(Extra,[false,true])),
        ( Task = adt(owner(resolved,'Task'),'Task',[Item]),
          once(derive(Rules,task_cancel_signature(Task,Ps,unit,[concurrency]),_)),
          ( Extra == true -> Args = [arg(Task,accepted),arg(int,extra)], Tail = ", 0"
          ; Args = [arg(Task,accepted)], Tail = "" ),
          format(string(Source),'fn cancel(work: Task<~s>) -> () effects [concurrency]~n\ttask::cancel(work~s)~nend~n',[Type,Tail]),
          % Extra arguments are refused before the later core arity diagnostic.
          check_generated_task_call(Observer,Rules,'task::cancel',Source,Ps,unit,[concurrency],Args,false) )),
    Error = adt(owner(resolved,'JoinError'),'JoinError',[]),
    once(derive(Rules,runtime_signature([task,join_error_is_cancelled],Ps,bool,[]),_)),
    Token = adt(owner(resolved,'CancelToken'),'CancelToken',[]),
    forall(member(Args-Text-Rejected,
                  [[arg(Error,accepted)]-"error"-false,
                   [arg(Token,accepted)]-"token"-true,
                   [arg(Error,accepted),arg(int,extra)]-"error, 0"-false]),
        ( format(string(Source),'pub fn classified(error: JoinError, token: CancelToken) -> Bool~n\ttask::join_error_is_cancelled(~s)~nend~n',[Text]),
          check_generated_task_call(Observer,Rules,'task::join_error_is_cancelled',Source,Ps,bool,[],Args,Rejected) )).

check_task_creation_programs(Observer,Rules) :-
    forall((member(Eff,[db,concurrency]), member(Actual-Text-Rejected,[string-"\"ok\""-false,bool-"false"-true]),
            member(Application,[omitted,written])),
        ( Job = fn([string],none,string,row([ref(builtin,Eff)],[])),
          ( Application == omitted -> TypeText = "", Goal = task_creation_signature(spawn_with,Job,Ps,T)
          ; TypeText = "<String, String>", Goal = task_explicit_signature(spawn_with,[string,string],Job,Ps,T) ),
          once(derive(Rules,Goal,_)),
          sort([Eff,concurrency],Effects), atomic_list_concat(Effects,', ',EffectText),
          format(string(Source),'fn job(value: String) -> String effects [~w]~n\tvalue~nend~n~nfn sample() -> Task<String> effects [~w]~n\ttask::spawn_with~s(job, ~s)~nend~n',[Eff,EffectText,TypeText,Text]),
          check_generated_task_call(Observer,Rules,'task::spawn_with',Source,Ps,T,Effects,[arg(Job,accepted),arg(Actual,accepted)],Rejected) )),
    forall(member(Item-Type-Text,[int-"Int"-"1",string-"String"-"\"ok\""]),
        ( Job = fn([],none,Item,row([],[])),
          once(derive(Rules,task_creation_signature(spawn,Job,Ps,T),_)),
          format(string(Source),'fn job() -> ~s~n\t~s~nend~n~nfn sample() -> Task<~s> effects [concurrency]~n\ttask::spawn(job)~nend~n',[Type,Text,Type]),
          check_generated_task_call(Observer,Rules,'task::spawn',Source,Ps,T,[concurrency],[arg(Job,accepted)],false) )).

check_generated_task_call(Observer,Rules,Name,Source,Ps,T,Effects,Args,Rejected) :-
    findall(ref(builtin,L),member(L,Effects),Refs), Row = row(Refs,[]),
    ( once(derive(Rules,synth(direct(Name,Ps,T,Row),call(Name,Args),T,Row),_)) -> Status = admitted
    ; Status = refused ),
    ( observe(Observer,Source,Rejected,Facts), memberchk(decision(N,Name,runtime,_,_,_),Facts),
      Call = node(F,N,call,_,_,_,_), memberchk(Call,Facts),
      setup_call_cleanup(trie_new(I),
          ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,T,Rejected,_),Call,Status) ),
          trie_destroy(I)) -> true
    ; throw(error(generated_task_call_mismatch(Name,Args,Source),_)) ).

% Query inputs vary independently of the scalar result. The standard
% prelude body also exercises an actual source-selected (not fallback) call.
check_projected_constructor_programs(Observer,Rules) :-
    forall(member(Value,[1,2]),
        ( State = adt(owner(resolved,'State'),'State',[]),
          Input = singleton(State,'Ready'), Hint = adt(builtin,'Option',[State]),
          Result = singleton(Hint,'Some'),
          outcome(Rules,projected_some(Hint,Input,Result),accepted),
          Narrow = singleton(adt(builtin,'Option',[Input]),'Some'),
          outcome(Rules,projected_some(Hint,Input,Narrow),rejected),
          format(string(Source),'type State~n\tReady(Int)~n\tClosed~nend~n~ntype Middle~n\tWrap(Option<State>)~nend~n~nfn sample() -> Middle~n\tlet x = Wrap(Some(Ready(~d)))~n\tx~nend~n',[Value]),
          ( observe(Observer,Source,false,Facts),
            memberchk(selected_constructor(N,builtin,'Option','Some'),Facts),
            memberchk(projected_constructor(N,true),Facts),
            memberchk(node(_,N,call,_,Expected,Actual,[]),Facts),
            observed_type(Expected,Hint), observed_type(Actual,Result) -> true
          ; throw(error(generated_projected_constructor_mismatch(Value,Source),_)) ) )).

check_selected_query_programs(Rules) :-
    forall(member(T,[int,string]),
        ( V = adt(builtin,'Vec',[T]),
          outcome(Rules,unary_query_call(vec_len,V,[1],true,int),accepted),
          outcome(Rules,unary_query_call(vec_len,V,[1,2],false,int),accepted),
          outcome(Rules,unary_query_call(vec_len,V,[1,2],true,int),rejected) )),
    process_create('target/debug/veln-repo-typing-oracle',
        ['--project-facts','crates/veln-stdlib/veln','prelude.veln'],
        [stdout(pipe(Out)),process(Pid)]),
    setup_call_cleanup(true,
        ( read_header(Out), read_fact(Out,source(Path,0)), read_body(Out,Facts) ),
        (close(Out),process_wait(Pid,exit(0)))),
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,Path,Facts),
          memberchk(signature(F,vec_is_empty,_,bool,[],false),Facts),
          memberchk(signature(D,vec_len,_,int,[],false),Facts),
          memberchk(declaration_owner(D,std,'std::prelude'),Facts),
          once((member(node(F,N,call,Children,Expected,Actual,Effects),Facts),
                memberchk(decision(N,vec_len,some(D),true,true,_),Facts))),
          check_call(Rules,I,Path,body(F,bool,false,_),
              node(F,N,call,Children,Expected,Actual,Effects),admitted) ),
        trie_destroy(I)).

check_nominal_invocation_programs(Observer,Rules) :-
    forall(member(T-Text,[int-"7",bool-"false"]),
        ( Row = row([ref(nominal,'Request')],[]),
          Goal = synth(direct(provide,[int],int,Row),call(provide,[arg(T,accepted)]),int,Row),
          ( once(derive(Rules,Goal,_)) -> Rejected = false, Admitted = true, Labels = ['Request']
          ; Rejected = true, Admitted = false, Labels = [] ),
          format(string(Source),'effect Request~n\tvalue(x: Int) -> Int~nend~n~nfn provide(x: Int) -> Int effects [Request]~n\tx~nend~n~nfn sample() -> Int effects [Request]~n\tprovide(~s)~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts), memberchk(signature(F,sample,[],int,_,Rejected),Facts),
            memberchk(decision(N,provide,some(D),true,Admitted,[_]),Facts),
            memberchk(declared_nominal_row(D,[],['Request']),Facts),
            Call = node(F,N,call,_,_,int,Labels), memberchk(Call,Facts),
            ( Admitted == true -> Status = admitted ; Status = refused ),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_call(Rules,I,generated,body(F,int,Rejected,_),Call,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_nominal_invocation_mismatch(T,Source),_)) ) )).

check_committed_nominal_call_programs(Observer,Rules) :-
    forall(member(Operand,["provide()", "keep(provide())"]),
        ( Row = row([ref(nominal,'Request')],[]),
          once(derive(Rules,synth(direct(provide,[],int,Row),call(provide,[]),int,Row),_)),
          format(string(Source),'effect Request~n\tvalue() -> Int~nend~n~nfn provide() -> Int effects [Request]~n\t7~nend~n~nfn keep(x: Int) -> Int~n\tx~nend~n~nfn sample() -> Int effects [Request]~n\tkeep(~s)~nend~n',[Operand]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],int,_,false),Facts),
            memberchk(decision(N,provide,some(D),true,true,[]),Facts),
            memberchk(declared_nominal_row(D,[],['Request']),Facts),
            Call = node(F,N,call,_,_,int,['Request']), memberchk(Call,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), forall(member(Node,Facts),extend_effect_scope(I,Node)),
                  check_call(Rules,I,generated,body(F,int,false,_),Call,admitted) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_committed_nominal_call_mismatch(Operand,Source),_)) ) )).

check_handled_invocation_programs(Observer,Rules) :-
    forall(member(Mask-Handler,[[yes,no]-ask,[no,yes]-other]),
        ( once(derive(Rules,residual([yes,yes],Mask,Residual),_)),
          ( Residual == [no,yes] -> Kept = 'Other' ; Residual == [yes,no], Kept = 'Ask' ),
          format(string(Source),'effect Ask~n\tvalue() -> Int~nend~n~neffect Other~n\tvalue() -> Int~nend~n~nhandler ask() for Ask~n\tvalue() => 1~nend~n~nhandler other() for Other~n\tvalue() => 2~nend~n~nfn provide() -> Int effects [Ask, Other]~n\t7~nend~n~nfn sample() -> Int effects [~w]~n\thandle~n\t\tlet retained: Int = provide()~n\t\tretained~n\twith~n\t\t~w()~n\tend~nend~n',[Kept,Handler]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],int,[Kept],false),Facts),
            memberchk(decision(N,provide,some(D),true,true,[]),Facts),
            memberchk(declared_nominal_row(D,[],['Ask','Other']),Facts),
            Call = node(F,N,call,_,_,int,[Kept]), memberchk(Call,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), forall(member(Node,Facts),extend_effect_scope(I,Node)),
                  check_call(Rules,I,generated,body(F,int,false,_),Call,admitted) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handled_invocation_mismatch(Mask,Source),_)) ) )).

extend_effect_scope(I,Node) :-
    ( Node = node(_,_,_,_,_,_,_) -> mark_handler_body_scope(I,Node), mark_effect_children(I,Node)
    ; true ).

% Qualifiers are resolved before typing. Vary the prefix length but keep
% the declaration leaf fixed, then mutate the leaf or add a value type.
check_import_target_paths(Rules) :-
    forall(between(1,3,N),
        ( length(Prefix,N), maplist(=(qualifier),Prefix),
          append(Prefix,[selected],Path), append(Prefix,[unrelated],Wrong),
          once(derive(Rules,target(imported(selected),name(Path),none,none,[]),_)),
          outcome(Rules,target(imported(selected),name(Wrong),none,none,[]),rejected),
          outcome(Rules,target(imported(selected),name(Path),none,int,[]),rejected) )).

% Exhaust the scalar arithmetic/ordering matrix in the relation, then
% compare a bounded set of distinguishing programs with the compiler.
check_operator_programs(Observer,Rules) :-
    forall((member(A,[int,float,bool,string]), member(B,[int,float,bool,string]),
            member(Hint,[ordinary,float])),
        ( findall(T,derive(Rules,operator(binary('Add'),[A,B],Hint,T),_),Arithmetic),
          findall(T,derive(Rules,operator(binary('Less'),[A,B],Hint,T),_),Ordering),
          ( A == B, memberchk(A,[int,float]) ->
              Ordering == [bool], Arithmetic == [A]
          ; Arithmetic == [], Ordering == [] ) )),
    forall(operator_probe(Op,Types,Hint,Operands,TextType),
        ( findall(T,derive(Rules,operator(Op,Types,Hint,T),_),Results),
          ( Results = [Result] ->
              Status = synthesized,
              ( Hint == float, Result == int -> Failed = true ; Failed = false )
          ; Results == [], Status = refused, Failed = true ),
          format(string(Source),'fn sample() -> ~s~n\t~s~nend~n',[TextType,Operands]),
          ( observe(Observer,Source,Failed,Facts), memberchk(root(F,expr,N),Facts),
            Call = node(F,N,Op,_,_,Actual,_), memberchk(Call,Facts),
            ( Status == synthesized -> Actual == Result ; true ),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_operator(Rules,I,generated,Call,Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_operator_mismatch(Op,Types,Hint,Source),_)) ) )),
    check_numeric_operand_contexts(Observer,Rules),
    check_fixed_numeric_peers(Observer,Rules).

check_numeric_operand_contexts(Observer,Rules) :-
    forall((member(Op-Infix-R,[binary('Add')-"+"-"Float",binary('Less')-"<"-"Bool"]),
            member(Peer,["1.0","-1.0"]), member(Side,[left,right]),
            member(T-Arg,[int-"1",float-"1.0"])),
        ( ( derive(Rules,numeric_operand_refusal(Op,float,T,float),_) -> Failed = true, Status = refused
          ; Failed = false, Status = synthesized ),
          format(string(Call),'id(~s)',[Arg]),
          ( Side == left -> A = Call, B = Peer ; A = Peer, B = Call ),
          format(string(Source),'fn id<T>(x: T) -> T~n\tx~nend~n~nfn sample() -> ~s~n\t~s ~s ~s~nend~n',[R,A,Infix,B]),
          ( observe(Observer,Source,Failed,Facts), memberchk(signature(F,sample,_,_,_,Failed),Facts),
            memberchk(root(F,expr,N),Facts),
            Node = node(F,N,Op,_,_,_,_), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_operator(Rules,I,generated,Node,Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_numeric_operand_context_mismatch(Source,Status),_)) ) )).

check_fixed_numeric_peers(Observer,Rules) :-
    forall(member(Argument-Peer-Status-Failed,["integer()"-"fixed(1.0)"-refused-true,
            "integer()"-"fixed()"-refused-true,
            "1"-"begin\n\t\t1.0 + -fixed(1.0)\n\tend"-refused-true,
            "1.0"-"begin\n\t\t1.0 + -fixed(1.0)\n\tend"-synthesized-false]),
        ( format(string(Source),'fn id<T>(x: T) -> T~n\tx~nend~n~nfn fixed(x: Float) -> Float~n\tx~nend~n~nfn integer() -> Int~n\t1~nend~n~nfn sample() -> Bool~n\tid(~s) < ~s~nend~n',[Argument,Peer]),
          ( observe(Observer,Source,Failed,Facts), memberchk(signature(F,sample,_,_,_,Failed),Facts),
            memberchk(root(F,expr,N),Facts),
            Node = node(F,N,binary('Less'),_,_,_,_), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_operator(Rules,I,generated,Node,Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_fixed_numeric_peer_mismatch(Source,Status),_)) ) )).

operator_probe(binary('Add'),[int,int],float,"42 + 1","Float").
operator_probe(binary('Add'),[int,float],float,"42 + 1.0","Float").
operator_probe(binary('Divide'),[int,int],ordinary,"7 / 2","Int").
operator_probe(binary('Divide'),[float,float],float,"7.0 / 2.0","Float").
operator_probe(binary('Divide'),[float,float],float,"7.0 / 0.0","Float").
operator_probe(binary('Add'),[int,bool],ordinary,"42 + true","Int").
operator_probe(binary('Less'),[float,int],ordinary,"1.0 < 42","Bool").
operator_probe(binary('Remainder'),[int,float],ordinary,"42 % 1.0","Int").
operator_probe(binary('And'),[bool,bool],ordinary,"true and false","Bool").
operator_probe(prefix('BitwiseNot'),[float],ordinary,"~1.0","Int").
operator_probe(prefix('Negate'),[int],float,"-42","Float").

check_literal_operators(Observer,Rules) :-
    forall(member(Op,['ShiftLeft','ShiftRight','ShiftRightLogical']),
        ( findall(N,derive(Rules,literal_operator_operand(Op,N),_),Generated),
          numlist(0,63,Expected), Generated == Expected )),
    forall(literal_operator_probe(Op,Token,N,Infix),
        ( ( once(derive(Rules,literal_operator_operand(Op,N),_)) ->
              Failed = false, Status = synthesized
          ; Failed = true, Status = refused ),
          format(string(Source),'fn sample() -> Int~n\t2 ~s ~s~nend~n',[Infix,Token]),
          ( observe(Observer,Source,Failed,Facts), memberchk(root(F,expr,Nid),Facts),
            memberchk(node(F,Nid,binary(Op),Cs,E,A,Labels),Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  check_operator(Rules,I,generated,node(F,Nid,binary(Op),Cs,E,A,Labels),Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_literal_operand_mismatch(Op,Token,N),_)) ) )).

literal_operator_probe(Op,Token,N,Infix) :-
    member(Op-Infix,['ShiftLeft'-"<<",'ShiftRight'-">>",'ShiftRightLogical'-">>>"]),
    member(Token-N,["-1"-(-1),"0b0"-0,"0x3f"-63,"64"-64]).

% The fixture expression supplies the value judgement. The compiler sees the
% same source tokens, and the certificate must reconstruct the same agreement.
check_constant_divisors(Observer,Rules) :-
    forall((member(Op-Infix,['Divide'-"/",'Remainder'-"%"]), divisor_probe(Text,Expr,Extra)),
        ( ( once(derive(Rules,divisor_admission(Op,Expr),_)) -> Gate = admitted
          ; once(derive(Rules,divisor_refusal(Op,Expr),_)), Gate = refused ),
          ( Gate == refused -> Status = refused ; Status = synthesized ),
          ( Gate == refused -> Failed = true ; Extra = [_|_] -> Failed = true ; Failed = false ),
          format(string(Source), 'fn zero() -> Int~n	0~nend~n~nfn sample(x: Int) -> Int~n	let divisor = 1 - 1~n	x ~s ~s~nend~n',
                 [Infix,Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(signature(F,sample,_,int,_,Failed),Facts),
            memberchk(root(F,expr,N),Facts), Node = node(F,N,binary(Op),[_,R],_,_,_), memberchk(Node,Facts),
            check_generated_divisor(Rules,Facts,F,Op,R,Gate,Extra,Node,Failed,Status) -> true
          ; throw(error(generated_divisor_mismatch(Op,Text,Gate,Status),_)) ) )).

divisor_probe("0x0",integer(0),[]).
divisor_probe("(1 - 1)",binary('Subtract',integer(1),integer(1)),[]).
divisor_probe("-1",prefix('Negate',integer(1)),[]).
divisor_probe("(2 - 1)",binary('Subtract',integer(2),integer(1)),[]).
divisor_probe("(~0 >>> 63)",binary('ShiftRightLogical',prefix('BitwiseNot',integer(0)),integer(63)),[]).
divisor_probe("(4611686018427387904 * 4)",binary('Multiply',integer(4611686018427387904),integer(4)),[]).
divisor_probe("divisor",dynamic,[]).
divisor_probe("zero()",dynamic,[]).
divisor_probe("(1 << 63 + 1)",binary('ShiftLeft',integer(1),binary('Add',integer(63),integer(1))),[]).
divisor_probe("(1 / (1 - 1))",binary('Divide',integer(1),binary('Subtract',integer(1),integer(1))),['Divide']).

check_generated_divisor(Rules,Facts,F,Op,R,Gate,Extra,Node,Failed,Status) :-
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,generated,Facts),
          check_indexed_divisor(Rules,I,Facts,F,Op,R,Gate,Extra,Node,Failed,Status) ),
        trie_destroy(I)).

check_indexed_divisor(Rules,I,Facts,F,Op,R,Gate,Extra,Node,Failed,Status) :-
    check_divisor_observations(Rules,I,generated,Facts),
    divisor_site(Rules,I,generated,F,Op,R,ActualGate), ActualGate == Gate,
    findall(At-E,(member(refused_divisor(At,E),Facts), At \== R,
                  trie_lookup(I,divisor_parent(At),parent(F,E,_))),OtherSites),
    pairs_values(OtherSites,Extra),
    forall(member(At-E,OtherSites),
        ( Nested = node(F,_,binary(E),[_,At],_,_,_), memberchk(Nested,Facts),
          check_operator(Rules,I,generated,Nested,Failed,refused) )),
    check_operator(Rules,I,generated,Node,Failed,Status).

% Only a well-typed competing result at the selected field blocks the outer
% diagnostic. A conflict at the input of an ill-typed operator is not a
% conflict at its result; an inner value refusal is not an ill-typed result.
check_divisor_field_evidence(Observer,Rules) :-
    forall(divisor_field_probe(Competing,Gate,Inner),
        ( format(string(Source), 'fn sample(flag: Bool, x: Int) -> Int~n	let record = if flag~n		{ value: x }~n	else~n		{ value: ~s }~n	end~n	record.value / (1 - 1)~nend~n',
                 [Competing]),
          ( observe(Observer,Source,true,Facts), memberchk(root(F,expr,N),Facts),
            Node = node(F,N,binary('Divide'),[_,R],_,_,_), memberchk(Node,Facts),
            check_generated_divisor(Rules,Facts,F,'Divide',R,Gate,Inner,Node,true,Gate),
            check_edited_field_divisor(Rules,Facts,Node,R,Gate) -> true
          ; throw(error(generated_divisor_field_mismatch(Competing,Gate,Inner),_)) ) )).

divisor_field_probe("1.0 + 1",refused,[]).
divisor_field_probe("if flag\n\t\t\tx\n\t\telse\n\t\t\tfalse\n\t\tend + 1",refused,[]).
divisor_field_probe("if flag\n\t\t\tx\n\t\telse\n\t\t\tfalse\n\t\tend",blocked,[]).
divisor_field_probe("x / 0 == 1",blocked,['Divide']).

check_edited_field_divisor(Rules,Facts,Node,Right,Gate) :-
    ( Gate == refused ->
        selectchk(refused_divisor(Right,'Divide'),Facts,Edited), Error = missing_divisor_refusal('Divide')
    ; Edited = [refused_divisor(Right,'Divide')|Facts], Error = divisor_operand_evidence('Divide',conflict,known(int),'Divide') ),
    check_edited_divisor(Rules,Edited,Node,Right,Error).

check_selected_field_divisor_source(Rules) :-
    Root = 'examples/specification/check/integer-zero-divisor-branch-evidence',
    findall(Site-Status,selected_field_divisor(Site,Status),Expected),
    check_required_divisor_source(Rules,Root,Expected).

selected_field_divisor(site(ill_typed_alternate,root,'Divide'),refused).
selected_field_divisor(site(selected_conflict_as_operator_input,root,'Divide'),refused).
selected_field_divisor(site(selected_conflict,root,'Divide'),blocked).
selected_field_divisor(site(refused_but_typed,nested,'Divide'),refused).
selected_field_divisor(site(refused_but_typed,root,'Remainder'),blocked).
selected_field_divisor(site(recovery_only,root,'Divide'),blocked).
selected_field_divisor(site(unrelated_conflict,root,'Divide'),refused).

check_aggregate_divisor_sources(Rules) :-
    forall(member(Family,[contextual_evidence,constructor_match]),
        ( aggregate_divisor_source(Family,Root),
          findall(Site-Status,aggregate_divisor_site(Family,Site,Status),Expected),
          check_required_divisor_source(Rules,Root,Expected) )).

aggregate_divisor_source(contextual_evidence,'examples/specification/check/integer-zero-divisor-contextual-evidence').
aggregate_divisor_source(constructor_match,'examples/specification/check/integer-zero-divisor-constructor-match').

aggregate_divisor_probe(contextual_evidence,branch,zero,refused,none).
aggregate_divisor_probe(contextual_evidence,branch,nonzero,checked,none).
aggregate_divisor_probe(contextual_evidence,branch,mismatch,blocked,none).
aggregate_divisor_probe(contextual_evidence,members,zero,refused,none).
aggregate_divisor_probe(contextual_evidence,members,nonzero,checked,none).
aggregate_divisor_probe(contextual_evidence,members,mismatch,blocked,none).
aggregate_divisor_probe(contextual_evidence,handled,zero,blocked,refused).
aggregate_divisor_probe(contextual_evidence,handled,nonzero,blocked,synthesized).
aggregate_divisor_probe(contextual_evidence,handled,ill_typed,refused,ill_typed).
aggregate_divisor_probe(constructor_match,some,zero,refused,refused).
aggregate_divisor_probe(constructor_match,some,nonzero,refused,synthesized).
aggregate_divisor_probe(constructor_match,some,ill_typed,blocked,ill_typed).

aggregate_divisor_site(Family,site(Name,Role,Op),Status) :-
    member(Op-Spelling,['Divide'-divide,'Remainder'-remainder]),
    aggregate_divisor_probe(Family,Prefix,Control,Outer,Inner),
    atomic_list_concat([Prefix,Spelling,Control],'_',Name),
    ( Role = root, Status = Outer
    ; Inner \== none, Role = nested, Status = Inner ).

% Require every divisor on the actual checker source. Expected sites refer
% to source functions and roles, not to the observations a mutation removes.
check_required_divisor_source(Rules,Root,Expected) :-
    directory_file_path(Root,'main.veln',Path),
    process_create('target/debug/veln-repo-typing-oracle',['--project-facts',Root,'main.veln'],
                   [stdout(pipe(Out)),process(Pid)]),
    setup_call_cleanup(true,
        ( read_header(Out), read_fact(Out,source('main.veln',0)), read_body(Out,Facts) ),
        ( close(Out), process_wait(Pid,exit(0)) )),
    require_divisor_sites(Rules,Path,Facts,Expected),
    forall((member(Site-Status,Expected), divisor_site_mutation(Status,Mutation)),
        check_required_divisor_mutation(Rules,Path,Facts,Expected,Site,Status,Mutation)).

divisor_source_node(Facts,Site,Node,Failed) :-
    Node = node(F,N,binary(Op),[_,_],_,_,_), member(Node,Facts),
    memberchk(Op,['Divide','Remainder']), memberchk(signature(F,Name,_,_,_,Failed),Facts),
    ( memberchk(root(F,expr,N),Facts) -> Role = root ; Role = nested ),
    Site = site(Name,Role,Op).

require_divisor_sites(Rules,Path,Facts,Expected) :-
    findall(S-(Node-Failed),divisor_source_node(Facts,S,Node,Failed),Seen),
    keysort(Expected,SortedExpected), keysort(Seen,SortedSeen),
    pairs_keys(SortedExpected,ExpectedSites), pairs_keys(SortedSeen,SeenSites),
    ( SeenSites == ExpectedSites -> true
    ; throw(error(required_divisor_sites(Path,ExpectedSites,SeenSites),
                  'Match the required operator sites to the checker source so none can escape comparison')) ),
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,Path,Facts),
          maplist(require_divisor_status(Rules,I,Path),SortedExpected,SortedSeen),
          check_divisor_observations(Rules,I,Path,Facts) ),
        trie_destroy(I)).

require_divisor_status(Rules,I,Path,Site-Expected,Site-(Node-Failed)) :-
    Node = node(_,_,_,[_,Right],_,_,_),
    required_divisor_status(Rules,I,Path,Expected,Node,Failed,Status),
    ( Status == Expected -> true
    ; throw(error(invalid_certificate(Path,Right,required_divisor_status(Site,Expected,Status)),
                  'Check the source tokens and operand evidence; this site must not lose its typing comparison')) ).

% The bad operand control uses a Boolean right operand rather than an integer
% token. It needs independent exclusion evidence, not a generic unsupported
% operator result. Check both that operand type and absence of a refusal.
required_divisor_status(Rules,I,Path,ill_typed,node(F,_,binary(Op),[Left,Right],_,_,_),_,Status) :- !,
    divisor_site(Rules,I,Path,F,Op,Right,Gate),
    divisor_operand_evidence(Rules,I,Path,F,Left,Right,Evidence),
    ( Gate == admitted, Evidence = blocked(_,known(bool)) -> Status = ill_typed
    ; Status = operand(Gate,Evidence) ).
required_divisor_status(Rules,I,Path,Expected,Node,Failed,Status) :-
    check_operator(Rules,I,Path,Node,Failed,Actual),
    ( Actual == synthesized, memberchk(Expected,[checked,synthesized]) ->
        Node = node(F,_,_,[Left,Right],_,_,_),
        divisor_operand_evidence(Rules,I,Path,F,Left,Right,Evidence),
        ( Evidence \== int_operands -> Status = Evidence
        ; Expected == checked, Failed == false -> Status = checked
        ; Status = synthesized )
    ; Status = Actual ).

check_required_divisor_mutation(Rules,Path,Facts,Expected,Site,Status,Mutation) :-
    ( mutate_required_divisor(Facts,Site,Status,Mutation,Edited,Right,Detail) -> true
    ; throw(error(missing_divisor_mutation_input(Path,Site,Mutation),
                  'Check the expected observations before mutating this checker site')) ),
    catch((require_divisor_sites(Rules,Path,Edited,Expected),
           throw(error(accepted_divisor_mutation(Path,Right,Mutation),
                       'Require the designated divisor comparison even when observations are missing'))),
          error(invalid_certificate(Path,Right,Detail),_),true).

divisor_site_mutation(refused,missing_refusal).
divisor_site_mutation(refused,missing_refusal_and_token).
divisor_site_mutation(refused,forged_block).
divisor_site_mutation(Status,forged_refusal) :-
    memberchk(Status,[blocked,checked,synthesized,ill_typed]).

mutate_required_divisor(Facts,Site,Status,Mutation,Edited,Right,Detail) :-
    Site = site(_,_,Op),
    once(divisor_source_node(Facts,Site,node(F,_,_,[Left,Right],_,_,_),_)),
    ( Mutation == forged_refusal ->
        Edited = [refused_divisor(Right,Op)|Facts],
        forged_refusal_detail(Status,Op,Detail)
    ; selectchk(refused_divisor(Right,Op),Facts,Missing),
      ( Mutation == missing_refusal -> Edited = Missing, Detail = missing_divisor_refusal(Op)
      ; Mutation == missing_refusal_and_token ->
          selectchk(operator_integer_token(Right,0),Missing,Edited),
          Detail = required_divisor_status(Site,refused,unsupported)
      ; Mutation == forged_block,
        % Retain the right operand but forge non-Int left evidence.
        selectchk(node(F,Left,_,_,Hint,Actual,Effects),Missing,
                  node(F,Left,bool,[],Hint,Actual,Effects),Edited),
        Detail = required_divisor_status(Site,refused,blocked) ) ).

forged_refusal_detail(blocked,Op,divisor_operand_evidence(Op,_,known(int),Op)).
forged_refusal_detail(checked,Op,divisor_refusal(Op,value(1),some(Op))).
forged_refusal_detail(synthesized,Op,divisor_refusal(Op,value(1),some(Op))).
forged_refusal_detail(ill_typed,Op,divisor_refusal(Op,no_value,some(Op))).

% Observe the exact source used to check the CLI diagnostics. A failed body
% alone is not enough: check the inner guard and both outer admission sites.
check_divisor_unit_variadic_evidence(Observer,Rules) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-unit-variadic/main.veln',Source,[]),
    observe(Observer,Source,true,Facts),
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,generated,Facts),
          check_divisor_observations(Rules,I,generated,Facts),
          forall(conditional_divisor_probe(Name,Gate,Inner),
              check_conditional_divisor_probe(Rules,I,Facts,Name,Gate,conflict,Inner)),
          forall(variadic_divisor_probe(Name,Rest,Written,BodyType,Gate),
              check_variadic_divisor_probe(Rules,I,Facts,Name,Rest,Written,BodyType,Gate)) ),
        trie_destroy(I)).

conditional_divisor_probe(implicit_unit_with_refused_condition,blocked,refused).
conditional_divisor_probe(explicit_unit_with_refused_condition,blocked,refused).
conditional_divisor_probe(implicit_unit_with_admitted_condition,blocked,admitted).
conditional_divisor_probe(implicit_unit_with_invalid_branch,refused,none).
conditional_divisor_probe(implicit_unit_with_invalid_condition,refused,none).

check_conditional_divisor_probe(Rules,I,Facts,Name,Gate,Blocked,Inner) :-
    ( memberchk(signature(F,Name,_,unit,[],true),Facts),
      check_conditional_inner_divisor(Rules,I,Facts,F,Inner),
      forall(member(Op,['Divide','Remainder']),
          ( Outer = node(F,N,binary(Op),[_,Right],_,_,_),
            once((member(root(F,let(pattern,none),N),Facts), memberchk(Outer,Facts))),
            check_operator(Rules,I,generated,Outer,true,Gate),
            check_divisor_edits(Rules,Facts,F,Outer,Right,Gate,Blocked,[]) )) -> true
    ; throw(error(generated_conditional_divisor_mismatch(Name,Gate,Inner),_)) ).

check_conditional_inner_divisor(_,_,_,_,none) :- !.
check_conditional_inner_divisor(Rules,I,Facts,F,Gate) :-
    Node = node(F,N,binary('Divide'),[_,At],_,_,_),
    once((member(Node,Facts), \+ memberchk(root(F,let(pattern,none),N),Facts))),
    divisor_site(Rules,I,generated,F,'Divide',At,Actual), Actual == Gate,
    ( Gate == refused -> check_missing_divisor(Rules,Facts,Node,At,'Divide') ; true ).

check_divisor_conditional_guards(Observer,Rules) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-conditional-guards/main.veln',Source,[]),
    observe(Observer,Source,true,Facts),
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,generated,Facts),
          check_divisor_observations(Rules,I,generated,Facts),
          forall(explicit_guard_probe(Name,Gate,Inner),
              check_conditional_divisor_probe(Rules,I,Facts,Name,Gate,no_result,Inner)) ),
        trie_destroy(I)).

explicit_guard_probe(invalid_first_guard,blocked,none).
explicit_guard_probe(invalid_later_guard,blocked,none).
explicit_guard_probe(valid_guards,refused,none).
explicit_guard_probe(refused_boolean_guard,refused,refused).
explicit_guard_probe(refused_integer_guard,blocked,refused).

variadic_divisor_probe(variadic,true,int,adt(builtin,'List',[int]),blocked).
variadic_divisor_probe(list,false,adt(builtin,'List',[int]),adt(builtin,'List',[int]),blocked).
variadic_divisor_probe(scalar,false,int,int,refused).

check_variadic_divisor_probe(Rules,I,Facts,Name,Rest,Written,BodyType,Gate) :-
    ( memberchk(signature(F,Name,[param(Key,xs,Rest,Written)],int,[],true),Facts),
      memberchk(root(F,expr,N),Facts),
      Outer = node(F,N,binary('Divide'),[Left,Right],_,_,_), memberchk(Outer,Facts),
      memberchk(node(F,Left,local(Key,xs),[],_,BodyType,[]),Facts),
      check_operator(Rules,I,generated,Outer,true,Gate),
      check_divisor_edits(Rules,Facts,F,Outer,Right,Gate,known(BodyType),[]) -> true
    ; throw(error(generated_variadic_divisor_mismatch(Name,Gate),_)) ).

% Repeat the CLI's range assertions at the operator boundary. A blocked
% site must be independently explained; accepting a gap misses the regression.
check_divisor_match_bindings(Observer,Rules) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-match-evidence/main.veln',Source,[]),
    % The example's only remainders are the outer operations. Keep the
    % CLI's exact source for remainder and vary those operators for division.
    split_string(Source,"%","",Parts), atomics_to_string(Parts,"/",Division),
    forall(member(Op-Program,['Remainder'-Source,'Divide'-Division]),
        ( observe(Observer,Program,true,Facts),
          forall(divisor_match_binding_probe(Name,Gate,Inner),
              check_divisor_match_binding(Rules,Facts,Name,fields(_),Op,Gate,conflict,Inner)) )).

divisor_match_binding_probe(conflicting_field,blocked,['Divide']).
divisor_match_binding_probe(matching_field,refused,[]).
divisor_match_binding_probe(resultless_field,refused,[]).
divisor_match_binding_probe(duplicate_binding,refused,[]).

check_divisor_match_binding(Rules,Facts,Name,Pattern,Op,Gate,Blocked,Inner) :-
    ( memberchk(signature(F,Name,_,int,_,true),Facts),
      memberchk(root(F,expr,M),Facts), memberchk(arm(M,A,Pattern),Facts),
      Outer = node(F,A,binary(Op),[_,Right],_,_,_), memberchk(Outer,Facts),
      check_generated_divisor(Rules,Facts,F,Op,Right,Gate,Inner,Outer,true,Gate),
      check_divisor_edits(Rules,Facts,F,Outer,Right,Gate,Blocked,Inner) -> true
    ; throw(error(generated_divisor_match_binding_mismatch(Name,Op,Gate,Inner),_)) ).

% The arm still has its own check when the subject has no type. Conversely,
% a typed but refused subject does not turn the match result into recovery.
check_divisor_match_scrutinees(Observer,Rules) :-
    forall((member(Op-Infix,['Divide'-"/",'Remainder'-"%"]),
            match_scrutinee_probe(Subject,Arm,Gate,Inner)),
        ( format(string(Source), 'fn sample(x: Int) -> Int~n	let y = match ~s~n		_ => ~s~n	end~n	y ~s 0~nend~n',
                 [Subject,Arm,Infix]),
          ( observe(Observer,Source,true,Facts),
            generated_divisor_tail(Facts,F,Op,Outer,Right,true),
            check_generated_divisor(Rules,Facts,F,Op,Right,Gate,Inner,Outer,true,Gate),
            check_divisor_edits(Rules,Facts,F,Outer,Right,Gate,no_result,Inner) -> true
          ; throw(error(generated_match_scrutinee_divisor_mismatch(Op,Subject,Gate,Inner),_)) ) )).

match_scrutinee_probe("x","1",refused,[]).
match_scrutinee_probe("x / 0","1",refused,['Divide']).
match_scrutinee_probe("x + true","1",blocked,[]).
match_scrutinee_probe("x + true","x % 0",blocked,['Remainder']).

check_divisor_joined_guards(Observer,Rules) :-
    forall((member(Op-Infix,['Divide'-"/",'Remainder'-"%"]),
            member(Divisor-Rejected-Gate-Status,[0-true-refused-refused,1-false-admitted-synthesized])),
        ( format(string(Source), 'fn sample(flag: Bool, a: Option<Int>::Some, b: Option<Int>::None, peer: Option<Int>) -> Int~n	let y = if if flag~n		a~n	else~n		b~n	end == peer~n		1~n	else~n		2~n	end~n	y ~s ~d~nend~n',
                 [Infix,Divisor]),
          ( observe(Observer,Source,Rejected,Facts),
            generated_divisor_tail(Facts,F,Op,Outer,Right,Rejected),
            check_generated_divisor(Rules,Facts,F,Op,Right,Gate,[],Outer,Rejected,Status),
            ( Gate == refused -> check_missing_divisor(Rules,Facts,Outer,Right,Op) ; true ) -> true
          ; throw(error(generated_joined_guard_divisor_mismatch(Op,Divisor,Gate),_)) ) )).

check_divisor_option_join(Observer,Rules) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-option-join/main.veln',Source,[]),
    observe(Observer,Source,true,Facts),
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,generated,Facts),
          check_divisor_observations(Rules,I,generated,Facts),
          forall(( member(Name-Failed-Gate-Status,
                         [none_first-true-refused-refused,some_first-true-refused-refused,
                          none_first_nonzero-false-admitted-synthesized,
                          some_first_nonzero-false-admitted-synthesized]),
                   member(Op,['Divide','Remainder']) ),
              check_divisor_option_join_site(Rules,I,Facts,Name,Failed,Op,Gate,Status)) ),
        trie_destroy(I)).

check_divisor_option_join_site(Rules,I,Facts,Name,Failed,Op,Gate,Status) :-
    ( memberchk(signature(F,Name,_,int,[],Failed),Facts),
      Node = node(F,_,binary(Op),[_,Right],_,_,_), memberchk(Node,Facts),
      divisor_site(Rules,I,generated,F,Op,Right,ActualGate), ActualGate == Gate,
      check_operator(Rules,I,generated,Node,Failed,Status),
      ( Gate == refused -> check_missing_divisor(Rules,Facts,Node,Right,Op) ; true ) -> true
    ; throw(error(generated_option_join_divisor_mismatch(Name,Op,Gate),
                  'Compare the zero-divisor diagnostic and independent proof for this Option arm order.')) ).

generated_divisor_tail(Facts,F,Op,Outer,Right,Failed) :-
    memberchk(signature(F,sample,_,int,[],Failed),Facts), memberchk(root(F,expr,N),Facts),
    Outer = node(F,N,binary(Op),[_,Right],_,_,_), memberchk(Outer,Facts).

% Use the CLI range example for both operators. The constructor probes
% differ from the record controls only in the path to the type evidence.
check_divisor_constructor_patterns(Observer,Rules) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-constructor-evidence/main.veln',Source,[]),
    observe(Observer,Source,true,Facts),
    forall((member(Op-Suffix,['Divide'-division,'Remainder'-remainder]),
            divisor_constructor_probe(Prefix,Pattern,Gate,Blocked,Inner)),
        ( atomic_list_concat([Prefix,Suffix],'_',Name),
          check_divisor_match_binding(Rules,Facts,Name,Pattern,Op,Gate,Blocked,Inner) )).

divisor_constructor_probe(resultless_payload,variant(['Some'],_),blocked,no_result,[]).
divisor_constructor_probe(conflicting_field,variant(['Box'],_),blocked,conflict,['Divide']).
divisor_constructor_probe(matching_field,variant(['Box'],_),refused,none,[]).
divisor_constructor_probe(resultless_field,variant(['Box'],_),refused,none,[]).

% The CLI case checks spans; the same source must prove the required and
% absent refusals. A successful overall comparison does not rule out a gap.
check_divisor_propagation(Observer,Rules) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-try-evidence/main.veln',Source,[]),
    observe(Observer,Source,true,Facts),
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,generated,Facts),
          forall(divisor_propagation_probe(Name,Op,OuterGate,InnerOp,InnerGate),
              check_divisor_propagation_probe(Rules,I,Facts,Name,Op,OuterGate,InnerOp,InnerGate)) ),
        trie_destroy(I)).

divisor_propagation_probe(refused_remainder,'Remainder',refused,'Divide',refused).
divisor_propagation_probe(admitted_inner,'Remainder',refused,'Divide',admitted).
divisor_propagation_probe(incompatible_error,'Remainder',blocked,'Divide',refused).
divisor_propagation_probe(refused_division,'Divide',refused,'Remainder',refused).
divisor_propagation_probe(deferred_propagation,'Remainder',blocked,'Divide',refused).

check_divisor_propagation_probe(Rules,I,Facts,Name,Op,OuterGate,InnerOp,InnerGate) :-
    ( memberchk(signature(F,Name,_,_,_,true),Facts),
      Outer = node(F,_,binary(Op),[Try,Right],_,_,_), memberchk(Outer,Facts),
      memberchk(node(F,Try,try,[Block],_,_,_),Facts),
      memberchk(node(F,Block,begin,[Inner,_],_,_,_),Facts),
      memberchk(node(F,Inner,binary(InnerOp),[_,At],_,_,_),Facts),
      ( InnerGate == refused -> Extra = [InnerOp] ; Extra = [] ),
      check_indexed_divisor(Rules,I,Facts,F,Op,Right,OuterGate,Extra,Outer,true,OuterGate),
      divisor_site(Rules,I,generated,F,InnerOp,At,ActualInner), ActualInner == InnerGate,
      check_divisor_edits(Rules,Facts,F,Outer,Right,OuterGate,no_result,Extra) -> true
    ; throw(error(generated_divisor_propagation_mismatch(Name,Op,OuterGate,InnerGate),_)) ).

% Compare the original branch projection and both controls before attempting
% any fact edits. The whole-record operand proofs must come from source fields.
check_divisor_record_equality(Observer,Rules) :-
    forall(record_equality_probe(Left,Right,Status,Inner,EqualityStatus),
        ( format(string(Source), 'fn record_equality(flag: Bool, x: Int) -> Int~n\tif flag~n\t\t{ item: x }~n\telse~n\t\t{ item: { field: ~s } == { field: ~s } }~n\tend.item % 0~nend~n',
                 [Left,Right]),
          ( observe(Observer,Source,true,Facts), memberchk(root(F,expr,N),Facts),
            Outer = node(F,N,binary('Remainder'),[_,R],_,_,_), memberchk(Outer,Facts),
            Equality = node(F,_,binary('Equal'),[_,B],_,_,_), memberchk(Equality,Facts),
            setup_call_cleanup((trie_new(I),trie_new(Seen)),
                ( index_calls(I,generated,Facts),
                  check_indexed_divisor(tracked(Rules,Seen),I,Facts,F,'Remainder',R,Status,Inner,Outer,true,Status),
                  ( Status == blocked ->
                      trie_lookup(Seen,op_equality,true), trie_lookup(Seen,equality_record,true)
                  ; \+ trie_lookup(Seen,op_equality,true) ),
                  check_operator(Rules,I,generated,Equality,true,EqualityStatus) ),
                (trie_destroy(Seen),trie_destroy(I))),
            check_record_equality_edits(Rules,Facts,F,Outer,R,B,Inner,Status) -> true
          ; throw(error(generated_record_equality_divisor_mismatch(Left,Right,Status,Inner),_)) ) )).

record_equality_probe("x / 0","1",blocked,['Divide'],synthesized).
record_equality_probe("x","1",blocked,[],synthesized).
record_equality_probe("x","false",refused,[],refused).

check_record_equality_edits(Rules,Facts,F,Outer,Right,_,['Divide'],blocked) :-
    Err = divisor_operand_evidence('Remainder',conflict,known(int),'Remainder'),
    check_edited_divisor(Rules,[refused_divisor(Right,'Remainder')|Facts],Outer,Right,Err),
    Inner = node(F,_,binary('Divide'),[_,At],_,_,_), memberchk(Inner,Facts),
    selectchk(refused_divisor(At,'Divide'),Facts,Edited),
    check_edited_divisor(Rules,Edited,Inner,At,missing_divisor_refusal('Divide')).
check_record_equality_edits(_,_,_,_,_,_,[],blocked).
check_record_equality_edits(Rules,Facts,F,Outer,Right,B,[],refused) :-
    % Pretending the right record is Int-shaped must not make an otherwise
    % ill-typed equality establish competing Bool type evidence.
    selectchk(node(F,B,record([field]),Ids,E,record([field-bool]),Effects),Facts,
              node(F,B,record([field]),Ids,E,record([field-int]),Effects),Edited),
    check_generated_divisor(Rules,Edited,F,'Remainder',Right,refused,[],Outer,true,refused).

% These comparisons require a concrete result at the outer divisor. Success
% of the overall certificate alone would not distinguish a blocked site
% from a source shape that the model does not support.
check_divisor_structural_equality(Observer,Rules) :-
    forall(structural_equality_probe(Comparison,Status,Inner,ProofRule),
        ( format(string(Source), 'fn structural_equality(flag: Bool, x: Int) -> Int~n\tif flag~n\t\t{ item: x }~n\telse~n\t\t{ item: ~s }~n\tend.item % 0~nend~n',
                 [Comparison]),
          ( observe(Observer,Source,true,Facts), memberchk(root(F,expr,N),Facts),
            Outer = node(F,N,binary('Remainder'),[_,Right],_,_,_), memberchk(Outer,Facts),
            setup_call_cleanup((trie_new(I),trie_new(Seen)),
                ( index_calls(I,generated,Facts),
                  check_indexed_divisor(tracked(Rules,Seen),I,Facts,F,'Remainder',Right,Status,Inner,Outer,true,Status),
                  ( ProofRule == none -> true ; trie_lookup(Seen,ProofRule,true) ),
                  ( Status == blocked -> trie_lookup(Seen,op_equality,true)
                  ; \+ trie_lookup(Seen,op_equality,true) ) ),
                (trie_destroy(Seen),trie_destroy(I))),
            check_divisor_edits(Rules,Facts,F,Outer,Right,Status,conflict,Inner) -> true
          ; throw(error(generated_structural_equality_divisor_mismatch(Comparison,Status,Inner),_)) ) )).

structural_equality_probe("[x / 0] == [1]",blocked,['Divide'],synth_vector).
structural_equality_probe("[x] == [1]",blocked,[],synth_vector).
structural_equality_probe("[x] == [false]",refused,[],synth_vector).
structural_equality_probe("{ 1: x / 0 } == { 1: 1 }",blocked,['Divide'],synth_dictionary).
structural_equality_probe("{ x / 0: 1 } == { 1: 1 }",blocked,['Divide'],synth_dictionary).
structural_equality_probe("{ 1: x } == { 1: 1 }",blocked,[],synth_dictionary).
structural_equality_probe("{ 1: x } == { 1: false }",refused,[],synth_dictionary).
structural_equality_probe("{ 1: x } == { false: 1 }",refused,[],synth_dictionary).
structural_equality_probe(Comparison,Status,[],ProofRule) :-
    member(Field-Status-ProofRule,["1"-blocked-equality_record,"false"-refused-none]),
    format(string(Comparison), 'if flag~n\t\t\t{ field: x }~n\t\telse~n\t\t\t{ field: 1.0 + 1 }~n\t\tend == { field: ~s }', [Field]).

% Neither arm can supply a whole record alone. Label order differs, but
% both fields have independent Int evidence once joined by label.
structural_equality_probe("if flag\n\t\t\t{ left: x, right: 1.0 + 1 }\n\t\telse\n\t\t\t{ right: x, left: 1.0 + 1 }\n\t\tend == { left: 1, right: 1 }",
                          blocked,[],equality_record).
structural_equality_probe("if flag\n\t\t\t{ field: x }\n\t\telse\n\t\t\t{ other: 1.0 + 1 }\n\t\tend == { field: 1 }",
                          refused,[],none).

check_divisor_edits(Rules,Facts,F,Outer,Right,Status,Blocked,Inner) :-
    Outer = node(F,_,binary(Op),_,_,_,_),
    ( Status == blocked ->
        Forged = [refused_divisor(Right,Op)|Facts],
        check_edited_divisor(Rules,Forged,Outer,Right,
                             divisor_operand_evidence(Op,Blocked,known(int),Op))
    ; check_missing_divisor(Rules,Facts,Outer,Right,Op) ),
    forall(member(InnerOp,Inner),
        ( Sub = node(F,_,binary(InnerOp),[_,At],_,_,_),
          once((member(Sub,Facts), At \== Right, memberchk(refused_divisor(At,InnerOp),Facts))),
          check_missing_divisor(Rules,Facts,Sub,At,InnerOp) )).

check_missing_divisor(Rules,Facts,Node,At,Op) :-
    selectchk(refused_divisor(At,Op),Facts,Edited),
    check_edited_divisor(Rules,Edited,Node,At,missing_divisor_refusal(Op)).

check_edited_divisor(Rules,Edited,Node,At,Error) :-
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,edited,Edited),
          catch((check_operator(Rules,I,edited,Node,true,_), fail),
                error(invalid_certificate(edited,At,Error),_), true) ),
        trie_destroy(I)).

check_operator_argument_blocks(Observer,Rules) :-
    forall((operator_argument_probe(Op,Token,Goal,Infix),
            member(Target-Prefix,["consume"-"","forward"-"\t\t1\n"])),
        ( ( outcome(Rules,Goal,rejected) ->
              Rejected = true, Admission = false, Status = refused,
              ( Prefix == "" -> Lines = [refused,unexamined]
              ; Lines = [unexamined,refused,unexamined] ),
              once(derive(Rules,refused_argument_prefix(Lines),_))
          ; Rejected = false, Admission = true, Status = admitted ),
          format(string(Source), 'fn consume<T, effect E>(x: T) -> T effects [net]~n\tx~nend~n~npub fn forward = consume~n~nfn sample() -> Int effects [net]~n\t~s<Int>(begin~n~s\t\tlet v = 2 ~s ~s~n\t\t1~n\tend)~nend~n',
                  [Target,Prefix,Infix,Token]),
          ( observe(Observer,Source,Rejected,Facts),
            memberchk(signature(F,sample,_,int,_,Rejected),Facts),
            memberchk(root(F,expr,N),Facts),
            memberchk(decision(N,consume,some(_),true,Admission,_),Facts),
            Call = node(F,N,call,[_,_],_,_,_), memberchk(Call,Facts),
            setup_call_cleanup(trie_new(I),
                 ( index_calls(I,generated,Facts),
                   check_call(Rules,I,generated,body(F,int,Rejected,_),Call,Status) ),
                 trie_destroy(I)) -> true
          ; throw(error(generated_argument_block_mismatch(Op,Token,Target),_)) ) )).

operator_argument_probe(Op,Text,divisor_admission(Op,E),Infix) :-
    member(Op-Infix,['Divide'-"/",'Remainder'-"%"]),
    member(Text-E,["(1 - 1)"-binary('Subtract',integer(1),integer(1)),"1"-integer(1)]).
operator_argument_probe('ShiftLeft',Text,literal_operator_operand('ShiftLeft',N),"<<") :-
    member(Text-N,["64"-64,"63"-63]).

check_selection_argument_blocks(Observer,Rules) :-
    % Pair unresolved and ambiguous uses with a selected counterpart in the
    % same namespace. The resolver choice is an input, not a model prediction.
    forall(member(Line-Failed,["let _ = absent<Int>(2)"-true,"Same(2)"-true,
                              "let value = absent"-true,"Left::Same(2)"-false,
                              "let _ = known(2)"-false,"let value = 2"-false]),
        ( ( Failed == true -> Admission = false, Status = refused,
              once(derive(Rules,refused_argument_prefix([unexamined,refused,unexamined]),_))
          ; Admission = true, Status = admitted ),
          format(string(Source), 'type Left~n\tSame(Int)~nend~n~ntype Right~n\tSame(Int)~nend~n~nfn known(value: Int) -> Int~n\tvalue~nend~n~nfn consume<T, effect E>(value: T) -> T~n\tvalue~nend~n~nfn sample() -> Int~n\tconsume<Int>(begin~n\t\t0~n\t\t~s~n\t\t1~n\tend)~nend~n',[Line]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(signature(F,sample,_,int,_,Failed),Facts),
            memberchk(root(F,expr,N),Facts),
            memberchk(decision(N,consume,some(_),true,Admission,_),Facts),
            Call = node(F,N,call,[_,_],_,_,_), memberchk(Call,Facts),
            setup_call_cleanup(trie_new(I),
                 ( index_calls(I,generated,Facts),
                   check_call(Rules,I,generated,body(F,int,Failed,_),Call,Status) ),
                 trie_destroy(I)) -> true
          ; throw(error(generated_argument_block_selection_mismatch(Line),_)) ) )).

check_annotation_argument_blocks(Observer,Rules) :-
    forall(member(Count-Args,[1-"",1-"<Int>",1-"<Int, String>",2-"<Int>",2-"<Int, Int>"]),
        ( ( Count = 1 -> Name = "Vec", Init = "[1]" ; Name = "Result", Init = "Ok(1)" ),
          annotation_probe_arguments(Args,Written),
          length(Params,Count), maplist(=(parameter),Params),
          ( once(derive(Rules,fixed_arity_refusal(Params,Written),_)) ->
              Failed = true, Admitted = false, Status = refused
          ; Failed = false, Admitted = true, Status = admitted ),
          format(string(Source), 'fn consume<T, effect E>(value: T) -> T~n\tvalue~nend~n~nfn sample() -> Int~n\tconsume<Int>(begin~n\t\tlet _: ~s~s = ~s~n\t\t1~n\tend)~nend~n',[Name,Args,Init]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(signature(F,sample,_,int,_,Failed),Facts),
            memberchk(root(F,expr,N),Facts),
            memberchk(decision(N,consume,some(_),true,Admitted,_),Facts),
            Call = node(F,N,call,[_,_],_,_,_), memberchk(Call,Facts),
            setup_call_cleanup(trie_new(I),
                 ( index_calls(I,generated,Facts),
                   check_call(Rules,I,generated,body(F,int,Failed,_),Call,Status) ),
                 trie_destroy(I)) -> true
          ; throw(error(generated_argument_block_annotation_mismatch(Name,Args),_)) ) )).

annotation_probe_arguments("",[]).
annotation_probe_arguments("<Int>",[int]).
annotation_probe_arguments("<Int, String>",[int,string]).
annotation_probe_arguments("<Int, Int>",[int,int]).

check_private_callback_programs(Observer,Rules) :-
    Effect = "effect Ask\n\tvalue() -> Int\nend\n\neffect Other\n\tvalue() -> Int\nend\n",
    Callback = "fn ask() -> Int effects [Ask]\n\tperform Ask::value()\nend\n",
    Identity = "fn consume<T, effect E>(value: T) -> T effects [stdio]\n\tvalue\nend\n",
    Caller = "pub fn caller() -> () effects [Ask, Other, stdio]\n\tlet value = wrapper()\n\t()\nend\n",
    forall((member(Label-Match-Failed,["Ask"-exact-false,"Other"-incompatible-true]),
            member(Order,[forward,reverse])),
        ( once(derive(Rules,publish_callback(Match,int,none,_,Result),_)),
          ( Result == none -> Expected = excluded ; Expected = supported ),
          format(string(Wrapper),'fn wrapper()~n\tconsume<Int>(begin~n\t\tlet cb: fn() -> Int effects [~s] = ask~n\t\tcb()~n\tend)~nend~n',[Label]),
          ( Order == forward -> Decls = [Effect,Callback,Identity,Wrapper,Caller]
          ; Decls = [Caller,Wrapper,Identity,Callback,Effect] ),
          atomics_to_string(Decls,"\n",Source),
          ( observe(Observer,Source,Failed,Facts), private_statuses(Rules,Facts,[Expected]) -> true
          ; throw(error(generated_private_callback_mismatch(Label,Order),_)) ) )).

check_private_contributed_vector_programs(Observer,Rules) :-
    A = fn([record([id-int])],none,int,row([],[])),
    B = fn([record([id-int,label-string])],none,int,row([],[])),
    C = fn([record([label-string])],none,int,row([],[])),
    forall((member(First-Second-Text,[A-B-"id : Int, label : String",A-C-"label : String"]),
            member(Order,[left,right])),
        ( ( Order == left -> Types = [First,Second], Pair = "a, b"
          ; Types = [Second,First], Pair = "b, a" ),
          ( once(derive(Rules,contributed_bound(Types,T),_)) ->
              Failed = false, Result = adt(builtin,'Vec',[T]), Expected = [supported]
          ; Failed = true, Expected = [unsupported] ),
          format(string(Source),'fn values(a: fn({ id : Int }) -> Int, b: fn({ ~s }) -> Int)~n\t[~s]~nend~n',[Text,Pair]),
          ( observe(Observer,Source,Failed,Facts), private_statuses(Rules,Facts,Expected),
            ( Failed == false -> memberchk(signature(_,values,_,Wire,[],false),Facts), observed_type(Wire,Result)
            ; true ) -> true
          ; throw(error(generated_private_contributed_vector_mismatch(Order,Source),_)) ) )).

check_private_nested_collection_programs(Observer,Rules) :-
    forall((member(T-Seed,[int-"1",bool-"true"]), member(Order,[left,right])),
        ( once(derive(Rules,synth([],vec([T]),V,row([],[])),_)),
          once(derive(Rules,synth([],dict([int],[V]),Result,row([],[])),_)),
          ( Order == left -> format(string(Tail),'{ 1: [~s], 2: [] }',[Seed])
          ; format(string(Tail),'{ 2: [], 1: [~s] }',[Seed]) ),
          format(string(Source),'fn values()~n\t~s~nend~n',[Tail]),
          ( observe(Observer,Source,false,Facts), private_statuses(Rules,Facts,[supported]),
            memberchk(signature(_,values,_,Wire,[],false),Facts), observed_type(Wire,Result) -> true
          ; throw(error(generated_private_nested_collection_mismatch(T,Order,Source),_)) ) )),
    Refused = "fn values()\n\t[[1], [true]]\nend\n",
    ( observe(Observer,Refused,true,Rejected), private_statuses(Rules,Rejected,[unsupported]) -> true
    ; throw(error(generated_private_nested_collection_refusal(Refused),_)) ).

check_private_explicit_programs(Observer,Rules) :-
    B = rigid(ref(owner(resolved,scheme),t),t),
    forall(member(T-Text,[int-"42",bool-"false"]),
        ( ( once(derive(Rules,explicit_scalar([B],[int],[B,B],[arg(T,accepted)],Result),_)) -> Rejected = false
          ; Rejected = true ),
          format(string(Source),'fn select<T>(value: T) -> T~n\tvalue~nend~n~nfn relay(value)~n\tvalue~nend~n~nfn run() -> ()~n\trelay(select<Int>(~s))~n\t()~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts),
            ( Rejected == true ; memberchk(signature(_,relay,[param(_,_,false,Result)],Result,[],false),Facts) ) -> true
          ; throw(error(generated_private_explicit_mismatch(T,Source),_)) ) )).

check_private_conditional_programs(Observer,Rules) :-
    State = adt(owner(resolved,'State'),'State',[]),
    forall(member(A-B-Inputs,["first"-"second"-[[no,no,yes],[yes,no,no]],
                              "second"-"first"-[[yes,no,no],[no,no,yes]]]),
        ( once(derive(Rules,joined_conditional([bool],source_join(State,['Closed','Failed','Ready'],Inputs,T)),_)),
          format(string(Source),'type State~n\tReady~n\tClosed~n\tFailed~nend~n~nfn choose(flag: Bool, first: State::Ready, second: State::Closed)~n\tif flag~n\t\t~s~n\telse~n\t\t~s~n\tend~nend~n',[A,B]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(_,choose,_,Wire,[],false),Facts),
            observed_type(Wire,T), private_statuses(Rules,Facts,[supported]) -> true
          ; throw(error(generated_private_conditional_mismatch(Inputs,Source),_)) ) )).

check_private_branch_aggregate_programs(Observer,Rules) :-
    State = adt(owner(resolved,'State'),'State',[]), Tags = ['Closed','Failed','Ready'],
    forall(member(A-B-Inputs,["Ready"-"Closed"-[[no,no,yes],[yes,no,no]],
                              "Closed"-"Ready"-[[yes,no,no],[no,no,yes]]]),
        ( once(derive(Rules,source_join(State,Tags,Inputs,T),_)),
          once(derive(Rules,inferred_constructor(builtin('Some'),[T],Some),_)),
          once(derive(Rules,synth([],vec([Some]),Result,row([],[])),_)),
          format(string(Source),'type State~n\tReady~n\tClosed~n\tFailed~nend~n~nfn choose(flag: Bool)~n\tif flag~n\t\tlet value = ~s~n\t\t[Some(value)]~n\telse~n\t\tlet value = ~s~n\t\t[Some(value)]~n\tend~nend~n',[A,B]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(_,choose,_,Wire,[],false),Facts),
            observed_type(Wire,Result), private_statuses(Rules,Facts,[supported]) -> true
          ; throw(error(generated_private_branch_aggregate_mismatch(Inputs,Source),_)) ) )).

check_private_constructor_programs(Observer,Rules) :-
    State = adt(owner(resolved,'State'),'State',[]),
    B = rigid(ref(owner(resolved,scheme),t),t), Decl = source('Pair','Paired',[B],[B,B]),
    Tags = ['Closed','Failed','Ready'], Joined = finite_set(State,['Closed','Ready']),
    forall(member(Args-Column,["first, second"-source_join(State,Tags,[[no,no,yes],[yes,no,no]],Joined),
                              "second, first"-source_join(State,Tags,[[yes,no,no],[no,no,yes]],Joined),
                              "1, 2"-contributions([int],int,int),
                              "1, true"-contributions([bool],int,int)]),
        ( ( once(derive(Rules,repeated_constructor(Decl,Column,T),_)) -> Failed = false, Status = supported
          ; Failed = true, Status = unsupported ),
          format(string(Source),'type State~n\tReady~n\tClosed~n\tFailed~nend~n~ntype Pair<T>~n\tPaired(T, T)~nend~n~nfn make(first: State::Ready, second: State::Closed)~n\tPaired(~s)~nend~n',[Args]),
          ( observe(Observer,Source,Failed,Facts), private_statuses(Rules,Facts,[Status]),
            ( Failed == true ; memberchk(signature(_,make,_,Wire,[],false),Facts), observed_type(Wire,T) ) -> true
          ; throw(error(generated_private_constructor_mismatch(Args,Source),_)) ) )).

check_private_vector_payload_programs(Observer,Rules) :-
    B = rigid(ref(owner(resolved,scheme),t),t),
    forall((member(T-Leaf,[int-"1",bool-"true"]), member(Order,[direct,vector])),
        ( once(derive(Rules,vector_payload_constructor(source('Box','Packed',B),contributions([T],T,T),Expected),_)),
          ( Order == direct -> Templates = "T, Vec<T>", format(string(Args),'~s, [~s]',[Leaf,Leaf])
          ; Templates = "Vec<T>, T", format(string(Args),'[~s], ~s',[Leaf,Leaf]) ),
          format(string(Source),'type Box<T>~n\tPacked(~s)~nend~n~nfn make()~n\tPacked(~s)~nend~n',[Templates,Args]),
          ( observe(Observer,Source,false,Facts), private_statuses(Rules,Facts,[supported]),
            memberchk(signature(_,make,_,Wire,[],false),Facts), observed_type(Wire,Expected) -> true
          ; throw(error(generated_private_vector_payload_mismatch(Order,Source),_)) ) )).

check_perform_programs(Observer,Rules) :-
    forall(member(Ts-Text,[[int]-"1",[bool]-"true",[]-""]),
        ( maplist(pure_argument,Ts,Args), Env = operation('Supply',sample,[int],int),
          once(derive(Rules,perform_result(Env,Result,Row),_)),
          ( once(derive(Rules,synth(Env,perform(sample,Args),Result,Row),_)) ->
              Rejected = false, Admitted = true
          ; Rejected = true, Admitted = false ),
          format(string(Source),'effect Supply~n\tsample(x: Int) -> Int~nend~n~nfn probe() -> Int~n\tperform Supply::sample(~s)~nend~n',[Text]),
          ( observe(Observer,Source,Rejected,Facts), memberchk(performed(N,'Supply',sample,[int],int,Admitted),Facts),
            memberchk(node(_,N,perform(_,sample),_,_,Result,['Supply']),Facts) -> true
          ; throw(error(generated_perform_mismatch(Ts,Source),_)) ) )).

check_handler_programs(Observer,Rules) :-
    ForSupply = entry([yes,no],[no,no],[no,no]),
    ForRequest = entry([no,yes],[no,no],[yes,no]),
    forall(member(Ts-Arg,[[int]-"42",[bool]-"false",[]-""]),
        forall(member(Pairs,[[ForSupply-supply,ForRequest-request],[ForRequest-request,ForSupply-supply]]),
            ( pairs_keys_values(Pairs,Steps,Written), maplist(pure_argument,Ts,As),
              once(derive(Rules,handle_result(Steps,body(int,[no,yes]),T,[Supply,no]),_)),
              ( Supply == yes -> Effect = " effects [Supply]", Expected = ['Supply']
              ; Effect = "", Expected = [] ),
              ( once(derive(Rules,handler_arguments([int],As),_)) -> Failed = false, Status = admitted
              ; Failed = true, Status = refused ),
              maplist(handler_source_entry(Arg),Written,Applications), atomic_list_concat(Applications,',\n\t\t',List),
              format(string(Source),'effect Supply~n\tvalue() -> Int~nend~n~neffect Request~n\tvalue() -> Int~nend~n~nhandler supply(x: Int) for Supply~n\tvalue() => x~nend~n~nhandler request() for Request effects [Supply]~n\tvalue() => perform Supply::value()~nend~n~nfn sample() -> Int~s~n\thandle perform Request::value() with~n\t\t~w~n\tend~nend~n',[Effect,List]),
              ( observe(Observer,Source,Failed,Facts), memberchk(signature(F,sample,[],T,Expected,Failed),Facts),
                Node = node(F,_,handle(2),_,_,T,_), memberchk(Node,Facts),
                setup_call_cleanup(trie_new(I),
                    ( index_calls(I,generated,Facts), check_handle(Rules,I,generated,Node,Failed,Status) ),
                    trie_destroy(I)) -> true
              ; throw(error(generated_handler_mismatch(Ts,Written,Source),_)) ) ))).

check_handled_match_programs(Observer,Rules) :-
    forall(member(A-B,["Ask::value()"-"Log::value()","Log::value()"-"Ask::value()"]),
        ( format(string(Source),'effect Ask~n\tgate() -> Bool~n\tvalue() -> Int~nend~n~neffect Log~n\tvalue() -> Int~nend~n~nhandler answer() for Ask~n\tgate() => true~n\tvalue() => 42~nend~n~nfn sample() -> Int effects [Log]~n\thandle~n\t\tmatch perform Ask::gate()~n\t\t\ttrue => perform ~s~n\t\t\tfalse => perform ~s~n\t\tend~n\twith~n\t\tanswer()~n\tend~nend~n',[A,B]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],int,['Log'],false),Facts),
            findall(Node,(member(Node,Facts),Node = node(F,_,perform(_,_),_,_,_,_)),Uses),
            length(Uses,3),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), forall(member(Node,Facts),extend_effect_scope(I,Node)),
                  forall(member(Use,Uses),check_perform(Rules,I,generated,Use,false,admitted)) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handled_match_scope(A,B,Source),_)) ) )).

check_construction_operation_programs(Observer,Rules) :-
    Ask = "ask(0)", Other = "other(perform Ask::value())",
    forall(member(Args-Mask,[[Ask,Other]-[yes],[Other,Ask]-[no]]),
        ( once(derive(Rules,residual([yes],Mask,Residual),_)),
          ( Residual == [no] -> Effect = "", Labels = []
          ; Residual == [yes], Effect = " effects [Ask]", Labels = ['Ask'] ),
          atomic_list_concat(Args,',\n\t\t',List),
          format(string(Source),'effect Ask~n\tvalue() -> Int~nend~n~neffect Other~n\tvalue() -> Int~nend~n~nhandler ask(seed: Int) for Ask~n\tvalue() => seed~nend~n~nhandler other(seed: Int) for Other~n\tvalue() => seed~nend~n~nfn sample() -> Int~s~n\thandle 0 with~n\t\t~w~n\tend~nend~n',[Effect,List]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],int,Labels,false),Facts),
            Use = node(F,_,perform(['Ask'],value),[],int,int,Labels), memberchk(Use,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), forall(member(Node,Facts),extend_effect_scope(I,Node)),
                  check_perform(Rules,I,generated,Use,false,admitted) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_construction_operation_mismatch(Mask,Source),_)) ) )).

check_handler_block_programs(Observer,Rules) :-
    once(derive(Rules,synth(bound(saved,int),local(saved),Local,row([],[])),_)),
    forall(member(Text-Tail-Lines,[
        "Int"-"perform Ask::value()"-[line(expr,int,[yes,no])],
        "()"-"let saved = perform Ask::value()"-[line(statement,int,[yes,no])],
        "Int"-"let saved = perform Ask::value()\n\t\tsaved"-
            [line(statement,int,[yes,no]),line(expr,Local,[no,no])]]),
        ( once(derive(Rules,handler_block([no,no],[line(statement,unit,[no,yes])|Lines],T,Body),_)),
          once(derive(Rules,handle_result([entry([yes,no],[no,no],[no,no])],body(T,Body),T,[no,yes]),_)),
          format(string(Source),'effect Ask~n\tvalue() -> Int~nend~n~neffect Pending~n\tflush() -> ()~nend~n~nhandler answer() for Ask~n\tvalue() => 42~nend~n~nfn sample() -> ~s effects [Pending]~n\thandle~n\t\tdefer perform Pending::flush()~n\t\t~s~n\twith~n\t\tanswer()~n\tend~nend~n',[Text,Tail]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],T,['Pending'],false),Facts),
            Node = node(F,_,handle(1),_,_,T,_), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_handle(Rules,I,generated,Node,false,admitted) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handler_block_mismatch(Tail,Source),_)) ) )).

check_handler_root_programs(Observer,Rules) :-
    forall(member(Text-Result-Decl-Effects,["1"-"Int"-""-[],
        "provide()"-"Int"-"fn provide() -> Int effects [Seed]\n\t1\nend\n\n"-['Seed'],
        "Token::Tag"-"Token"-"type Token\n\tTag\nend\n\n"-[]]),
        ( ( Effects == [] -> Clause = "" ; Clause = " effects [Seed]" ),
          once(derive(Rules,handle_result([entry([yes],[no],[no])],body(unit,[no]),unit,[no]),_)),
          format(string(Source),'effect Ask~n\tvalue() -> ()~nend~n~neffect Seed~n\tvalue() -> Int~nend~n~n~shandler answer(saved: ~s) for Ask~n\tvalue() => ()~nend~n~nfn sample() -> ()~s~n\tlet retained = ~s~n\thandle perform Ask::value() with~n\t\tanswer(retained)~n\tend~nend~n',[Decl,Result,Clause,Text]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],unit,Effects,false),Facts),
            Root = root(F,let(binding(_,retained),none),InitializerId), memberchk(Root,Facts),
            Init = node(F,InitializerId,_,_,none,_,Effects), memberchk(Init,Facts),
            Handle = node(F,_,handle(1),_,_,unit,[]), memberchk(Handle,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), check_handle(Rules,I,generated,Handle,false,unsupported),
                  remember_handler_root(Rules,I,generated,Root,Init,false),
                  check_handle(Rules,I,generated,Handle,false,admitted) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handler_root_mismatch(Text,Source),_)) ) )).

check_handler_conditional_programs(Observer,Rules) :-
    forall(member(A-B,[ask-log,log-ask]),
        ( branch_operation(A,P,AE), branch_operation(B,Q,BE),
          once(derive(Rules,handler_conditional(body(bool,[no,yes,no]),body(int,AE),body(int,BE),T,Body),_)),
          once(derive(Rules,handle_result([entry([yes,no,no],[no,no,no],[no,no,no])],body(T,Body),T,[no,yes,yes]),_)),
          format(string(Source),'effect Ask~n\tvalue() -> Int~nend~n~neffect Gate~n\tcheck() -> Bool~nend~n~neffect Log~n\tcount() -> Int~nend~n~nhandler ask() for Ask~n\tvalue() => 42~nend~n~nfn sample() -> Int effects [Gate, Log]~n\thandle~n\t\tif perform Gate::check()~n\t\t\tperform ~s~n\t\telse~n\t\t\tperform ~s~n\t\tend~n\twith~n\t\task()~n\tend~nend~n',[P,Q]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,[],T,['Gate','Log'],false),Facts),
            Node = node(F,_,handle(1),_,_,T,_), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  forall(member(Expr,Facts),extend_effect_scope(I,Expr)),
                  check_handle(Rules,I,generated,Node,false,admitted),
                  forall((member(Use,Facts),Use = node(F,_,perform(_,_),_,_,_,_)),
                      check_perform(Rules,I,generated,Use,false,admitted)) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handler_conditional_mismatch(A,B,Source),_)) ) )).

check_handler_parameter_programs(Observer,Rules) :-
    forall(member(T-Written-Value,[int-"Int"-"42",bool-"Bool"-"false"]),
        ( once(derive(Rules,synth(bound(seed,T),local(seed),U,row([],[])),_)),
          once(derive(Rules,handle_result([entry([yes],[no],[no])],body(U,[yes]),U,[no]),_)),
          format(string(Source),'effect Supply~n\tvalue(x: ~s) -> ~s~nend~n~nhandler supply(seed: ~s) for Supply~n\tvalue(x) => seed~nend~n~nfn sample(seed: ~s) -> ~s~n\thandle perform Supply::value(seed) with~n\t\tsupply(seed)~n\tend~nend~n~nfn refused() -> ~s~n\thandle ~s with~n\t\tsupply("wrong")~n\tend~nend~n',[Written,Written,Written,Written,Written,Written,Value]),
          ( observe(Observer,Source,true,Facts),
            memberchk(signature(F,sample,Params,U,[],false),Facts),
            memberchk(signature(G,refused,[],U,[],true),Facts),
            Node = node(F,_,handle(1),_,_,U,_), memberchk(Node,Facts),
            Refused = node(G,_,handle(1),_,_,_,_), memberchk(Refused,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), index_parameter_roots(I,F,Params),
                  check_handle(Rules,I,generated,Node,false,admitted),
                  check_handle(Rules,I,generated,Refused,true,refused) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handler_parameter_mismatch(T,Source),_)) ) )).

check_handler_nullary_programs(Observer,Rules) :-
    forall(permutation(['Open','Closed'],[First,Second]),
        ( Base = adt(owner(resolved,'Mode'),'Mode',[]),
          Self = rigid(ref(owner(resolved,'Mode'),'$self'),'$self'),
          D = descriptor('Mode',First,Self,[],[]),
          once(derive(Rules,synth(source(Base,D),construct(First,[]),T,row([],[])),_)),
          once(derive(Rules,handler_arguments([Base],[arg(T,accepted)]),_)),
          once(derive(Rules,handle_result([entry([yes],[no],[no])],body(int,[yes]),int,[no]),_)),
          format(string(Source),'type Mode~n\t~w~n\t~w~nend~n~ntype Wrong~n\t~w~nend~n~neffect Supply~n\tvalue() -> Int~nend~n~nhandler supply(mode: Mode) for Supply~n\tvalue() => 42~nend~n~nfn sample() -> Int~n\thandle perform Supply::value() with supply(Mode::~w)~nend~n~nfn refused() -> Int~n\thandle 0 with supply(Wrong::~w)~nend~n',[First,Second,First,First,First]),
          ( observe(Observer,Source,true,Facts),
            memberchk(signature(F,sample,[],int,[],false),Facts),
            memberchk(signature(G,refused,[],int,[],true),Facts),
            Node = node(F,_,handle(1),_,_,int,_), memberchk(Node,Facts),
            Refused = node(G,_,handle(1),_,_,_,_), memberchk(Refused,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  check_handle(Rules,I,generated,Node,false,admitted),
                  check_handle(Rules,I,generated,Refused,true,refused) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_handler_nullary_mismatch(First,Source),_)) ) )).

branch_operation(ask,"Ask::value()",[yes,no,no]).
branch_operation(log,"Log::count()",[no,no,yes]).

handler_source_entry(Arg,supply,Text) :- format(atom(Text),'supply(~s)',[Arg]).
handler_source_entry(_,request,'request()').

check_arm_read_programs(Observer,Rules) :-
    forall((member(Matched,[subject,alias]), member(Name-Relation,[other-distinct,subject-same,alias-same])),
        ( ( once(derive(Rules,arm_unchanged([Relation]),_)) -> Kept = true ; Kept = false ),
          format(string(Source),'type State~n\tReady~n\tClosed~nend~n~nfn pick(subject: State, other: State) -> State~n\tlet alias = subject~n\tmatch ~w~n\t\tReady => ~w~n\t\tClosed => other~n\tend~nend~n',[Matched,Name]),
          ( observe(Observer,Source,false,Facts), memberchk(node(_,M,match,_,_,_,_),Facts),
            memberchk(arm(M,Arm,variant(['Ready'],[])),Facts),
            memberchk(node(_,Arm,local(_,Name),[],_,Actual,[]),Facts),
            Base = adt(resolved('State'),'State',[]),
            ( Kept == true -> Actual == Base
            ; Nominal = adt(owner(resolved,'State'),'State',[]),
              once(derive(Rules,arm_constructor(Nominal,'Ready',Nominal),_)),
              Actual == singleton(Base,'Ready') ) -> true
          ; throw(error(generated_arm_read_mismatch(Matched,Name,Source),_)) ) )).

check_residual_arm_programs(Observer,Rules) :-
    forall((permutation(['Amber','Red'],[X,Y]), member(Matched-Read,[input-alias,alias-input]),
            member(Head-Tail-Pattern,['_'-Read-wildcard,remaining-remaining-binding(_,remaining)])),
        ( Base = adt(owner(resolved,'Signal'),'Signal',[]),
          once(derive(Rules,arm_residual(Base,['Amber','Green','Red'],[yes,yes,yes],[yes,no,yes],Type),_)),
          format(string(Source),'type Signal~n\tAmber~n\tGreen~n\tRed~nend~n~nfn pick(input: Signal) -> Signal~n\tlet alias = input~n\tmatch ~w~n\t\t~w => Green~n\t\t~w => Green~n\t\t~w => ~w~n\tend~nend~n',[Matched,X,Y,Head,Tail]),
          ( observe(Observer,Source,false,Facts), memberchk(arm(_,N,Pattern),Facts),
            memberchk(node(_,N,local(_,Tail),[],_,Wire,[]),Facts), observed_type(Wire,Type) -> true
          ; throw(error(generated_residual_arm_mismatch(X,Y,Matched,Tail,Source),_)) ) )).

check_pattern_binder_programs(Observer,Rules) :-
    forall(member(Item-Text-Fallback,[int-"Int"-"0",bool-"Bool"-"false"]),
        ( Inner = adt(builtin,'Option',[Item]), Outer = adt(builtin,'Option',[Inner]),
          once(derive(Rules,binding_type(Outer,[payload('Some',only)],Inner),_)),
          once(derive(Rules,arm_unchanged([distinct]),_)),
          once(derive(Rules,arm_constructor(Inner,'Some',Inner),_)),
          format(string(Source),'fn sample(input: Option<Option<~s>>) -> ~s~n\tmatch input~n\t\tSome(payload) => begin~n\t\t\tlet kept = payload~n\t\t\tmatch payload~n\t\t\t\tSome(item) => begin~n\t\t\t\t\tlet narrower = payload~n\t\t\t\t\titem~n\t\t\t\tend~n\t\t\t\tNone => ~s~n\t\t\tend~n\t\tend~n\t\tNone => ~s~n\tend~nend~n',[Text,Text,Fallback,Fallback]),
          ( observe(Observer,Source,false,Facts),
            findall(Type,(member(node(_,_,local(_,payload),[],_,Wire,[]),Facts),observed_type(Wire,Type)),
                    [Inner,Inner,singleton(Inner,'Some')]) -> true
          ; throw(error(generated_pattern_binder_mismatch(Item,Source),_)) ) )).

check_field_arm_programs(Observer,Rules) :-
    forall(member(case(Record,Tag,Fallback,Relation),
                  [case(holder,'Ready','Closed',same),case(other,'Closed','Ready',distinct)]),
        ( Base = adt(owner(resolved,'State'),'State',[]),
          once(derive(Rules,synth(record([state-Base]),field(state),Base,row([],[])),_)),
          ( once(derive(Rules,arm_unchanged([Relation]),_)) -> Type = Base
          ; once(derive(Rules,arm_constructor(Base,Tag,Base),_)), Type = singleton(Base,Tag) ),
          format(string(Source),'type State~n\tReady~n\tClosed~nend~n~nfn pick(holder: { state : State }, other: { state : State }) -> State~n\tmatch holder.state~n\t\t~w => ~w.state~n\t\t~w => other.state~n\tend~nend~n',[Tag,Record,Fallback]),
          ( observe(Observer,Source,false,Facts), memberchk(arm(_,N,variant([Tag],[])),Facts),
            memberchk(node(_,N,field(state),_,_,Wire,[]),Facts), observed_type(Wire,Type) -> true
          ; throw(error(generated_field_arm_mismatch(Record,Source),_)) ) )).

check_temporary_field_programs(Observer,Rules) :-
    Base = adt(owner(resolved,'State'),'State',[]),
    forall((member(Text,["keep(holder).state","{ state: holder.state }.state","(holder |> keep()).state"]),
            member(Type-Written,[Base-"State",singleton(Base,'Ready')-"State::Ready"])),
        ( once(derive(Rules,arm_temporary_field(Base,Result),_)),
          ( Result == Type -> Failed = false ; Failed = true ),
          format(string(Source),'type State~n\tReady~n\tClosed~nend~n~nfn keep(holder: { state : State }) -> { state : State }~n\tholder~nend~n~nfn pick(holder: { state : State }) -> ~s~n\tmatch ~s~n\t\tReady => ~s~n\t\tClosed => Ready~n\tend~nend~n',[Written,Text,Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(arm(_,N,variant(['Ready'],[])),Facts),
            memberchk(node(_,N,field(state),_,_,Wire,[]),Facts), observed_type(Wire,Result) -> true
          ; throw(error(generated_temporary_field_mismatch(Text,Type,Source),_)) ) )).

check_disjoint_field_programs(Observer,Rules) :-
    Base = adt(owner(resolved,'State'),'State',[]),
    forall((member(Field,[left,right]),
            member(Type-Written,[Base-"State",singleton(Base,'Ready')-"State::Ready"])),
        ( ( once(derive(Rules,disjoint_field_paths([entry,left],[entry,Field]),_)) -> Result = Base
          ; once(derive(Rules,arm_constructor(Base,'Ready',Base),_)), Result = singleton(Base,'Ready') ),
          ( ( Result == Type ; Type == Base ) -> Failed = false ; Failed = true ),
          format(string(Source),'type State~n\tReady~n\tClosed~nend~n~nfn pick(holder: { entry : { left : State, right : State } }) -> ~s~n\tlet alias = holder~n\tmatch holder.entry.left~n\t\tReady => alias.entry.~w~n\t\tClosed => Ready~n\tend~nend~n',[Written,Field]),
          ( observe(Observer,Source,Failed,Facts), memberchk(arm(_,N,variant(['Ready'],[])),Facts),
            memberchk(node(_,N,field(Field),_,_,Wire,[]),Facts), observed_type(Wire,Result) -> true
          ; throw(error(generated_disjoint_field_mismatch(Field,Type,Source),_)) ) )).

check_nested_field_residual_programs(Observer,Rules) :-
    Base = adt(owner(resolved,'State'),'State',[]),
    once(derive(Rules,arm_residual(Base,['Closed','Failed','Ready'],[yes,yes,yes],[no,no,yes],Domain),_)),
    forall((member(Subject,["alias","holder.state"]), member(Tag,['Closed','Failed','Ready'])),
        ( ( once(derive(Rules,arm_constructor(Domain,Tag,Base),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'type State~n\tReady~n\tClosed~n\tFailed~nend~n~nfn pick(holder: { state : State }) -> State~n\tmatch holder.state~n\t\tReady => Ready~n\t\tremaining => begin~n\t\t\tlet alias = remaining~n\t\t\tmatch ~s~n\t\t\t\t~w => holder.state~n\t\t\t\t_ => Failed~n\t\t\tend~n\t\tend~n\tend~nend~n',[Subject,Tag]),
          ( observe(Observer,Source,Failed,Facts),
            ( Failed == true -> true
            ; memberchk(arm(_,N,variant([Tag],[])),Facts),
              memberchk(node(_,N,field(state),_,_,Wire,[]),Facts), observed_type(Wire,singleton(Base,Tag)) ) -> true
          ; throw(error(generated_nested_field_residual_mismatch(Subject,Tag,Source),_)) ) )).

check_hole_programs(Observer,Rules) :-
    forall(member(Type-Text-Value,[int-"Int"-"1",bool-"Bool"-"false"]),
        ( once(derive(Rules,hole_context(required(Type),Tail),_)),
          once(derive(Rules,hole_context(discarded,Discarded),_)),
          format(string(Source),'fn erased() -> ~s~n\t_~n\t~s~nend~n\nfn tail() -> ~s~n\t_~nend~n\nfn take(x: ~s) -> ~s~n\tx~nend~n\nfn caller() -> ~s~n\ttake(_)~nend~n\nfn record_tail() -> { value : ~s }~n\t{ value: _ }~nend~n~nfn nested(state: Option<Bool>) -> Option<{ value : ~s }>~n\tmatch state~n\t\tSome(_) => Some({ value: _ })~n\t\tNone => if _~n\t\t\tNone~n\t\telse~n\t\t\tNone~n\t\tend~n\tend~nend~n',
                 [Text,Value,Text,Text,Text,Text,Text,Text]),
          ( observe(Observer,Source,false,Facts),
            findall(Context-Actual,member(node(_,_,hole,_,Context,Actual,[]),Facts),
                    [Discarded-Discarded,Tail-Tail,Tail-Tail,Tail-Tail,Tail-Tail,bool-bool]) -> true
          ; throw(error(generated_hole_context_mismatch(Type,Source),_)) ) )).

check_unconstrained_hole_programs(Observer,Rules) :-
    forall(member(Value-Context,["1"-required(int),"false"-required(bool),"State::Ready"-discarded]),
        ( once(derive(Rules,hole_context(discarded,Discarded),_)),
          once(derive(Rules,hole_context(Context,Later),_)),
          format(string(Source),'type State~n\tReady~n\tClosed~nend~n~nfn sample(flag: Bool, gate: State) -> ()~n\tlet unused = if flag~n\t\t_~n\telse~n\t\t~s~n\tend~n\tmatch gate~n\t\tReady => ~s~n\t\tClosed => _~n\tend~n\t()~nend~n',[Value,Value]),
          ( observe(Observer,Source,false,Facts), memberchk(signature(F,sample,_,unit,[],false),Facts),
            findall(Hole, (member(Hole,Facts), Hole = node(F,_,hole,[],_,_,[])), [Branch,Arm]),
            Branch = node(F,_,hole,[],Discarded,Discarded,[]), Arm = node(F,_,hole,[],Later,Later,[]),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), index_hole_roots(I,Facts),
                  check_hole(Rules,I,generated,Branch,body(F,unit,false,none),none,contextual),
                  check_hole(Rules,I,generated,Arm,body(F,unit,false,none),none,contextual) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_unconstrained_hole_mismatch(Value,Source),_)) ) )).

check_pipeline_programs(Observer,Rules) :-
    forall(member(T-Text,[int-"1",bool-"false"]),
        ( once(derive(Rules,pipeline_arguments(T,[bool],Args),_)),
          maplist(pure_argument,Args,Inputs),
          Goal = synth(direct(pick,[int,bool],int,row([],[])),call(pick,Inputs),int,row([],[])),
          ( once(derive(Rules,Goal,_)) -> Failed = false, Admitted = true
          ; Failed = true, Admitted = false ),
          format(string(Source),'fn pick(x: Int, flag: Bool) -> Int~n\tx~nend~n~nfn sample() -> Int~n\t~s |> pick(true)~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(node(_,_,binary('PipeGreater'),[L,R],_,int,[]),Facts),
            memberchk(pipeline_decision(R,pick,some(_),true,Admitted,[evidence(L,_),evidence(_,_)]),Facts) -> true
          ; throw(error(generated_pipeline_mismatch(T,Source),_)) ) )).

check_pipeline_refusals(Observer,Rules) :-
    forall((member(Target-Text,[expression-"2",call(other)-"make(0, callback)(2)",call(name)-"make(0, callback)"]),
            member(Left,["1","false"])),
        ( ( once(derive(Rules,pipeline_target_refusal(Target),_)) -> Refused = true ; Refused = false ),
          format(string(Source),'fn make(value: Int, callback: fn(Int) -> Int) -> fn(Int) -> Int~n\tcallback~nend~n~nfn sample(callback: fn(Int) -> Int) -> fn(Int) -> Int~n\t~s |> ~s~nend~n',[Left,Text]),
          ( observe(Observer,Source,true,Facts),
            memberchk(node(_,_,binary('PipeGreater'),[_,Right],_,Actual,[]),Facts),
            ( Refused == true -> Actual == none, memberchk(refused_pipeline_target(Right),Facts)
            ; \+ memberchk(refused_pipeline_target(Right),Facts) ) -> true
          ; throw(error(generated_pipeline_target_mismatch(Target,Left,Source),_)) ) )).

check_published_module_values(Observer,Rules) :-
    Key = ref(owner('',''),fixed),
    forall(member(T-Text-Value,[int-"Int"-"7",bool-"Bool"-"true",string-"String"-"\"x\""]),
        ( once(derive(Rules,synth(published_value(Key,T),reference(Key),Result,row([],[])),_)),
          format(string(Source),'let fixed: ~s = ~s~n~nfn read() -> ~s~n\tfixed~nend~n',[Text,Value,Text]),
          ( observe(Observer,Source,false,Facts), memberchk(published_module_value(Key,T),Facts),
            memberchk(module_value_reference(N,Key),Facts), memberchk(node(_,N,name([fixed]),[],_,Result,[]),Facts) -> true
          ; throw(error(generated_module_value_mismatch(T,Source),_)) ) )),
    Withheld = "let fixed: Int = true\n\nfn read() -> Int\n\tfixed\nend\n",
    ( observe(Observer,Withheld,true,Facts), \+ memberchk(published_module_value(Key,_),Facts),
      \+ memberchk(module_value_reference(_,Key),Facts) -> true
    ; throw(error(generated_unavailable_module_value(Withheld),_)) ).

pure_argument(T,arg(T,accepted)).

% Generate both directions of a widening at a direct call or a local read.
check_variance_programs(Observer,Rules) :-
    forall((variance_probe(Field,Template), variance_direction(A,AS,B,BS)),
        ( Decls = [source_adt(box,['T'],[variant(box,Template)])],
          Actual = adt(owner(resolved,box),box,[A]), Expected = adt(owner(resolved,box),box,[B]),
          setup_call_cleanup(trie_new(Scope),
              ( index_source_classes(Scope,Decls),
                ( once(derive_scoped(Rules,Scope,assignable(Actual,Expected),_)) -> Failed = false
                ; Failed = true ) ), trie_destroy(Scope)),
          format(string(Call),'type Box<T>~n\tBoxed(~s)~nend~n~nfn accept(x: Box<~s>) -> ()~n\t()~nend~n~nfn sample(x: Box<~s>) -> ()~n\taccept(x)~nend~n',
              [Field,BS,AS]),
          format(string(Root),'type Box<T>~n\tBoxed(~s)~nend~n~nfn sample(x: Box<~s>) -> Box<~s>~n\tx~nend~n',
              [Field,AS,BS]),
          forall(member(Source,[Call,Root]),
              ( observe(Observer,Source,Failed,_) -> true
              ; throw(error(generated_variance_mismatch(Field,AS,BS,Source),_)) )) )).

check_propagation_programs(Observer,Rules) :-
    forall(variance_direction(A,AS,B,BS),
        ( Decls = [source_adt(err,['T'],[variant(failed,[parameter(0)])])],
          Error = adt(owner(resolved,err),err,[A]), Target = adt(owner(resolved,err),err,[B]),
          R = adt(builtin,'Result',[int,Error]),
          setup_call_cleanup(trie_new(Scope),
              ( index_source_classes(Scope,Decls),
                ( once(derive_scoped(Rules,Scope,synth(propagate(Target),try(R),int,row([],[])),_)) -> Failed = false
                ; Failed = true ) ), trie_destroy(Scope)),
          format(string(Source),'type Failure<T>~n\tFailed(T)~nend~n~nfn sample(x: Result<Int, Failure<~s>>) -> Result<Int, Failure<~s>>~n\tOk(x?)~nend~n',
              [AS,BS]),
          ( observe(Observer,Source,Failed,_) -> true
          ; throw(error(generated_propagation_mismatch(AS,BS,Source),_)) ) )).

check_projection_programs(Observer,Rules) :-
    forall(member(Raw-TypeText,[adt(builtin,'Result',[int,string])-"Result<Int, String>",int-"Int"]),
        ( ( once(derive(Rules,synth([],try(Raw),T,row([],[])),_)) -> Failed = false
          ; Failed = true ),
          format(string(Source),'fn sample(value: ~s) -> Int~n\tlet payload = value?~n\tpayload~nend~n',[TypeText]),
          ( observe(Observer,Source,Failed,Facts),
            ( Failed == true ; memberchk(node(_,_,try,_,none,T,[]),Facts) ) -> true
          ; throw(error(generated_projection_mismatch(Raw,Source),_)) ) )).

check_literal_propagation_programs(Observer,Rules) :-
    findall(K,derive(Rules,propagation_operand(literal(K),refused),_),Kinds),
    length(Kinds,5),
    forall(member(K,Kinds),
        ( propagation_literal(K,Text),
          format(string(Source),'fn sample() -> Result<Int, String>~n\tlet _ = ~s?~n\tOk(0)~nend~n',[Text]),
          ( observe(Observer,Source,true,Facts), memberchk(signature(F,sample,[],R,[],true),Facts),
            Node = node(F,_,try,_,none,none,[]), memberchk(Node,Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts),
                  check_try(Rules,I,generated,Node,R,true,incompatible_propagation) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_literal_propagation_mismatch(K,Source),_)) ) )).

propagation_literal(K,Text) :- scalar(K,_,Text).
propagation_literal(float,"1.5").
propagation_literal(unit,"()").

% The selected source-less declaration supplies the fixed payloads. A
% changed operand must be refused even if the checker retains the singleton.
check_runtime_constructor_programs(Observer,Rules) :-
    Id = 'RuntimeDiagnostic', V = Id,
    Base = adt(owner(resolved,Id),Id,[]),
    Detail = adt(owner(resolved,'RuntimeDiagnosticDetail'),'RuntimeDiagnosticDetail',[]),
    Self = rigid(ref(owner(resolved,Id),'$self'),'$self'),
    Env = source(Base,descriptor(Id,V,Self,[],[string,string,Detail])),
    once(derive(Rules,synth(Env,construct(V,[string,string,Detail]),Result,row([],[])),_)),
    forall(member(T-Text,[string-'"sample"',bool-false]),
        ( ( once(derive(Rules,check(Env,construct(V,[T,string,Detail]),Base,row([],[])),_)) ->
              Failed = false, Status = contextual
          ; Failed = true, Status = incompatible_payload ),
          format(string(Source),'fn sample(detail: RuntimeDiagnosticDetail) -> RuntimeDiagnostic~n\tRuntimeDiagnostic(~w, "message", detail)~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts), memberchk(runtime_constructor(N,[string,string,_]),Facts),
            memberchk(selected_constructor(N,resolved(Id),Id,V),Facts),
            Node = node(_,N,call,_,_,Wire,[]), memberchk(Node,Facts), observed_type(Wire,Result),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), constructor_node(I,Node,Base,V,Operands),
                  check_constructor(Rules,I,generated,Node,ctor(Base,V,Operands),Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_runtime_constructor_mismatch(T,Source),_)) ) )).

check_contextual_runtime_template_programs(Observer,Rules) :-
    Id = 'DecodeStep', V = 'Decoded',
    Self = rigid(ref(owner(resolved,Id),'$self'),'$self'),
    Binder = rigid(ref(owner(resolved,Id),t),t),
    ByteCount = adt(owner(resolved,'ByteCount'),'ByteCount',[]),
    forall((member(E-Written,[int-"Int",bool-"Bool"]), member(T-Text,[int-"1",bool-"false"])),
        ( Base = adt(owner(resolved,Id),Id,[E]),
          Env = source(Base,descriptor(Id,V,Self,[Binder],[Binder,ByteCount])),
          once(derive(Rules,synth(Env,construct(V,[E,ByteCount]),Result,row([],[])),_)),
          ( once(derive(Rules,check(Env,construct(V,[T,ByteCount]),Base,row([],[])),_)) ->
              Failed = false, Status = contextual
          ; Failed = true, Status = incompatible_payload ),
          format(string(Source),'fn sample(count: ByteCount) -> DecodeStep<~s>~n\tDecodeStep::Decoded(~s, count)~nend~n',[Written,Text]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(selected_constructor(N,resolved(Id),Id,V),Facts),
            Node = node(_,N,call,_,_,Wire,[]), memberchk(Node,Facts),
            ( Failed == true ; observed_type(Wire,Result) ),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), constructor_node(I,Node,Base,V,Operands),
                  check_constructor(Rules,I,generated,Node,ctor(Base,V,Operands),Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_runtime_template_mismatch(E,T,Source),_)) ) )).

check_constructor_alias_programs(Rules) :-
    forall((member(Id,['ByteCount','ByteOffset']),member(T-Text,[int-"1",bool-"false"])),
        ( Base = adt(owner(resolved,Id),Id,[]),
          Self = rigid(ref(owner(resolved,Id),'$self'),'$self'),
          Env = source(Base,descriptor(Id,Id,Self,[],[int])),
          ( once(derive(Rules,check(Env,construct(Id,[T]),Base,row([],[])),_)) ->
                Failed = false, Status = contextual
          ; Failed = true, Status = incompatible_payload ),
          format(string(Source),'fn sample() -> ~a~n\t~a(~s)~nend~n',[Id,Id,Text]),
          ( once(parse_source_text(Source)), generated_project_facts(Source,Facts),
            memberchk(signature(F,sample,[],_,[],Failed),Facts),
            memberchk(root(F,expr,N),Facts), Node = node(F,N,call,_,_,_,[]), memberchk(Node,Facts),
            atom_concat('std::bytes::',Id,Terminal),
            memberchk(selected_constructor_alias(N,Terminal),Facts),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), constructor_node(I,Node,Base,Id,Operands),
                  check_constructor(Rules,I,generated,Node,ctor(Base,Id,Operands),Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_constructor_alias_mismatch(Id,T,Source),_)) ) )).

check_exposed_constructor_programs(Rules) :-
    Id = 'ByteChunk', Base = adt(owner(resolved,Id),Id,[]),
    Self = rigid(ref(owner(resolved,Id),'$self'),'$self'),
    Bytes = adt(builtin,'Vec',[adt(owner(resolved,'Byte'),'Byte',[])]),
    Env = source(Base,descriptor(Id,Id,Self,[],[Bytes])),
    forall(member(Name,['Byte','ByteCount']),
        ( Arg = adt(builtin,'Vec',[adt(owner(resolved,Name),Name,[])]),
          ( once(derive(Rules,check(Env,construct(Id,[Arg]),Base,row([],[])),_)) ->
                Failed = false, Status = contextual
          ; Failed = true, Status = incompatible_payload ),
          format(string(Source),'fn sample(values: Vec<~a>) -> ByteChunk~n\tByteChunk(values)~nend~n',[Name]),
          ( once(parse_source_text(Source)), generated_project_facts(Source,Facts),
            memberchk(signature(F,sample,_,_,[],Failed),Facts), memberchk(root(F,expr,N),Facts),
            Node = node(F,N,call,_,_,_,[]), memberchk(Node,Facts),
            memberchk(exposed_constructor_payloads(N,[Wire]),Facts), observed_type(Wire,Bytes),
            setup_call_cleanup(trie_new(I),
                ( index_calls(I,generated,Facts), constructor_node(I,Node,Base,Id,Args),
                  check_constructor(Rules,I,generated,Node,ctor(Base,Id,Args),Failed,Status) ),
                trie_destroy(I)) -> true
          ; throw(error(generated_exposed_constructor_mismatch(Name,Source),_)) ) )).

generated_project_facts(Source,Facts) :-
    tmp_file(typing_alias,Root),
    setup_call_cleanup(make_directory(Root),
        ( directory_file_path(Root,'app.veln',Path),
          setup_call_cleanup(open(Path,write,File),write(File,Source),close(File)),
          process_create('target/debug/veln-repo-typing-oracle',['--project-facts',Root,'app.veln'],
                         [stdout(pipe(Out)),process(Pid)]),
          setup_call_cleanup(true,
              (read_header(Out),read_fact(Out,source('app.veln',0)),read_body(Out,Facts),
               read_term(Out,end_of_file,[])),
              (close(Out),process_wait(Pid,exit(0)))) ),
        delete_directory_and_contents(Root)).

check_fixed_constructor_programs(Observer,Rules) :-
    forall(variance_direction(A,AS,B,BS),
        ( BoxA = adt(owner(resolved,box),box,[A]),
          Payload = adt(owner(resolved,box),box,[B]),
          Decls = [source_adt(box,['T'],[variant(box,[parameter(0)])])],
          Wrapper = adt(owner(resolved,wrapper),wrapper,[]),
          setup_call_cleanup(trie_new(Scope),
              ( index_source_classes(Scope,Decls),
                ( once(derive_scoped(Rules,Scope,
                    check(source(Wrapper,descriptor(wrapper,wrapped,rigid(wrapper,self),[],[Payload])),
                        construct(wrapped,[BoxA]),Wrapper,row([],[])),_)) -> Failed = false
                ; Failed = true ) ), trie_destroy(Scope)),
          format(string(Source),'type Box<T>~n\tBoxed(T)~nend~n~ntype Wrapper~n\tWrapped(Box<~s>)~nend~n~nfn sample(x: Box<~s>) -> Wrapper~n\tWrapped(x)~nend~n',
              [BS,AS]),
          ( observe(Observer,Source,Failed,_) -> true
          ; throw(error(generated_constructor_variance_mismatch(AS,BS,Source),_)) ) )).

check_nullary_programs(Observer,Rules) :-
    forall(member(Name-Owner,['State'-'State','Other'-'Other']),
        ( Base = adt(owner(resolved,Owner),Owner,[]),
          Target = adt(owner(resolved,'State'),'State',[]),
          Descriptor = descriptor(Owner,'Ready',rigid(Owner,self),[],[]),
          once(derive(Rules,synth(source(Base,Descriptor),construct('Ready',[]),Type,row([],[])),_)),
          ( once(derive(Rules,assignable(Type,Target),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'type State~n\tReady~nend~n~ntype Other~n\tReady~nend~n~nfn sample() -> State~n\t~w::Ready~nend~n',[Name]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(selected_constructor(N,resolved(Owner),Name,'Ready'),Facts),
            memberchk(node(_,N,name(_),[],_,Wire,[]),Facts), observed_type(Wire,Type) -> true
          ; throw(error(generated_nullary_mismatch(Owner,Source),_)) ) )).

check_refined_constructor_programs(Observer,Rules) :-
    Base = adt(owner(resolved,'Box'),'Box',[int]),
    Descriptor = descriptor('Box','Boxed',rigid('Box',self),[rigid('Box','T')],[rigid('Box','T')]),
    Env = source(Base,Descriptor),
    once(derive(Rules,synth(Env,construct('Boxed',[int]),Result,row([],[])),_)),
    forall(member(Value-Text,[int-"1",bool-"false"]),
        ( ( once(derive(Rules,check(Env,construct('Boxed',[Value]),Base,row([],[])),_)) -> Failed = false
          ; Failed = true ),
          format(string(Source),'type Box<T>~n\tBoxed(T)~n\tEmpty~nend~n~nfn sample() -> Box<Int>::Boxed~n\tBoxed(~s)~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(selected_constructor(N,resolved('Box'),'Box','Boxed'),Facts),
            memberchk(node(_,N,call,[_,V],Expected,Actual,[]),Facts),
            observed_type(Expected,Result), observed_type(Actual,Result),
            memberchk(node(_,V,_,[],int,Value,[]),Facts) -> true
          ; throw(error(generated_refined_constructor_mismatch(Value,Source),_)) ) )).

% Vary the operand in an unannotated initializer. The result is derived
% before consulting the compiler and is not used to identify the declaration.
check_inferred_constructor_programs(Observer,Rules) :-
    forall(member(T-Text,[int-"42",bool-"false",string-"\"text\""]),
        ( once(derive(Rules,inferred_constructor(builtin('Some'),[T],Result),_)),
          format(string(Source),'fn sample() -> ()~n\tlet some = Some(~s)~n\t()~nend~n',[Text]),
          ( observe(Observer,Source,false,Facts),
            memberchk(selected_constructor(N,builtin,'Option','Some'),Facts),
            memberchk(node(_,N,call,_,none,Wire,[]),Facts), observed_type(Wire,Result) -> true
          ; throw(error(generated_inferred_constructor_mismatch(T,Source),_)) ) )),
    forall(member(Complete-Tags-Mask-Syntax,[yes-['Here']-[yes]-"",no-['Here','There']-[yes,no]-"\tThere\n"]),
        ( Base = adt(owner(resolved,'Shape'),'Shape',[]),
          once(derive(Rules,source_join(Base,Tags,[Mask],Contribution),_)),
          once(derive(Rules,inferred_constructor(builtin('Some'),[Contribution],Result),_)),
          format(string(Source),'type Shape~n\tHere(Int)~n~send~n~nfn sample() -> ()~n\tlet some = Some(Here(5))~n\t()~nend~n',[Syntax]),
          ( observe(Observer,Source,false,Facts),
            memberchk(selected_constructor(N,builtin,'Option','Some'),Facts),
            memberchk(node(F,N,call,[_,P],none,Wire,[]),Facts), observed_type(Wire,Result),
            memberchk(node(F,P,call,_,none,Operand,[]),Facts), observed_type(Operand,singleton(Base,'Here')) -> true
          ; throw(error(generated_constructor_contribution_mismatch(Complete,Source),_)) ) )).

check_qualified_pattern_programs(Observer,Rules) :-
    forall(member(A-B-Written-Payload,[int-string-"Int, String"-"String",string-int-"String, Int"-"Int"]),
        ( Owner = 'Parcel', Base = adt(owner(resolved,Owner),Owner,[A,B]),
          K1 = rigid(ref(owner(resolved,Owner),'A'),'A'), K2 = rigid(ref(owner(resolved,Owner),'B'),'B'),
          Self = rigid(ref(owner(resolved,Owner),'$self'),'$self'),
          once(derive(Rules,source_payloads(Base,'Pack',descriptor(Owner,'Pack',Self,[K1,K2],[K2]),[T]),_)),
          format(string(Source),'type Parcel<A, B>~n\tPack(B)~n\tEmpty~nend~n~nfn sample(input: Parcel<~s>, fallback: ~s) -> ~s~n\tmatch input~n\t\tParcel::Pack(payload) => payload~n\t\t_ => fallback~n\tend~nend~n',[Written,Payload,Payload]),
          ( observe(Observer,Source,false,Facts), memberchk(selected_pattern(M,Arm,[],Owner,'Pack'),Facts),
            memberchk(arm(M,Arm,variant(['Parcel','Pack'],[binding(Key,payload)])),Facts),
            memberchk(node(F,Arm,local(Key,payload),[],_,Wire,[]),Facts), observed_type(Wire,T),
            memberchk(match_binding(F,Key,Binding),Facts), observed_type(Binding,T) -> true
          ; throw(error(generated_qualified_pattern_mismatch(Written,Source),_)) ),
          check_nested_qualified_patterns(Observer,Rules,Base,Self,[K1,K2],K2,Written,Payload) )).

check_nested_qualified_patterns(Observer,Rules,Base,Self,Binders,Field,Written,Payload) :-
    forall(member(Selected,['Parcel','Namesake']),
        ( Descriptor = descriptor(Selected,'Pack',Self,Binders,[Field]),
          ( once(derive(Rules,source_payloads(Base,'Pack',Descriptor,[T]),_)) -> Rejected = false
          ; Rejected = true ),
          format(string(Source),'type Parcel<A, B>~n\tPack(B)~n\tEmpty~nend~n~ntype Namesake~n\tPack(Bool)~nend~n~nfn sample(input: Option<{ item : Parcel<~s> }>, fallback: ~s) -> ~s~n\tmatch input~n\t\tSome({ item: ~w::Pack(payload) }) => payload~n\t\t_ => fallback~n\tend~nend~n',
                 [Written,Payload,Payload,Selected]),
          ( observe(Observer,Source,Rejected,Facts),
            nested_pattern_observation(Rejected,Facts,T) -> true
          ; throw(error(generated_nested_qualified_pattern_mismatch(Written,Selected,Source),_)) ) )).

nested_pattern_observation(true,Facts,_) :-
    \+ memberchk(selected_pattern(_,_,_,_,_),Facts), \+ memberchk(match_binding(_,_,_),Facts).
nested_pattern_observation(false,Facts,T) :-
    memberchk(selected_pattern(_,Arm,[payload(0),field(item)],'Parcel','Pack'),Facts),
    memberchk(node(F,Arm,local(Key,payload),[],_,Wire,[]),Facts), observed_type(Wire,T),
    memberchk(match_binding(F,Key,Binding),Facts), observed_type(Binding,T).

check_schema_decoder_programs(Observer,Rules) :-
    forall((member(Format-Clause-Field,[binary-"\tformat binary\n\n"-"uint8",neutral-"\n"-"Int"]),
            decoder_operand(Format,A,Input)),
        ( Record = record([tag-int]),
          once(derive(Rules,schema_signature(decoder(Format,Record),decode_helper,[P],R),_)),
          Row = row([],[]),
          ( once(derive(Rules,synth(direct(wire,[P],R,Row),call(wire,[arg(A,accepted)]),R,Row),_)) ->
              Admitted = true, Failed = false
          ; Admitted = false, Failed = true ),
          format(string(Source),'schema Wire~n~s\ttag: ~s~nend~n~nfn sample(input: ~s) -> Result<{ tag : Int }, String>~n\tbyte_decode_wire(input)~nend~n',
                 [Clause,Field,Input]),
          ( observe(Observer,Source,Failed,Facts), memberchk(schema_callable(N,'Wire',decode,Format,Record),Facts),
            memberchk(decision(N,byte_decode_wire,none,true,Admitted,[evidence(Arg,accepted)]),Facts),
            memberchk(node(F,N,call,_,_,Wire,[]),Facts), observed_type(Wire,R),
            memberchk(node(F,Arg,local(_,input),[],Expected,Actual,[]),Facts),
            observed_type(Expected,P), observed_type(Actual,A) -> true
          ; throw(error(generated_schema_decoder_mismatch(Format,A,Source),_)) ) )).

decoder_operand(binary,adt(owner(resolved,'ByteView'),'ByteView',[]),"ByteView").
decoder_operand(binary,int,"Int").
decoder_operand(neutral,record([tag-int]),"{ tag : Int }").
decoder_operand(neutral,record([tag-bool]),"{ tag : Bool }").

check_schema_step_programs(Observer,Rules) :-
    Record = record([tag-int]), Shape = binary_decode(Record),
    once(derive(Rules,schema_signature(Shape,decode,[P,Q],R),_)),
    forall((member(A-First,[P-"ByteView",int-"Int",Q-"ByteOffset"]),
            member(B-Second,[Q-"ByteOffset",int-"Int",P-"ByteView"])),
        ( ( once(derive(Rules,schema_admission(Shape,[A,B],R),_)) -> Failed = false
          ; Failed = true ), schema_decision(Failed,Admitted),
          format(string(Source),'schema Wire~n\tformat binary~n~n\ttag: uint8~nend~n~nfn sample(view: ~s, offset: ~s) -> DecodeStep<{ tag : Int }>~n\tbyte_decode_step_wire(view, offset)~nend~n',[First,Second]),
          ( observe(Observer,Source,Failed,Facts), memberchk(schema_callable(N,'Wire',step,binary,Record),Facts),
            memberchk(node(F,N,call,[_,View,Offset],_,Wire,[]),Facts), observed_type(Wire,R),
            memberchk(decision(N,byte_decode_step_wire,none,true,Admitted,_),Facts),
            memberchk(node(F,View,local(_,view),[],E,T,[]),Facts),
            memberchk(node(F,Offset,local(_,offset),[],E2,T2,[]),Facts),
            maplist(observed_type,[E,T,E2,T2],[P,A,Q,B]) -> true
          ; throw(error(generated_schema_step_mismatch(A,B,Source),_)) ) )).

check_schema_validator_programs(Observer,Rules) :-
    State = adt(owner(resolved,'State'),'State',[]),
    Erased = record([state-State]), Refined = record([state-singleton(State,'Ready')]),
    Shape = refined_validate(Erased,Refined),
    once(derive(Rules,schema_signature(Shape,validate,[Erased,Q],R),_)),
    forall((member(A-Field,[State-"State",int-"Int",singleton(State,'Ready')-"State::Ready"]),
            member(B-Base,[Q-"ByteOffset",int-"Int"])),
        ( ( once(derive(Rules,schema_admission(Shape,[record([state-A]),B],R),_)) -> Failed = false
          ; Failed = true ), schema_decision(Failed,Admitted),
          format(string(Source),'type State~n\tReady~n\tClosed~nend~n~nschema Packet~n~n\tstate: State::Ready~nend~n~nfn sample(input: { state : ~s }, offset: ~s) -> Result<{ state : State::Ready }, DecodeError>~n\tvalidate_runtime_packet(input, offset)~nend~n',[Field,Base]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(schema_callable(N,'Packet',validate,neutral,ObservedShape),Facts),
            ObservedShape = refined_validate(ObservedErased,ObservedRefined),
            observed_type(ObservedErased,Erased), observed_type(ObservedRefined,Refined),
            memberchk(node(F,N,call,[_,Input,Offset],_,Wire,[]),Facts), observed_type(Wire,R),
            memberchk(decision(N,validate_runtime_packet,none,true,Admitted,_),Facts),
            memberchk(node(F,Input,local(_,input),[],E,T,[]),Facts),
            memberchk(node(F,Offset,local(_,offset),[],E2,T2,[]),Facts),
            maplist(observed_type,[E,T,E2,T2],[Erased,record([state-A]),Q,B]) -> true
          ; throw(error(generated_schema_validator_mismatch(A,B,Source),_)) ) )).

check_schema_encoder_programs(Observer,Rules) :-
    forall((encoder_declaration(Format,Clause,Field,Record,Kind,Return),
            member(A-Input,[record([tag-int])-"{ tag : Int }",record([tag-bool])-"{ tag : Bool }"])),
        ( Record = record([tag-int]),
          once(derive(Rules,schema_signature(Kind,encode,[P],R),_)),
          Row = row([],[]),
          ( once(derive(Rules,synth(direct(wire,[P],R,Row),call(wire,[arg(A,accepted)]),R,Row),_)) ->
              Admitted = true, Failed = false
          ; Admitted = false, Failed = true ),
          format(string(Source),'schema Wire~n~s\ttag: ~s~nend~n~nfn sample(input: ~s) -> ~s~n\tbyte_encode_wire(input)~nend~n',
                 [Clause,Field,Input,Return]),
          ( observe(Observer,Source,Failed,Facts), memberchk(schema_callable(N,'Wire',encode,Format,Record),Facts),
            memberchk(decision(N,byte_encode_wire,none,true,Admitted,[evidence(Arg,accepted)]),Facts),
            memberchk(node(F,N,call,_,_,Wire,[]),Facts), observed_type(Wire,R),
            memberchk(node(F,Arg,local(_,input),[],Expected,Actual,[]),Facts),
            observed_type(Expected,P), observed_type(Actual,A) -> true
          ; throw(error(generated_schema_encoder_mismatch(Format,A,Source),_)) ) )).

encoder_declaration(binary,"\tformat binary\n\n","uint8",Record,binary_encode(Record),"Result<ByteChunk, EncodeError>").
encoder_declaration(neutral,"\n","Int",Record,neutral_encode(Record),"Result<{ tag : Int }, String>").

% The fixed schema declaration supplies the record. Vary the type of the
% operand independently of the written result and compare both decisions.
check_schema_programs(Observer,Rules) :-
    forall(schema_probe(Type,Text),
        ( Record = record([tag-int]), Shape = binary_encode(Record),
          once(derive(Rules,schema_signature(Shape,encode,[Record],Result),_)),
          ( once(derive(Rules,schema_admission(Shape,[record([tag-Type])],Result),_)) -> Failed = false
          ; Failed = true ),
          format(string(Source),'schema Wire~n\tformat binary~n~n\ttag: uint8~nend~n~nfn sample(value: { tag : ~s }) -> Result<ByteChunk, EncodeError>~n\tencode Wire from value~nend~n',[Text]),
          ( observe(Observer,Source,Failed,Facts),
            memberchk(schema_operation(N,'Wire',Shape,Accepted),Facts),
            schema_decision(Failed,Accepted), memberchk(node(_,N,encode,_,_,Wire,_),Facts),
            observed_type(Wire,Result) -> true
          ; throw(error(generated_schema_mismatch(Type,Source),_)) ) )).

schema_probe(int,"Int").
schema_probe(bool,"Bool").
schema_decision(true,false).
schema_decision(false,true).

check_fixed_reference_programs(Observer,Rules) :-
    Callable = fn([],none,int,row([],[])),
    once(derive(Rules,synth(declared(pick,Callable),reference(pick),Callable,row([],[])),_)),
    forall(member(Expected-Syntax,[Callable-"fn() -> Int",fn([],none,bool,row([],[]))-"fn() -> Bool"]),
        ( ( once(derive(Rules,assignable(Callable,Expected),_)) -> Failed = false ; Failed = true ),
          format(string(Source),'fn pick() -> Int~n\t1~nend~n~nfn example() -> ~s~n\tpick~nend~n',[Syntax]),
          ( observe(Observer,Source,Failed,Facts), member(root(F,expr,N),Facts),
            Node = node(F,N,name([pick]),[],Wire,_,[]), memberchk(Node,Facts),
            observed_type(Wire,Expected), memberchk(reference(N,D),Facts),
            setup_call_cleanup(trie_new(I),
              ( index_calls(I,generated,Facts), check_reference(Rules,I,generated,D,return_root,Node,synthesized) ),
              trie_destroy(I)) -> true
          ; throw(error(generated_fixed_reference_mismatch(Failed,Source),_)) ) )).

check_value_variance_programs(Observer,Rules) :-
    forall(variance_direction(A,AS,B,BS),
        ( BoxA = adt(owner(resolved,box),box,[A]), BoxB = adt(owner(resolved,box),box,[B]),
          Type = fn([int,BoxA],none,BoxA,row([],[])), Expected = fn([int,BoxA],none,BoxB,row([],[])),
          Decl = [source_adt(box,['T'],[variant(box,[parameter(0)])])],
          Binder = rigid(ref(owner(resolved,keep),'T'),'T'),
          Goal = check(selected(scheme(keep,[Binder],[Binder,BoxA],BoxA,row([],[])),Type),
                       reference(keep,[int]),Expected,row([],[])),
          setup_call_cleanup(trie_new(Scope),
              ( index_source_classes(Scope,Decl),
                ( once(derive_scoped(Rules,Scope,Goal,_)) -> Failed = false ; Failed = true ) ),
              trie_destroy(Scope)),
          format(string(Source),'type Box<T>~n\tBoxed(T)~nend~n~nfn keep<T>(tag: T, value: Box<~s>) -> Box<~s>~n\tvalue~nend~n~nfn sample() -> ()~n\tlet f: fn(Int, Box<~s>) -> Box<~s> = keep~n\t()~nend~n',
              [AS,AS,AS,BS]),
          ( observe(Observer,Source,Failed,_) -> true
          ; throw(error(generated_function_value_variance_mismatch(AS,BS,Source),_)) ) )).

variance_probe("T",[parameter(0)]).
variance_probe("fn(T) -> ()",[fn([parameter(0)],none,unit,effects([]))]).
variance_direction(record([x-int,y-bool]),"{ x : Int, y : Bool }",record([x-int]),"{ x : Int }").
variance_direction(record([x-int]),"{ x : Int }",record([x-int,y-bool]),"{ x : Int, y : Bool }").

literal_rule(rule(_,synth(_,literal(_),_,_),_)).
scalar(int,"Int","42").
scalar(string,"String","\"ok\"").
scalar(bool,"Bool","true").

level(Observer,Rules,Seed,N,Literals) :-
    length(Steps,N),
    forall(maplist(choice([field,explicit,inferred]),Steps),
        ( random_member(T-E,Literals),
          run_case(Observer,Rules,Seed,scalar(T,E),Steps) )),
    forall(maplist(choice([alias,select,destructure]),Steps),
        run_case(Observer,Rules,Seed,private,Steps)),
    ( N > 0 -> length(Chain,N), maplist(=(wrapper),Chain), run_case(Observer,Rules,Seed,wrappers,Chain) ; true ),
    ( between(1,2,N) ->
        forall(maplist(choice([block,conditional,arm]),Steps),
            run_case(Observer,Rules,Seed,private,Steps)),
        Patterns = [some,ok,err,head,nested],
        append(Patterns,[success,alias,select,destructure,block,conditional,arm],Choices),
        forall((maplist(choice(Choices),Steps),once((member(K,Steps),memberchk(K,[success|Patterns])))),
            run_case(Observer,Rules,Seed,private,Steps))
    ; true ).

choice(Options,Step) :- random_permutation(Options,Order), member(Step,Order).

run_case(Observer,Rules,Seed,Family,Steps) :-
    ( failure(Observer,Rules,Family,Steps,Kind,_) ->
        once((subsequence(Steps,Small),failure(Observer,Rules,Family,Small,Kind,Source))),
        format(user_error,'Generated ~w mismatch (seed ~d, ~p). Compare this reduced source with types.md and the model before correcting the compiler or rule:~n~s~n',[Kind,Seed,Small,Source]),
        throw(error(generated_mismatch(Seed,Family,Small,Kind),_))
    ; true ).

% Increasing size, including the original, so a different failure cannot
% replace the one being minimized.
subsequence(Steps,Small) :- length(Steps,N), between(0,N,M), length(Small,M), keep(Steps,Small).
keep(_,[]).
keep([X|Xs],[X|Ys]) :- keep(Xs,Ys).
keep([_|Xs],Ys) :- Ys = [_|_], keep(Xs,Ys).

failure(Observer,Rules,scalar(T,E),Steps,Kind,Source) :-
    ( Kind = acceptance, Leaf = E, Expected = false
    ; Kind = mutation, once((scalar(Other,_,_),Other \== T)), Leaf = literal(Other), Expected = true ),
    scalar(T,Type,_), Leaf = literal(L), scalar(L,_,Value),
    foldl(render(Type),Steps,Value,Expression),
    format(string(Source),'fn ident<T>(x: T) -> T~n\tx~nend~n~nfn sample() -> ()~n\tlet result = ~s~n\tlet checked: ~s = result~n\t()~nend~n',[Expression,Type]),
    ( once(typed(Rules,Steps,Leaf,T)) -> Model = false ; Model = true ),
    ( Model \== Expected -> true
    ; \+ (observe(Observer,Source,Model,Facts), ( Model == true -> true ; sample(Facts,T) )) ).
failure(Observer,Rules,private,Steps,Kind,Source) :-
    foldl(carry,Steps,state(0,"","renamed<Int, Missing>(42)",[]),state(_,Lines,Arg,Path)),
    private_source(Steps,Lines,Arg,normal,normal,Original),
    E = evidence([],int,rejected),
    ( \+ foldl(transport(Rules),Path,E,E) -> Kind = transport, Source = Original
    ; derive(Rules,constraint(E,_),_) -> Kind = constraint, Source = Original
    ; private_source(Steps,Lines,Arg,normal,alone,Only),
      \+ excluded(Observer,Rules,Only) -> Kind = rejected_only, Source = Only
    ; observe(Observer,Original,true,Base), relay(Base,normal,Decisions) ->
        Kind = permutation,
        member(Decl-Calls,[normal-reversed,reversed-normal,reversed-reversed]),
        private_source(Steps,Lines,Arg,Decl,Calls,Changed),
        \+ (observe(Observer,Changed,true,Other),relay(Other,Calls,Decisions)),
        format(string(Source),'~s~nPermuted:~n~s',[Original,Changed])
    ; Kind = evidence, Source = Original ).
failure(Observer,Rules,wrappers,Steps,Kind,Source) :-
    Steps = [_|_], length(Steps,N),
    member(Calls-Status,[alone-excluded,normal-supported]),
    wrapper_source(N,normal,Calls,Original),
    ( wrapper_observation(Observer,Rules,Original,N,Calls,Status,Expected) ->
        Kind = wrapper_order(Calls),
        ( Decl = reversed, Order = Calls
        ; Calls == normal, member(Decl,[normal,reversed]), Order = reversed ),
        wrapper_source(N,Decl,Order,Changed),
        \+ wrapper_observation(Observer,Rules,Changed,N,Order,Status,Expected),
        format(string(Source),'~s~nPermuted:~n~s',[Original,Changed])
    ; Kind = wrapper_slots(Calls), Source = Original ).

wrapper_source(N,Decl,Calls,Source) :-
    numlist(1,N,Ids), maplist(wrapper_definition,Ids,Wrappers),
    private_declarations(Producer,Relay),
    append([Producer,Relay],Wrappers,Definitions),
    ( Decl == reversed -> reverse(Definitions,Ordered) ; Ordered = Definitions ),
    format(string(Bad),'\trelay(wrap~d())~n',[N]), order(Calls,Bad,"\trelay(\"ok\")\n",Uses),
    atomics_to_string(Ordered,Defs),
    format(string(Source),'~sfn run() -> ()~n~s\t()~nend~n',[Defs,Uses]).

wrapper_definition(I,Def) :-
    ( I =:= 1 -> Body = "renamed<Int, Missing>(42)"
    ; Prev is I-1, format(string(Body),'wrap~d()',[Prev]) ),
    format(string(Def),'fn wrap~d()~n\t~s~nend~n~n',[I,Body]).

wrapper_observation(Observer,Rules,Source,N,Order,Status,Decisions) :-
    observe(Observer,Source,true,Facts), Count is N+2, length(Slots,Count),
    catch(private_statuses(Rules,Facts,Slots),error(invalid_certificate(_,_,_),_),fail),
    maplist(=(Status),Slots),
    relay_calls(Facts,Order,Decisions).

excluded(Observer,Rules,Only) :-
    observe(Observer,Only,true,Facts),
    memberchk(signature(_,relay,[param(_,value,false,none)],none,[],_),Facts),
    private_statuses(Rules,Facts,[excluded,excluded]).

private_statuses(Rules,Facts,Slots) :-
    setup_call_cleanup(trie_new(I),
        ( index_calls(I,generated,Facts), private_slots(Rules,I,generated,Facts,Slots) ),
        trie_destroy(I)).

typed(Rules,Steps,Leaf,T) :-
    derive(Rules,synth([],Leaf,Initial,row([],[])),_),
    foldl(step(Rules,T),Steps,Initial,Result),
    derive(Rules,check(bound(output,Result),local(output),T,row([],[])),_).

step(R,_,field,A,B) :-
    derive(R,synth([],fields([value-A]),Record,row([],[])),_),
    derive(R,synth(Record,field(value),B,row([],[])),_).
step(R,T,explicit,A,B) :- identity(R,T,A,B).
step(R,_,inferred,A,B) :- identity(R,A,A,B).
identity(R,X,A,B) :-
    Binder = rigid(sample,'T'),
    derive(R,instantiate(Binder,X,Binder,P),_),
    derive(R,synth(direct(1,[P],P),call(1,[arg(A,accepted)]),B,row([],[])),_).

render(_,field,X,Y) :- format(string(Y),'{ value: ~s }.value',[X]).
render(T,explicit,X,Y) :- format(string(Y),'ident<~s>(~s)',[T,X]).
render(_,inferred,X,Y) :- format(string(Y),'ident(~s)',[X]).

sample(Facts,T) :-
    memberchk(signature(F,sample,[],unit,[],false),Facts),
    memberchk(root(F,let(binding(_,result),none),N),Facts),
    memberchk(node(F,N,_,_,none,T,[]),Facts).

carry(Kind,state(N,Lines,X,Before),state(M,More,Y,After)) :-
    M is N+1, format(string(Y),'v~d',[M]),
    carrier(Kind,X,Y,Line,Path), string_concat(Lines,Line,More),
    append(Before,Path,After).
transport(R,Kind,E,F) :- derive(R,transport(Kind,E,F),_).
% The wildcard also returns the refused input. Neither arm may introduce
% a clean caller, even when a different position contains a literal.
projection(some,"Option<Int>","Some(~s)","Some(x)",[pack(some)],[unpack(some)]).
projection(ok,"Result<Int, String>","Ok(~s)","Ok(x)",[ok],[unpack(ok)]).
projection(err,"Result<String, Int>","Err(~s)","Err(x)",[err],[unpack(err)]).
projection(head,"List<Int>","Cons(~s, Cons(42, Nil))","Cons(x, _)",[pack(head)],[unpack(head)]).
projection(nested,"List<Int>","Cons(42, Cons(~s, Nil))","Cons(_, Cons(x, _))",
           [pack(head),pack(tail)],[unpack(tail),unpack(head)]).

carrier(K,X,Y,Line,Path) :-
    projection(K,T,Ctor,Pattern,Build,Select), format(string(V),Ctor,[X]),
    append([Build,[alias],Select,[match_binding,arm,alias]],Path),
    format(string(Line),'\tlet r~s: ~s = ~s~n\tlet ~s = match r~s~n\t\t~s => x~n\t\t_ => ~s~n\tend~n',
           [Y,T,V,Y,Y,Pattern,X]).
carrier(success,X,Y,Line,[ok,alias,try,alias]) :-
    format(string(Line),'\tlet r~s: Result<Int, String> = Ok(~s)~n\tlet ~s = r~s?~n',[Y,X,Y,Y]).
carrier(block,X,Y,Line,[block,alias]) :-
    format(string(Line),'\tlet ~s = begin\n\t\t~s\n\tend~n',[Y,X]).
carrier(conditional,X,Y,Line,[conditional,alias]) :-
    format(string(Line),'\tlet ~s = if true\n\t\t~s\n\telse\n\t\t~s\n\tend~n',[Y,X,X]).
carrier(arm,X,Y,Line,[arm,alias]) :-
    format(string(Line),'\tlet ~s = match 1\n\t\t1 => ~s\n\t\t_ => ~s\n\tend~n',[Y,X,X]).
carrier(alias,X,Y,Line,[alias]) :- format(string(Line),'\tlet ~s = ~s~n',[Y,X]).
carrier(select,X,Y,Line,[member(bad),select(bad),alias]) :-
    format(string(Line),'\tlet ~s = { bad: ~s, good: "ok" }.bad~n',[Y,X]).
carrier(destructure,X,Y,Line,[member(bad),select(bad),destructure]) :-
    format(string(Line),'\tlet { bad: ~s } = { bad: ~s, good: "ok" }~n',[Y,X]).

private_declarations(Producer,Relay) :-
    Producer = "fn renamed<T, U>(x: T) -> T\n\tx\nend\n\n",
    Relay = "fn relay(value)\n\tvalue\nend\n\n".

private_source(Steps,Lines,Arg,Decl,Calls,Source) :-
    private_declarations(Producer,Relay),
    order(Decl,Producer,Relay,Defs),
    format(string(Bad),'\trelay(~s)~n',[Arg]), order(Calls,Bad,"\trelay(\"ok\")\n",Uses),
    ( memberchk(success,Steps) -> Return = "Result<(), String>", Tail = "Ok(())"
    ; Return = "()", Tail = "()" ),
    format(string(Source),'~sfn run() -> ~s~n~s~s\t~s~nend~n',[Defs,Return,Lines,Uses,Tail]).
order(alone,A,_,A).
order(normal,A,B,C) :- string_concat(A,B,C).
order(reversed,A,B,C) :- string_concat(B,A,C).

% Match the two calls by their known permutation, not by sorting decisions:
% swapping the status of the producer and the clean input must fail.
relay(Facts,Order,Decisions) :-
    memberchk(signature(_,relay,[param(_,value,false,string)],string,[],false),Facts),
    relay_calls(Facts,Order,Decisions),
    Decisions = decisions(call(true,false,rejected,_,_,_,_),call(true,true,accepted,_,string,string,[]),_).

relay_calls(Facts,Order,decisions(Bad,Clean,Producer)) :-
    memberchk(signature(F,relay,_,_,_,_),Facts),
    memberchk(signature(P,renamed,_,_,_,_),Facts),
    findall(call(Arity,Ok,Status,Expected,Actual,Result,Effects),
        ( member(decision(N,relay,some(F),Arity,Ok,[evidence(A,Status)]),Facts),
          memberchk(node(_,N,call,[_,A],_,Result,Effects),Facts),
          memberchk(node(_,A,_,_,Expected,Actual,_),Facts) ),Calls),
    ( Order == alone -> Calls = [Bad], Clean = none
    ; Order == normal -> Calls = [Bad,Clean] ; Calls = [Clean,Bad] ),
    memberchk(decision(_,renamed,some(P),ArityP,OkP,[evidence(_,StatusP)]),Facts),
    Producer = call(ArityP,OkP,StatusP).

observe(observer(In,Out),Source,Rejected,Facts) :-
    once(parse_source_text(Source)),
    format(In,'~s~c',[Source,0]), flush_output(In),
    read_term(Out,Status,[]),
    ( Status == end_of_file -> throw(error(generated_observer_closed,_)) ; true ),
    read_header(Out), read_fact(Out,source('stdin.veln',0)),
    read_body(Out,Facts), Status == rejected(Rejected).

read_body(Stream,Facts) :-
    read_fact(Stream,Fact),
    ( Fact == end_source -> Facts = [] ; Facts = [Fact|Rest], read_body(Stream,Rest) ).
