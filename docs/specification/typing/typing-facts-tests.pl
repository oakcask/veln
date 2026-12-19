:- use_module('typing-facts-v57.pl').
:- use_module(library(plunit)).
:- use_module(library(process)).

module_facts(Source, Facts) :-
    process_create('target/debug/veln-repo-typing-oracle', ['--facts'],
                   [stdin(pipe(In)), stdout(pipe(Out)), process(Pid)]),
    setup_call_cleanup(true,
        ( setup_call_cleanup(true, write(In, Source), close(In)),
          read_header(Out), read_fact(Out,source('stdin.veln',0)),
          module_body(Out,Facts),
          read_term(Out,end_of_file,[]) ),
        (close(Out), process_wait(Pid,exit(0)))).

project_facts(Facts) :- project_sources(['app.veln'],[Facts]).

project_sources(Paths,Batches) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/imports',Paths,Batches).

project_sources(Root,Paths,Batches) :-
    append(['--project-facts',Root],Paths,Args),
    process_create('target/debug/veln-repo-typing-oracle',Args,
                   [stdout(pipe(Out)), process(Pid)]),
    setup_call_cleanup(true,
        ( read_header(Out), maplist(project_source(Out),Paths,Batches),
          read_term(Out,end_of_file,[]) ),
        (close(Out), process_wait(Pid,exit(0)))).

project_source(Out,Path,Facts) :- read_fact(Out,source(Path,0)), module_body(Out,Facts).

module_body(Out,Facts) :-
    read_fact(Out,Fact),
    ( Fact == end_source -> Facts = []
    ; Facts = [Fact|Rest], module_body(Out,Rest) ).

schema_operation_facts(Facts) :-
    module_facts("schema Wire\n  format binary\n  tag: UInt8\nend\nschema Plain\n  value: Int\nend\ntype State\n  Ready\n  Closed\nend\nschema Refined\n  state: State::Ready\nend\nfn decode_it(view: ByteView, base: ByteOffset) -> DecodeStep<{tag: Int}>\n  decode Wire from view at base\nend\nfn encode_it(value: {tag: Int}) -> Result<ByteChunk, EncodeError>\n  encode Wire from value\nend\nfn neutral(value: {value: Int}) -> Result<{value: Int}, String>\n  encode Plain from value\nend\nfn validate_it(value: {state: State}, base: ByteOffset) -> Result<{state: State::Ready}, DecodeError>\n  validate Refined from value at base\nend\nfn wrong(view: ByteView) -> DecodeStep<{tag: Int}>\n  decode Wire from view at 0\nend\nfn unknown(view: ByteView, base: ByteOffset) -> DecodeStep<{tag: Int}>\n  decode Absent from view at base\nend\nfn bad_encode(value: {tag: Bool}) -> Result<ByteChunk, EncodeError>\n  encode Wire from value\nend\nfn bad_validate(value: {state: Int}, base: ByteOffset) -> Result<{state: State::Ready}, DecodeError>\n  validate Refined from value at base\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

committed_match_facts(Facts,Caller,Before,After) :-
    module_facts("fn consume<T>(size: Int, value: T) -> T\n value\nend\nfn caller(value: Option<Int>) -> ()\n let before = match value\n Some(first) => first\n None => 0\n end\n let bad = consume<Int>(match value\n Some(rolled_back) => rolled_back\n None => 0\n end, \"wrong\")\n let after = match value\n Some(last) => last\n None => 0\n end\n ()\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(signature(Caller,caller,_,unit,[],true),Facts),
    memberchk(arm(_,_,variant(['Some'],[binding(Before,first)])),Facts),
    memberchk(arm(_,_,variant(['Some'],[binding(Rejected,rolled_back)])),Facts),
    memberchk(arm(_,_,variant(['Some'],[binding(After,last)])),Facts),
    findall(Key-T,member(match_binding(Caller,Key,T),Facts),Committed),
    assertion(Committed == [Before-int,After-int]),
    assertion(\+ memberchk(Rejected-_,Committed)).

handler_clause_facts(Facts) :-
    module_facts("effect Sample\n value(x: Int) -> Int\nend\nhandler good() for Sample\n value(x) => 1\nend\nhandler wrong_result() for Sample\n value(x) => false\nend\nhandler wrong_arity() for Sample\n value() => 7\nend\nhandler unknown() for Sample\n absent(x) => 8\nend\n",Facts).

clause_parameter_facts(Facts) :-
    module_facts("effect Sample\n value(x: Int) -> Int\nend\nhandler good(x: Bool, saved: Int) for Sample\n value(x) => if x > 0\n  saved\n else\n  x\n end\nend\nhandler wrong(x: Bool) for Sample\n value(b) => x\nend\nfn anchor() -> Int\n 1\nend\n",Facts).

clause_match_facts(Facts,F,Key,Read) :-
    module_facts("effect Sample\n value(input: Option<Int>) -> Int\nend\nfn consume<T>(value: T, size: Int) -> T\n value\nend\nhandler sample() for Sample\n value(input) => begin\n  let before = match input\n   Some(kept) => kept\n   None => 0\n  end\n  consume<Int>(match input\n   Some(discarded) => discarded\n   None => 0\n  end, false)\n  before\n end\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n", Facts),
    memberchk(handler_clause(F,'Sample',value,_,int,true),Facts),
    memberchk(arm(_,Read,variant(['Some'],[binding(Key,kept)])),Facts),
    memberchk(arm(_,_,variant(['Some'],[binding(Discarded,discarded)])),Facts),
    findall(K-T,member(match_binding(F,K,T),Facts),Bindings),
    assertion(Bindings == [Key-int]), assertion(\+ memberchk(Discarded-_,Bindings)).

initializer_facts(Facts) :-
    module_facts("let positive: Int = 7\nlet good: Int = -7\nlet wrong: Int = false\nlet rec: {item: Int} = {item: 3}\nlet alias: Int = good\nlet absent: Missing = 3\nlet dict: Dict<Int, Int> = {}\n", Facts).

:- begin_tests(typing_facts).

test(version, [throws(error(domain_error(typing_facts_version,_),_))]) :-
    setup_call_cleanup(open_string("typing_facts(56).", S), read_header(S), close(S)).

test(bad_fact, [forall(member(Text, ["fact(source_adt(a,[],[])).",
        "fact(source_adt(a,[x,x],[variant(b,[])])).", "fact(source_adt(a,[],[variant(b,[]),variant(b,[])])).",
        "fact(source_adt(a,[x],[variant(b,[adt(builtin,box,[parameter(1)])])])).",
        "fact(source_adt(a,[],[variant(b,[parameter(0)])])).", "fact(node(1,2,int,[],int,parameter(0),[])).",
        "fact(node(1,2,int,[],int,int)).",
        "fact(node(1,2,int,[],int,int,[],unexpected)).", "fact(node(1,2,int,[],int,_,[])).",
        "fact(handler_clause(1,'',operation,[],int,false)).",
        "fact(handler_clause(1,effect,operation,[],none,false)).",
        "fact(handler_clause(1,effect,operation,[param(k,x,true,int)],int,false)).",
        "fact(module_value_reference(1,ref(owner(p,m),''))).",
        "fact(published_module_value(ref(owner(p,m),x),none)).", "fact(module_value_reference(-1,ref(owner(p,m),x))).",
        "fact(module_initializer(1,none,false)).", "fact(module_initializer(1,int,none)).",
        "fact(signature(1,f,[],int,false,[])).", "fact(signature(1,f,[param(x,false,int)],int,[],false)).",
        "fact(external_signature(1,'',f,[],int,[])).",
        "fact(declared_nominal_row(1,[stdio],[])).", "fact(declared_nominal_row(1,[unresolved],[a])).",
        "fact(declared_nominal_row(1,[],[stdio])).", "fact(declared_nominal_row(1,[],[a,a])).",
        "fact(declared_nominal_row(1,[],['...E'])).",
        "fact(declaration_owner(1,std,'')).", "fact(declaration_owner(-1,std,'std::prelude')).",
        "fact(external_signature(1,other,f,[param(x,x,false,none)],int,[])).",
        "fact(prelude_scheme(a,[x,x],none,fn([],none,int,effects([])))).",
        "fact(prelude_scheme(a,[x],some(1),fn([],none,int,effects([])))).",
        "fact(prelude_scheme(a,[x],none,int)).",
        "fact(omitted(1,[],false)).", "fact(omitted(1,[a,a],true)).", "fact(omitted(1,[1],true)).",
        "fact(binders(1,[],none)).", "fact(binders(1,[a],some(1))).", "fact(binders(1,[2],none)).",
        "fact(arm(1,2,variant([x],[bogus]))).", "fact(decompose(1,none,wildcard)).",
        "fact(decompose(1,false,fields([binding(x,y)]))).",
        "fact(written_local_annotation(-1,'Int')).",
        "fact(written_local_annotation(1,'')).",
        "fact(written_local_annotation(1,['Int'])).",
        "fact(match_binding(1,'',int)).", "fact(match_binding(1,k,none)).",
        "fact(match_binding(-1,k,int)).", "fact(completed_local(1,k,none)).",
        "fact(completed_local(1,'',int)).",
        "fact(local_target(1,'')).", "fact(local_target(-1,x)).", "fact(local_target(1,2)).",
        "fact(helper(2,[])).", "fact(helper(1,'')).", "fact(reference(1,-1)).", "fact(value_instance(2,[int],int)).",
        "fact(selected_constructor(1,resolved(''),'Option','Some')).",
        "fact(selected_constructor(1,builtin,'Option','')).",
        "fact(selected_constructor(-1,builtin,'Option','Some')).",
        "fact(projected_constructor(1,unknown)).",
        "fact(runtime_constructor(-1,[int])).", "fact(runtime_constructor(1,[parameter(0)])).",
        "fact(runtime_constructor(1,[none])).",
        "fact(runtime_constructor_template(-1,1,[parameter(0)])).",
        "fact(runtime_constructor_template(1,0,[parameter(0)])).",
        "fact(runtime_constructor_template(1,1,[parameter(1)])).",
        "fact(runtime_constructor_template(1,1,[none])).",
        "fact(selected_constructor_alias(1,[])).", "fact(exposed_constructor_payloads(1,[none])).",
        "fact(exposed_constructor_payloads(-1,[int])).", "fact(resolved_type_arguments(-1,[int])).",
        "fact(resolved_type_arguments(1,[none])).",
        "fact(selected_fixed_alias(1,-1,visible)).",
        "fact(selected_fixed_alias(1,2,'')).",
        "fact(resolved_local_annotation(-1,int)).", "fact(resolved_local_annotation(1,none)).",
        "fact(blocked_selection(-1,value,unresolved)).",
        "fact(blocked_selection(1,pattern,unresolved)).",
        "fact(blocked_selection(1,call_target,failed)).",
        "fact(refused_operator_operand(-1)).", "fact(operator_integer_token(1,-1)).", "fact(operator_integer_token(1,9223372036854775808)).", "fact(refused_literal_operand(1,unspecified)).", "fact(refused_pipeline_target(-1)).", "fact(deferred(-1)).", "fact(handler_entry(1,-1,h,e,[],[],[],true)).",
        "fact(defer_layout(-1,[])).", "fact(defer_layout(1,[line(-1)])).",
        "fact(defer_layout(1,[defer(line(2))])).", "fact(defer_layout(1,[defer([line(2)|_])])).",
        "fact(handler_entry(1,0,h,'',[],[],[],true)).", "fact(handler_entry(1,0,h,e,[none],[],[],true)).", "fact(schema_operation(1,'',binary_decode(record([])),true)).",
        "fact(handler_selection_failure(-1,0,unresolved)).",
        "fact(handler_selection_failure(1,-1,unresolved)).",
        "fact(handler_selection_failure(1,0,rejected_argument)).",
        "fact(handler_signature_gap(1,-1,quarantined)).",
        "fact(handler_signature_gap(1,0,unresolved)).",
        "fact(operation_signature_gap(-1,quarantined)).",
        "fact(operation_signature_gap(1,inferred)).",
        "fact(operation_selection_failure(-1,unknown_effect)).",
        "fact(operation_selection_failure(1,rejected_argument)).",
        "fact(schema_selection_failure(-1,unresolved)).", "fact(schema_selection_failure(1,unsupported)).",
        "fact(schema_operation(1,part,binary_decode(int),true)).", "fact(schema_callable(1,'',decode,binary,record([]))).",
        "fact(schema_callable(1,wire,decode,encode,record([]))).", "fact(schema_callable(1,wire,step,neutral,record([]))).",
        "fact(schema_callable(1,wire,encode,neutral,int)).",
        "fact(schema_callable(1,wire,validate,neutral,record([]))).",
        "fact(schema_callable(1,wire,validate,binary,refined_validate(record([]),record([])))).",
        "fact(schema_callable(1,wire,validate,neutral,refined_validate(int,record([])))).",
        "fact(selected_pattern(1,2,[],'',tag)).", "fact(selected_pattern(1,-2,[],owner,tag)).",
        "fact(selected_pattern(1,2,[payload(-1)],owner,tag)).",
        "fact(selected_pattern(1,2,[field('')],owner,tag)).",
        "fact(selected_pattern(1,2,field(item),owner,tag)).",
        "fact(selected_pattern(1,2,owner,tag)).",

        "fact(schema_operation(1,part,refined_validate(int,record([])),false)).",
        "fact(schema_operation(1,part,neutral_encode(record([])),unknown)).", "fact(root(1,let(binding(i),none),2)).", "fact(instance(1,[],[],none)).",
        "fact(decision(2,f,true,true,[])).", "fact(decision(2,f,some(-1),true,true,[])).",
        "fact(decision(2,f,none,true,true,[evidence(3,unknown)])).", ":- halt.", ""])),
        throws(error(domain_error(typing_facts_v57,_),_))]) :-
    setup_call_cleanup(open_string(Text,S), read_fact(S,_), close(S)).

test(escaped_atoms) :-
    setup_call_cleanup(open_string("fact(source('a\\'b\\\\c\\xa\\λ',1)).", S),
                       read_fact(S,source('a\'b\\c\nλ',1)), close(S)).

handler_entry_facts(Facts) :-
    module_facts("effect Supply\n value() -> Int\nend\neffect Request\n value() -> Int\nend\nhandler supply(value: Int) for Supply\n value() => value\nend\nhandler request() for Request effects [Supply]\n value() => perform Supply::value()\nend\nfn flat() -> Int\n handle perform Request::value() with\n  supply(42),\n  request()\n end\nend\nfn wrong() -> Int\n handle 0 with supply()\nend\n", Facts).

test(module_initializer_obligations) :-
    initializer_facts(Facts),
    findall(R-Failed-K-A,
        ( member(module_initializer(F,R,Failed),Facts), memberchk(root(F,expr,N),Facts),
          memberchk(node(F,N,K,_,R,A,[]),Facts) ), Observations),
    assertion(Observations == [int-false-int-int,int-false-prefix('Negate')-int,int-true-bool-bool,
                               record([item-int])-false-record([item])-record([item-int]),
                               int-false-name([good])-int]),
    assertion(\+ member(signature(_,_,_,_,_,_),Facts)),
    assertion(\+ member(omitted(_,_,_),Facts)).

test(handler_clause_parameter_identity) :-
    clause_parameter_facts(Facts),
    memberchk(handler_clause(G,'Sample',value,[param(Outer,x,false,bool),param(Capture,saved,false,int),
                                             param(Inner,x,false,int)],int,false),Facts),
    assertion(Outer \== Inner),
    findall(Key-Actual,member(node(G,_,local(Key,_),[],_,Actual,[]),Facts),Reads),
    assertion(Reads == [Inner-int,Capture-int,Inner-int]),
    memberchk(handler_clause(B,'Sample',value,[param(K,x,false,bool),param(_,b,false,int)],int,true),Facts),
    memberchk(root(B,expr,N),Facts), assertion(memberchk(node(B,N,local(K,x),[],int,bool,[]),Facts)).

test(resolved_handler_clause_observations) :-
    handler_clause_facts(Facts),
    findall(F-K-A-D, (member(handler_clause(F,'Sample',value,_,int,D),Facts),
                     memberchk(root(F,expr,N),Facts), memberchk(node(F,N,K,[],int,A,[]),Facts)),Resolved),
    assertion(Resolved = [_-int-int-false,_-bool-bool-true]),
    findall(F,member(node(F,_,int,[],none,none,[]),Facts),Unresolved),
    assertion(Unresolved = [_,_]),
    assertion(\+ member(signature(_,_,_,_,_,_),Facts)).

test(nested_annotation_is_corpus_source_data) :-
    Wire = "typing_facts(57).
        fact(case(sample)).
        fact(source(test,0)).
        fact(decompose(2,true,wildcard)).
        fact(written_local_annotation(2,'Vec<Int, String>')).
        fact(node(1,2,vec,[],none,none,[])).
        fact(end_source).
        fact(end_corpus(1,1)).",
    setup_call_cleanup(open_string(Wire,S),
        fold_corpus(S,collect_source,none,Facts,totals(1,1,1)),close(S)),
    assertion(Facts == [decompose(2,true,wildcard),written_local_annotation(2,'Vec<Int, String>'),
                       node(1,2,vec,[],none,none,[])]).

test(runtime_constructor_templates_keep_declared_positions_and_origin) :-
    module_facts("type Local<T>
  Decoded(T)
end

fn decoded(value: Int, count: ByteCount) -> DecodeStep<Int>
  DecodeStep::Decoded(value, count)
end

fn not_ready() -> DecodeStep<Int>
  DecodeStep::NeedMore(NeedEnd)
end

fn local(value: Int) -> Local<Int>
  Local::Decoded(value)
end
",Exported),
    append([case(sample),source(test,0)|Exported],[end_source,end_corpus(1,1)],Values),
    with_output_to(string(Wire),(writeln('typing_facts(57).'),
        forall(member(Value,Values),format('fact(~q).~n',[Value])))),
    setup_call_cleanup(open_string(Wire,S),
        fold_corpus(S,collect_source,none,Facts,totals(1,1,_)),close(S)),
    memberchk(selected_constructor(Decoded,resolved('DecodeStep'),'DecodeStep','Decoded'),Facts),
    memberchk(selected_constructor(NeedMore,resolved('DecodeStep'),'DecodeStep','NeedMore'),Facts),
    findall(Node-Arity-Types,member(runtime_constructor_template(Node,Arity,Types),Facts),Templates),
    assertion(Templates == [Decoded-1-[parameter(0),adt(resolved('ByteCount'),'ByteCount',[])],
                            NeedMore-1-[adt(resolved('DecodeReadiness'),'DecodeReadiness',[])]]),
    memberchk(selected_constructor(NeedEnd,resolved('DecodeReadiness'),'DecodeReadiness','NeedEnd'),Facts),
    memberchk(runtime_constructor(NeedEnd,[]),Facts),
    assertion(memberchk(selected_constructor(_,resolved('Local'),'Local','Decoded'),Facts)).

test(selected_handler_entries_keep_written_order_and_signature) :-
    handler_entry_facts(Exported),
    append([case(sample),source(test,0)|Exported],[end_source,end_corpus(1,1)],Values),
    with_output_to(string(Wire),(writeln('typing_facts(57).'),
        forall(member(Value,Values),format('fact(~q).~n',[Value])))),
    setup_call_cleanup(open_string(Wire,S),
        fold_corpus(S,collect_source,none,Facts,totals(1,1,_)),close(S)),
    memberchk(signature(F,flat,[],int,[],false),Facts),
    memberchk(node(F,N,handle(2),_,int,int,[]),Facts),
    memberchk(handler_entry(N,0,supply,'Supply',[int],[],[A],true),Facts),
    memberchk(handler_entry(N,1,request,'Request',[],['Supply'],[],true),Facts),
    memberchk(node(F,A,int,[],int,int,[]),Facts),
    memberchk(signature(G,wrong,[],int,[],true),Facts),
    memberchk(node(G,M,handle(1),_,int,int,[]),Facts),
    memberchk(handler_entry(M,0,supply,'Supply',[int],[],[],false),Facts).

test(quarantined_effect_declarations_have_no_ground_signature) :-
    module_facts("type Empty
end

effect Sample
  bad(input: Empty::Missing) -> Int
  get() -> Int
end

handler broken(input: Empty::Missing) for Sample
  get() => 1
end

fn use_bad() -> Int effects [Sample]
  perform Sample::bad(1)
end

fn use_broken() -> Int
  handle perform Sample::get() with broken(1)
end
",Facts),
    assertion((member(node(_,Operation,perform(['Sample'],bad),_,_,_,_),Facts),
               memberchk(operation_signature_gap(Operation,quarantined),Facts),
               \+ memberchk(operation_selection_failure(Operation,_),Facts),
               \+ memberchk(performed(Operation,_,_,_,_,_),Facts))),
    assertion((member(node(_,Handle,handle(1),_,_,_,_),Facts),
               memberchk(handler_signature_gap(Handle,0,quarantined),Facts),
               \+ memberchk(handler_selection_failure(Handle,0,_),Facts),
               \+ memberchk(handler_entry(Handle,0,_,_,_,_,_,_),Facts))),
    assertion(memberchk(performed(_,'Sample',get,[],int,true),Facts)).

test(handler_selection_failure_is_distinct_from_argument_refusal) :-
    module_facts("effect Supply\n value() -> Int\nend\nhandler supply(value: Int) for Supply\n value() => value\nend\nfn example() -> Int\n handle 0 with\n  supply(false),\n  absent()\n end\nend\n",Facts),
    memberchk(signature(F,example,[],int,[],true),Facts),
    memberchk(node(F,N,handle(2),_,int,int,[]),Facts),
    findall(Pos-Reason,member(handler_selection_failure(N,Pos,Reason),Facts),Failures),
    assertion(Failures == [1-unresolved]),
    findall(Pos-Admitted,member(handler_entry(N,Pos,_,_,_,_,_,Admitted),Facts),Selected),
    assertion(Selected == [0-false]).

test(private_companion_handler_lookup_failure) :-
    project_sources('examples/specification/check/companion-private-handler-wrong-target-human',
                    ['other.test.veln'],[Facts]),
    memberchk(node(_,N,handle(1),_,none,int,[]),Facts),
    assertion(memberchk(handler_selection_failure(N,0,private_companion_target),Facts)),
    assertion(\+ memberchk(handler_entry(N,_,_,_,_,_,_,_),Facts)).

collect_source(source(test,Facts),none,Facts).

test(grouped_project_sources_match_separate_exports) :-
    project_sources(['app.veln'],[App]), project_sources(['library.veln'],[Library]),
    project_sources(['library.veln','app.veln'],[BatchLibrary,BatchApp]),
    assertion(BatchApp == App), assertion(BatchLibrary == Library),
    assertion(\+ member(external_signature(_,_,_,_,_,_),BatchLibrary)),
    assertion(member(external_signature(_,'library.veln',fixed,_,int,[]),BatchApp)).

test(local_callable_target) :-
    module_facts("fn f() -> Int\n  1\nend\nfn use_it(f: fn() -> Int) -> Int\n  f()\n  let g = f\n  g()\nend\nfn direct() -> Int\n  f()\nend\n",Facts),
    memberchk(signature(F,use_it,[param(P,f,false,_)],_,_,false),Facts),
    memberchk(root(F,let(binding(G,g),none),R),Facts),
    memberchk(node(F,R,local(P,f),[],_,_,_),Facts),
    findall(N-K,member(local_target(N,K),Facts),Targets),
    Targets = [A-P,B-G], P \== G,
    memberchk(node(F,A,name([f]),[],none,none,[]),Facts),
    memberchk(node(F,B,name([g]),[],none,none,[]),Facts).

test(selected_import_declarations) :-
    project_facts(Facts),
    findall(D-Name,member(external_signature(D,'library.veln',Name,_,_,_),Facts),External),
    assertion(External = [_,_]), External = [Fixed-fixed,Apply-apply],
    memberchk(external_signature(Apply,'library.veln',apply,
        [param(_,callback,false,fn([T],none,T,effects(['...E']))),param(_,value,false,T)],T,['...E']),Facts),
    assertion(T = rigid(_,'T')),
    memberchk(binders(Apply,['T'],some('E')),Facts),
    memberchk(signature(Local,shadow,_,bool,[],false),Facts),
    memberchk(decision(_,shadow,some(Local),true,true,_),Facts),
    memberchk(decision(_,apply,some(Apply),true,true,_),Facts),
    memberchk(reference(_,Fixed),Facts),
    assertion(\+ ( member(node(Owner,_,_,_,_,_,_),Facts), memberchk(Owner-_,External) )).

test(existing_cross_module_example_keeps_distinct_owners) :-
    project_sources('examples/specification/check/generic-cross-module-explicit-calls',
                    ['main.veln','other.veln'],[Main,Other]),
    findall(D-Path,member(external_signature(D,Path,bounded,_,_,[]),Main),Decls),
    Decls = [Api-'library/api.veln',Local-'other.veln'],
    assertion(Api \== Local),
    memberchk(decision(_,bounded,some(Api),true,true,_),Main),
    memberchk(decision(_,bounded,some(Local),true,true,_),Main),
    memberchk(signature(F,bounded,_,string,[],false),Other),
    memberchk(node(F,_,string,[],_,string,[]),Other),
    assertion(\+ memberchk(signature(_,bounded,_,_,_,_),Main)).

test(selected_constructor_identity) :-
    module_facts("type Local\n  Some(value: Bool)\nend\nfn wrap(x: Int) -> Int\n  x\nend\nfn make() -> Local\n  let first = Option::Some(1)\n  let second = wrap(1)\n  Local::Some(true)\nend\n",Facts),
    findall(Id-Owner-Type-Tag,member(selected_constructor(Id,Owner,Type,Tag),Facts),Selections),
    Selections = [First-builtin-'Option'-'Some',Last-resolved('Local')-'Local'-'Some'],
    memberchk(node(_,First,call,_,none,_,_),Facts),
    memberchk(node(_,Last,call,_,adt(resolved('Local'),'Local',[]),_,_),Facts),
    memberchk(decision(Wrap,wrap,some(_),true,true,_),Facts),
    assertion(\+ memberchk(selected_constructor(Wrap,_,_,_),Facts)).

test(nullary_constructor_selection) :-
    module_facts("type First\n  Ready\nend\ntype Second\n  Ready\nend\nfn fixed() -> First\n  Ready\nend\nfn qualified() -> Second\n  Second::Ready\nend\nfn ambiguous() -> ()\n  let value = Ready\n  ()\nend\nfn open() -> ()\n  let value = None\n  ()\nend\nfn value() -> Int\n  1\nend\nfn unrelated() -> fn() -> Int\n  value\nend\n",Facts),
    findall(Owner-Name,
        ( member(selected_constructor(Id,Owner,Type,'Ready'),Facts),
          memberchk(node(F,Id,name(_),[],adt(Owner,Type,[]),_,_),Facts),
          memberchk(signature(F,Name,_,_,_,false),Facts) ),Ready),
    assertion(Ready == [resolved('First')-fixed,resolved('Second')-qualified]),
    memberchk(node(_,Unresolved,name(['Ready']),[],none,none,_),Facts),
    assertion(\+ memberchk(selected_constructor(Unresolved,_,_,_),Facts)),
    memberchk(node(_,None,name(['None']),[],none,none,_),Facts),
    memberchk(selected_constructor(None,builtin,'Option','None'),Facts),
    memberchk(node(_,Reference,name([value]),[],_,_,_),Facts),
    memberchk(reference(Reference,_),Facts),
    assertion(\+ memberchk(selected_constructor(Reference,_,_,_),Facts)).

test(runtime_declaration_origin) :-
    module_facts("fn println(text: String) -> String\n  text\nend\nfn write(text: String) -> () effects [stdio]\n  let unchanged = println(text)\n  stdio::println(unchanged)\nend\n",Facts),
    memberchk(signature(F,println,_,string,[],false),Facts),
    memberchk(decision(_,println,some(F),true,true,_),Facts),
    memberchk(decision(N,'stdio::println',runtime,true,true,[evidence(A,accepted)]),Facts),
    memberchk(node(_,N,call,[_,A],unit,unit,[stdio]),Facts).

test(final_operation_lookup_failures_do_not_include_argument_refusal) :-
    module_facts("effect Sample\n value(x: Int) -> Int\nend\nfn check() -> Int effects [Sample]\n let a = perform Absent::value(1)\n let b = perform Sample::missing(1)\n let c = perform Sample::value(false)\n perform Sample::value(1)\nend\n",Facts),
    memberchk(signature(F,check,[],int,['Sample'],true),Facts),
    memberchk(node(F,A,perform(['Absent'],value),_,_,_,_),Facts),
    memberchk(node(F,B,perform(['Sample'],missing),_,_,_,_),Facts),
    findall(Id-Reason,member(operation_selection_failure(Id,Reason),Facts),Failures),
    assertion(Failures == [A-unknown_effect,B-unknown_operation]),
    findall(Admitted,member(performed(_,'Sample',value,[int],int,Admitted),Facts),Selections),
    assertion(Selections == [false,true]).

test(private_operation_selection_is_at_the_perform) :-
    project_sources('examples/specification/check/companion-private-effect-wrong-target-json',
        ['other.test.veln'],[Facts]),
    memberchk(node(_,N,perform([math,'Ask'],value),[],_,_,_),Facts),
    findall(Id-Reason,member(operation_selection_failure(Id,Reason),Facts),Failures),
    assertion(Failures == [N-private_companion_target]),
    assertion(\+ memberchk(performed(N,_,_,_,_,_),Facts)).

test(resolved_schema_operation_shapes) :-
    schema_operation_facts(Facts),
    findall(Identity-Shape-Ok,member(schema_operation(_,Identity,Shape,Ok),Facts),Operations),
    State = adt(resolved('State'),'State',[]),
    Validation = refined_validate(record([state-State]),record([state-singleton(State,'Ready')])),
    assertion(Operations == ['Wire'-binary_decode(record([tag-int]))-true,
        'Wire'-binary_encode(record([tag-int]))-true, 'Plain'-neutral_encode(record([value-int]))-true,
        'Refined'-Validation-true, 'Wire'-binary_decode(record([tag-int]))-false,
        'Wire'-binary_encode(record([tag-int]))-false, 'Refined'-Validation-false]),
    memberchk(signature(F,unknown,_,_,_,true),Facts), memberchk(node(F,N,decode,_,_,none,_),Facts),
    assertion(\+ memberchk(schema_operation(N,_,_,_),Facts)),
    findall(Id-Reason,member(schema_selection_failure(Id,Reason),Facts),Failures),
    assertion(Failures == [N-unresolved]).

test(selected_schema_without_binary_decode_helper) :-
    module_facts("schema Plain\n value: Int\nend\nfn absent(view: ByteView, base: ByteOffset) -> ()\n decode Missing from view at base\nend\nfn no_helper(view: ByteView, base: ByteOffset) -> ()\n decode Plain from view at base\nend\nfn wrong_kind(view: ByteView, base: ByteOffset) -> ()\n decode Identifier from view at base\nend\ntype Identifier\n Tagged(Int)\nend\n",Facts),
    forall(member(Name-Reason,[absent-unresolved,no_helper-selected_without_helper,wrong_kind-wrong_kind]),
        ( memberchk(signature(F,Name,_,unit,[],true),Facts),
          memberchk(node(F,N,decode,_,_,none,_),Facts),
          assertion(memberchk(schema_selection_failure(N,Reason),Facts)),
          assertion(\+ memberchk(schema_operation(N,_,_,_),Facts)) )).

test(schema_selection_failure_distinguishes_private_project_targets) :-
    project_sources('examples/specification/check/schema-decode-expression-diagnostics',
        ['main.veln'],[Facts]),
    forall(member(Name-Reason,[private_schema-private,private_alias_target-private,
                             wrong_function-wrong_kind,missing-unresolved]),
        ( memberchk(signature(F,Name,_,_,_,true),Facts),
          memberchk(node(F,N,decode,_,_,none,_),Facts),
          assertion(memberchk(schema_selection_failure(N,Reason),Facts)),
          assertion(\+ memberchk(schema_operation(N,_,_,_),Facts)) )).

test(source_declarations) :-
    module_facts("type Chain<A, B>\n  More(x: B, y: Vec<A>, tail: Chain<A, B>)\n  Empty\nend\ntype Flag\n  On\n  Off\nend\n",Facts),
    assertion(Facts == [source_adt('Chain',['A','B'],[variant('More',[parameter(1),adt(builtin,'Vec',[parameter(0)]),self_type]),variant('Empty',[])]),
        source_adt('Flag',[],[variant('On',[]),variant('Off',[])])]).

test(deferred_roots) :-
    module_facts("fn f(x: Result<(), String>) -> Result<(), String>\n  defer ()\n  defer\n    let y = x?\n    y\n  end\n  begin\n    defer x?\n    x?\n  end\n  Ok(())\nend\n",Facts),
    findall(Form-N,member(root(_,Form,N),Facts),Roots),
    Roots = [expr-Short,let(binding(_,y),none)-Init,expr-Read,expr-Block,expr-Tail],
    memberchk(signature(F,f,_,_,_,_),Facts),
    findall(C-L,member(defer_layout(C,L),Facts),Layouts),
    memberchk(node(_,Block,begin,[Nested,After],_,_,_),Facts),
    memberchk(node(_,After,try,_,_,_,_),Facts),
    findall(N,member(deferred(N),Facts),Marked),
    assertion(Marked == [Short,Init,Read,Nested]),
    assertion(Layouts == [F-[defer([line(Short)]),defer([line(Init),line(Read)]),line(Block),line(Tail)],
                          Block-[defer([line(Nested)]),line(After)]]).

test(pattern_origins) :-
    module_facts("fn inspect(x: Option<{a: Int}>) -> Int\n  match x\n    Some({a: y}) => y\n    None => 0\n  end\nend\nfn select(x: {a: Int}) -> Int\n  let {a: v} = x\n  v\nend\n",Facts),
    memberchk(node(_,M,match,[_,A,B],_,_,_),Facts),
    memberchk(arm(M,A,variant(['Some'],[fields([a-binding(Y,y)])])),Facts),
    memberchk(arm(M,B,variant(['None'],[])),Facts),
    memberchk(node(_,A,local(Y,y),[],_,int,[]),Facts),
    memberchk(decompose(I,false,fields([a-binding(V,v)])),Facts),
    memberchk(root(F,let(pattern,none),I),Facts),
    memberchk(node(F,_,local(V,v),[],_,int,[]),Facts), Y \== V.

test(committed_match_declarations) :-
    committed_match_facts(_,_,_,_).

test(prelude_resolution) :-
    module_facts("fn f(xs: Vec<Int>) -> Int\n vec_len(xs)\nend\n", Facts),
    memberchk(helper(Id,vec_len),Facts), memberchk(node(_,Id,name([vec_len]),[],_,_,_),Facts),
    module_facts("fn f(vec_len: fn(Int) -> Int) -> Int\n vec_len(1)\nend\n",Shadow),
    memberchk(decision(_,vec_len,none,true,true,_),Shadow),
    \+ memberchk(helper(_,_),Shadow).

test(ordinary_prelude_resolution) :-
    module_facts("fn f() -> List<Int>\n list_nil()\nend\n", Facts),
    findall(S,member(prelude_scheme(list_nil,['A'],none,S),Facts),Schemes),
    assertion(Schemes = [fn([],none,adt(builtin,'List',[rigid(_,'A')]),effects([]))]),
    memberchk(decision(N,list_nil,prelude,true,true,[]),Facts),
    memberchk(node(_,N,call,[C],_,_,[]),Facts),
    memberchk(instance(C,[int],[],adt(builtin,'List',[int])),Facts),
    module_facts("fn list_nil() -> Int\n 1\nend\nfn f() -> Int\n list_nil()\nend\nfn g(list_nil: fn() -> Int) -> Int\n list_nil()\nend\n",Shadow),
    memberchk(signature(D,list_nil,[],int,[],false),Shadow),
    findall(Origin,member(decision(_,list_nil,Origin,true,true,[]),Shadow),Origins),
    assertion(Origins == [some(D),none]),
    assertion(\+ memberchk(prelude_scheme(_,_,_,_),Shadow)).

test(private_omissions) :-
    module_facts("fn relay(x, y: Missing)\n  x\nend\nfn input(x) -> Int\n  x\nend\nfn output(x: Int)\n  x\nend\npub fn external(x)\n  x\nend\n",Facts),
    memberchk(signature(F,relay,[param(X,x,_,_),param(_,y,_,_)],_,_,_),Facts),
    memberchk(signature(G,input,[param(Y,x,_,_)],_,_,_),Facts),
    memberchk(signature(H,output,_,_,_,_),Facts),
    findall(omitted(Id,Ps,R),member(omitted(Id,Ps,R),Facts),Omitted),
    assertion(Omitted == [omitted(F,[X],true),omitted(G,[Y],false),omitted(H,[],true)]).

test(declared_binder_order) :-
    module_facts("fn second<A, B>(x: B, y: A) -> B\n  x\nend\nfn via<effect E>(f: fn() -> Int effects [...E]) -> Int effects [...E]\n  f()\nend\n", Facts),
    memberchk(signature(Id,second,[param(_,x,false,rigid(_,'B')),param(_,y,false,rigid(_,'A'))],_,_,false),Facts),
    memberchk(binders(Id,['A','B'],none),Facts),
    memberchk(signature(V,via,_,_,_,_),Facts), memberchk(binders(V,[],some('E')),Facts).

test(function_reference_identity) :-
    Ty = fn([int],none,int,effects([])),
    module_facts("fn plain(x: Int) -> Int\n  x\nend\nfn id<T>(x: T) -> T\n  x\nend\nfn pick() -> fn(Int) -> Int\n  let original = plain\n  let plain: fn(Int) -> Int = id\n  plain\nend\n", [
        signature(P,plain,_,int,[],false), root(P,_,_), node(P,_,_,_,_,_,_),
        signature(G,id,_,_,[],false), binders(G,['T'],none), root(G,_,_), node(G,_,_,_,_,_,_),
        signature(F,pick,[],Ty,[],false),
        root(F,let(_,none),A), node(F,A,name([plain]),[],none,Ty,[]), reference(A,P),
        root(F,let(binding(Key,plain),some(_)),B), node(F,B,name([id]),[],Ty,Ty,[]),
        resolved_local_annotation(B,Ty), reference(B,G), value_instance(B,[int],Ty),
        root(F,expr,C), node(F,C,local(Key,plain),[],Ty,Ty,[]) ]),
    P \== G.

test(module_round_trip) :-
    module_facts("fn id<T>(x: T) -> T\n  x\nend\nfn use_id() -> Int\n  let n: Int = id<Int>(1)\n  n\nend\nfn invalid() -> String\n  id<Int>(\"bad\")\nend\n", [
            signature(F,id,[param(P,x,false,T)],T,[],false), binders(F,['T'],none), root(F,expr,X),
            node(F,X,local(P,x),[],T,T,[]),
            signature(G,use_id,[],int,[],false), root(G,let(binding(L,n),some('Int')),C),
            node(G,C,call,[A,I],int,int,[]), resolved_local_annotation(C,int),
            decision(C,id,some(F),true,true,[evidence(I,accepted)]),
            node(G,A,apply(['Int']),[D],none,none,[]), resolved_type_arguments(A,[int]), instance(A,[int],[],int),
            node(G,D,name([id]),[],none,none,[]), node(G,I,int,[],int,int,[]), operator_integer_token(I,1),
            root(G,expr,N), node(G,N,local(L,n),[],int,int,[]),
            signature(H,invalid,[],string,[],true), root(H,expr,R),
            node(H,R,call,[B,J],string,int,[]), decision(R,id,some(F),true,false,[evidence(J,accepted)]),
            node(H,B,apply(['Int']),[E],none,none,[]), resolved_type_arguments(B,[int]), node(H,E,name([id]),[],none,none,[]),
            node(H,J,string,[],int,string,[])]),
    T = rigid(_,'T').

test(variadic_element_and_body_binding) :-
    Strings = adt(builtin,'List',[string]),
    module_facts("fn all(xs: ...String) -> List<String>\n  xs\nend\nfn tail(n: Int, xs: ...String) -> List<String>\n  xs\nend\n", [
        signature(F,all,[param(P,xs,true,string)],Strings,[],false),
        root(F,expr,X), node(F,X,local(P,xs),[],Strings,Strings,[]),
        signature(G,tail,[param(_,n,false,int),param(Q,xs,true,string)],Strings,[],false),
        root(G,expr,Y), node(G,Y,local(Q,xs),[],Strings,Strings,[])]).

test(variadic_recovery_positions) :-
    module_facts("fn early(xs: ...Int, y: String) -> String\n  y\nend\nfn duplicate(a: ...Int, b: ...String) -> Int\n  1\nend\n", [
        signature(F,early,[param(_,xs,true,int),param(P,y,false,string)],string,[],true),
        root(F,expr,X), node(F,X,local(P,y),[],string,string,[]),
        signature(G,duplicate,[param(_,a,true,none),param(_,b,true,string)],int,[],true),
        root(G,expr,Y), node(G,Y,int,[],int,int,[]), operator_integer_token(Y,1)]).

:- end_tests(typing_facts).

:- use_module('certificates.pl').
:- use_module('typing-model.pl').
:- use_module('typing-rules-export.pl').
:- use_module('source-variance.pl').
:- begin_tests(certificates).

rules(Rules) :-
    source_file(typing_model:derive(_,_,_),File), file_directory_name(File,Dir),
    directory_file_path(Dir,'type-relations.pl',Path), read_rules(Path,Rules).

private_comparison(Facts,Statuses) :-
    rules(Rules), index_rules(Rules,Index),
    setup_call_cleanup(trie_new(I),
        ( direct_calls:index_calls(I,test,Facts),
          private_flow:private_slots(Index,I,test,Facts,Statuses) ),
        trie_destroy(I)).

recursive_relay(Left,Right,Start) :-
    Left = "fn left(x)\n  right(x)\nend\n",
    Right = "fn right(y)\n  if true\n    y\n  else\n    left(y)\n  end\nend\n",
    Start = "fn start() -> String\n  left(\"ok\")\nend\n".

test(private_recursion) :-
    recursive_relay(Left,Right,Start),
    forall(permutation([Left,Right,Start],Declarations),
        ( atomics_to_string(Declarations,Source), module_facts(Source,Facts),
          private_comparison(Facts,Statuses),
          assertion(Statuses == [supported,supported,supported,supported]) )),
    % Reusing the same declaration IDs must not import the previous fixed point.
    string_concat(Left,Right,Unseeded), module_facts(Unseeded,Cycle),
    private_comparison(Cycle,Empty),
    assertion(Empty == [unsupported,unsupported,unsupported,unsupported]).

explicit_scalar_source(Input,Order,Facts) :-
    Select = "fn select<T, U>(value: U, guard: T) -> U\n  value\nend\n",
    Relay = "fn relay(value)\n  value\nend\n",
    format(string(Use),"fn run(flag: Bool) -> ()\n  relay(select<Bool, Int>(~s, flag))\n  ()\nend\n",[Input]),
    ( Order == forward -> Parts = [Select,Relay,Use] ; Parts = [Use,Relay,Select] ),
    atomics_to_string(Parts,Source), module_facts(Source,Facts).

test(explicit_scalar_private_slots, [forall(member(Order,[forward,reversed]))]) :-
    explicit_scalar_source("42",Order,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported,supported]).

test(refused_explicit_scalar_not_a_witness) :-
    explicit_scalar_source("false",forward,Facts),
    private_comparison(Facts,Statuses), assertion(\+ memberchk(supported,Statuses)).

test(corrupt_explicit_scalar_private_slot,
    [throws(error(invalid_certificate(test,binding(_),private_type(int,bool)),_))]) :-
    explicit_scalar_source("42",forward,Facts),
    selectchk(signature(F,relay,[param(K,value,false,int)],int,[],false),Facts,
              signature(F,relay,[param(K,value,false,bool)],int,[],false),Changed),
    private_comparison(Changed,_).

test(corrupt_explicit_scalar_instance,
    [throws(error(invalid_certificate(test,_,private_explicit_scalar([bool,int],int,int)),_))]) :-
    explicit_scalar_source("42",forward,Facts),
    selectchk(instance(C,[bool,int],[],int),Facts,instance(C,[bool,bool],[],int),Changed),
    private_comparison(Changed,_).

test(private_written_seeds) :-
    module_facts("fn wrap(x: String)\n  x\nend\nfn known() -> Int\n  1\nend\nfn forward()\n  known()\nend\n",Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported,supported]).

private_collection(Tail,Facts) :-
    atomics_to_string(["type State\n  Ready\n  Closed\n  Failed\nend\nfn ready() -> State::Ready\n  Ready\nend\nfn values(x: State)\n  ",Tail,"\nend\n"],Source),
    module_facts(Source,Facts).

test(collection_results, [forall(member(Tail,["[Ready, Closed, Ready]","[Closed, Ready]",
        "[Ready, Failed, Closed]","[Ready, x]","[1, 2]","{1: Closed, 2: ready()}","{2: ready(), 1: Closed}"]))]) :-
    private_collection(Tail,Facts), private_comparison(Facts,Statuses), assertion(Statuses == [supported]).

test(nested_collection_results, [forall(member(Tail,[
        "[[Ready], [Closed]]","[[Closed], [Ready]]","[[1], []]","[[], [1]]",
        "{[1]: true, []: false}","{[]: false, [1]: true}",
        "{1: [Ready], 2: [Closed]}","{2: [Closed], 1: [Ready]}","[{1: true}, {}]" ]))]) :-
    private_collection(Tail,Facts),
    memberchk(signature(_,values,_,_,[],false),Facts),
    private_comparison(Facts,[supported]).

test(nested_collection_refusals, [forall(member(Tail,[
        "[[1], [true]]","[[], []]","[[], 1]","[{}, {1: true}]" ]))]) :-
    private_collection(Tail,Facts),
    memberchk(signature(_,values,_,_,[],true),Facts),
    private_comparison(Facts,[unsupported]).

test(nested_collection_no_independent_contribution) :-
    % Even a fully filled observation cannot give two empty members a type.
    V = adt(builtin,'Vec',[int]), T = adt(builtin,'Vec',[V]),
    private_comparison([signature(1,f,[],T,[],false),omitted(1,[],true),root(1,expr,2),
        node(1,2,vec,[3,4],T,T,[]),node(1,3,vec,[],V,V,[]),node(1,4,vec,[],V,V,[])],
        [unsupported]).

test(corrupt_private_nested_collection,
        [throws(error(invalid_certificate(test,result(_),private_collection(_,_)),_))]) :-
    private_collection("[[], [1]]",Facts),
    V = adt(builtin,'Vec',[bool]), Wrong = adt(builtin,'Vec',[V]),
    selectchk(signature(F,values,Ps,_,[],false),Facts,signature(F,values,Ps,Wrong,[],false),Edited),
    memberchk(root(F,expr,N),Edited),
    selectchk(node(F,N,vec,[Empty,Known],_,_,[]),Edited,node(F,N,vec,[Empty,Known],Wrong,Wrong,[]),Moved),
    selectchk(node(F,Empty,vec,[],_,_,[]),Moved,node(F,Empty,vec,[],V,V,[]),Changed),
    private_comparison(Changed,_).

test(collection_corrupt_both, [forall(member(Tail-Wrong,["[Ready, Closed]"-adt(builtin,'Vec',[adt(resolved('State'),'State',[])]),
        "{1: true, 2: false}"-adt(builtin,'Dict',[bool,int])])),
        throws(error(invalid_certificate(test,result(_),private_collection(_,_)),_))]) :-
    private_collection(Tail,Facts),
    selectchk(signature(F,values,Ps,_,[],false),Facts,signature(F,values,Ps,Wrong,[],false),Edited),
    memberchk(root(F,expr,N),Edited),
    selectchk(node(F,N,K,C,_,_,[]),Edited,node(F,N,K,C,Wrong,Wrong,[]),Changed),
    private_comparison(Changed,_).

private_contributed_vector(Pair,Facts) :-
    format(string(Source),"fn values(a: fn({id: Int}) -> Int, b: fn({id: Int, label: String}) -> Int)\n [~s]\nend\n",[Pair]),
    module_facts(Source,Facts).

test(private_contributed_vector_permutations, [forall(member(Pair,["a, b","b, a"]))]) :-
    private_contributed_vector(Pair,Facts), private_comparison(Facts,Statuses),
    assertion(Statuses == [supported]).

test(corrupt_private_contributed_vector,
        [throws(error(invalid_certificate(test,result(_),private_contributed_vector(_,_,_)),_))]) :-
    private_contributed_vector("a, b",Facts),
    Wrong = adt(builtin,'Vec',[fn([record([id-int])],none,int,effects([]))]),
    selectchk(signature(F,values,Ps,_,[],false),Facts,signature(F,values,Ps,Wrong,[],false),Edited),
    memberchk(root(F,expr,N),Edited),
    selectchk(node(F,N,vec,C,_,_,[]),Edited,node(F,N,vec,C,Wrong,Wrong,[]),Changed),
    private_comparison(Changed,_).

test(collection_without_witness, [forall(member(case(Failed,Child,Extra),[
        case(true,node(1,3,int,[],int,int,[]),[]),case(false,node(1,3,int,[],int,none,[]),[]),
        case(false,node(1,3,call,[4],int,int,[]),[decision(3,f,some(1),true,true,[]),node(1,4,name([f]),[],none,none,[])])]))]) :-
    T = adt(builtin,'Vec',[int]),
    private_comparison([signature(1,f,[],T,[],Failed),omitted(1,[],true),root(1,expr,2),
        node(1,2,vec,[3],T,T,[]),Child|Extra],Statuses), assertion(Statuses == [unsupported]).

private_match_prefix(Prefix,Tail,Pattern,Facts) :-
    format(string(Arms)," ~s => 1\n _ => 2\n",[Pattern]),
    private_match_prefix_facts(Prefix,Tail,Arms,Facts).

private_match_prefix_facts(Prefix,Tail,Arms,Facts) :-
    format(string(Source),"fn choose(x: Int)\n match begin\n ~s~s\n end\n~s end\nend\n",[Prefix,Tail,Arms]),
    module_facts(Source,Facts).

test(private_match_scrutinee_evaluation,
     [forall(member(case(Prefix,Tail,Pattern,Status),[
        case("x / 0\n ","x","0",excluded),
        case("x / 1\n ","x","0",supported),
        case("x / 0\n ","{bad: x / 0, field: x}","{bad: _, field: 0}",excluded),
        case("x / 1\n ","{bad: x / 0, field: x}","{bad: _, field: 0}",supported),
        case("x / 0\n ","{bad: x / 0, field: x}","{bad: _, field: _}",supported)
     ]))]) :-
    private_match_prefix(Prefix,Tail,Pattern,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [Status]).

test(corrupt_private_match_refusal,
     [throws(error(invalid_certificate(test,result(_),rejected_only(int)),_))]) :-
    private_match_prefix("x / 0\n ","{bad: x / 0, field: x}","{bad: _, field: 0}",Facts),
    selectchk(signature(F,choose,Ps,none,[],true),Facts,signature(F,choose,Ps,int,[],true),Changed),
    private_comparison(Changed,_).

private_transported_match(Form,Divisor,Pattern,Facts) :-
    ( Pattern == "_" -> Fallback = "0" ; Fallback = "_" ),
    format(string(Match),"match begin\n x / ~d\n x\n end\n ~s => 1\n ~s => 2\n end",
        [Divisor,Pattern,Fallback]),
    transported_match_body(Form,Match,Body),
    format(string(Source),"fn choose(x: Int)\n ~s\nend\n",[Body]),
    module_facts(Source,Facts).

transported_match_body(direct,Match,Match).
transported_match_body(block,Match,Body) :- format(string(Body),"begin\n ~s\n end",[Match]).
transported_match_body(local,Match,Body) :- format(string(Body),"let chosen = ~s\n chosen",[Match]).
transported_match_body(block_local,Match,Body) :-
    format(string(Body),"begin\n let chosen = ~s\n chosen\n end",[Match]).

test(private_match_result_transport,
     [forall((member(Form,[direct,block,local,block_local]),
              member(case(Divisor,Pattern,Status),[case(0,"0",excluded),case(1,"0",supported),
                   case(0,"_",supported)])))]) :-
    private_transported_match(Form,Divisor,Pattern,Facts),
    exclude(division_refusal_fact,Facts,WithoutDiagnostic),
    private_comparison(WithoutDiagnostic,[Status]).

test(corrupt_transported_match_result,
     [forall(member(Form,[direct,block,local,block_local])),
      throws(error(invalid_certificate(test,result(_),rejected_only(int)),_))]) :-
    private_transported_match(Form,0,"0",Facts),
    selectchk(signature(F,choose,Ps,none,[],true),Facts,signature(F,choose,Ps,int,[],true),Edited),
    exclude(division_refusal_fact,Edited,WithoutDiagnostic),
    private_comparison(WithoutDiagnostic,_).

test(private_match_transport_without_refusal_proof) :-
    private_transported_match(local,0,"0",Facts),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    selectchk(operator_integer_token(Right,0),WithoutDiagnostic,WithoutProof),
    private_comparison(WithoutProof,[unsupported]).

test(private_match_transport_preserves_independent_alternative) :-
    module_facts("fn choose(flag: Bool, x: Int)\n begin\n if flag\n match begin\n x / 0\n x\n end\n 0 => true\n _ => false\n end\n else\n x\n end\n end\nend\n",Facts),
    private_comparison(Facts,[supported]),
    selectchk(signature(F,choose,Ps,int,[],true),Facts,signature(F,choose,Ps,bool,[],true),Edited),
    catch(private_comparison(Edited,_),error(invalid_certificate(test,result(F),Detail),_),true),
    assertion(Detail == private_type(int,bool)).

private_joined_match_scrutinee(Divisor,Pattern,Facts) :-
    format(string(Source),"fn choose(flag: Bool, x: Int)\n let rec = if flag\n {bad: begin\n x % 0\n x\n end, value: x}\n else\n match x / ~d\n _ => {bad: x, value: x}\n end\n end\n match rec\n ~s => x\n _ => x\n end\nend\n",[Divisor,Pattern]),
    module_facts(Source,Facts).

test(private_joined_match_selection_prerequisite,
     [forall(member(case(Divisor,Pattern,Status),[
        case(0,"{value: 0}",excluded), case(1,"{value: 0}",supported),
        case(0,"{value: _}",supported)
     ]))]) :-
    private_joined_match_scrutinee(Divisor,Pattern,Facts),
    exclude(division_refusal_fact,Facts,WithoutRefusalFact),
    private_comparison(WithoutRefusalFact,Statuses), assertion(Statuses == [Status]).

division_refusal_fact(refused_divisor(_,'Divide')).

test(corrupt_private_joined_match_result,
     [throws(error(invalid_certificate(test,result(_),rejected_only(int)),_))]) :-
    private_joined_match_scrutinee(0,"{value: 0}",Facts),
    selectchk(signature(F,choose,Ps,none,[],true),Facts,signature(F,choose,Ps,int,[],true),Changed),
    private_comparison(Changed,_).

match_prefix_lines(Count,Refusal,Prefix) :-
    with_output_to(string(Prefix),forall(between(1,Count,Line),
        ( ( Line == Refusal -> Divisor = 0 ; Divisor = 1 ),
          format("x / ~d\n ",[Divisor]) ))).

match_literal_arms(Count,Arms) :-
    with_output_to(string(Arms),
        ( forall(between(1,Count,Literal),format(" ~d => 1\n",[Literal])), writeln(" _ => 2") )).

test(late_private_match_prefix_refusal) :-
    match_prefix_lines(32,31,Prefix), match_literal_arms(32,Arms),
    private_match_prefix_facts(Prefix,"x",Arms,Facts),
    % The proof must find the non-final line without the diagnostic as evidence.
    selectchk(refused_divisor(_,'Divide'),Facts,WithoutDiagnostic),
    private_comparison(WithoutDiagnostic,Statuses), assertion(Statuses == [excluded]).

test(private_match_prefix_without_value_test,
     [forall(member(Pattern,["_","unexamined"]))]) :-
    match_prefix_lines(32,31,Prefix), format(string(Arms)," ~s => 1\n",[Pattern]),
    private_match_prefix_facts(Prefix,"x",Arms,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported]).

match_prefix_inferences(PrefixCount-ArmCount,Inferences) :-
    match_prefix_lines(PrefixCount,none,Prefix), match_literal_arms(ArmCount,Arms),
    private_match_prefix_facts(Prefix,"x",Arms,Facts),
    statistics(inferences,Before),
    private_comparison(Facts,Statuses),
    statistics(inferences,After), Inferences is After-Before,
    assertion(Statuses == [supported]).

test(private_match_prefix_work_is_additive) :-
    Small = 32, Large = 128,
    match_prefix_inferences(Small-Small,_), % Warm up the proof before counting.
    maplist(match_prefix_inferences,[Small-Small,Large-Small,Small-Large,Large-Large],
        [Base,MorePrefix,MoreArms,MoreBoth]),
    % Growing both axes must not multiply the costs of growing them separately.
    IndependentWork is MorePrefix + MoreArms - 2*Base,
    assertion(2*(MoreBoth - Base) =< 3*IndependentWork).

conditional_source(A,B,Facts) :-
    format(string(Source),"type State\n  Ready\n  Closed\n  Failed\nend\nfn choose(flag: Bool, first: State::Ready, second: State::Closed)\n  if flag\n    ~s\n  else\n    ~s\n  end\nend\n",[A,B]),
    module_facts(Source,Facts).

test(private_conditional_results, [forall(member(A-B,["first"-"second","second"-"first"]))]) :-
    conditional_source(A,B,Facts), private_comparison(Facts,Statuses), assertion(Statuses == [supported]).

test(private_conditional_incompatible_branch) :-
    conditional_source("first","false",Facts),
    memberchk(signature(_,choose,_,_,_,true),Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [unsupported]).

test(corrupt_private_conditional_result,
     [throws(error(invalid_certificate(test,result(_),private_conditional(_,bool)),_))]) :-
    conditional_source("first","second",Facts),
    selectchk(signature(F,choose,Ps,_,[],false),Facts,signature(F,choose,Ps,bool,[],false),Changed),
    private_comparison(Changed,_).

private_branch_aggregate_source(First,Second,Tail,Facts) :-
    format(string(Source),"type State\n Ready\n Closed\n Failed\nend\nfn choose(flag: Bool)\n if flag\n  let value = ~s\n  [Some(value)]\n else\n  let value = ~s\n  ~s\n end\nend\n",[First,Second,Tail]),
    module_facts(Source,Facts).

test(private_conditional_branch_aggregates,
    [forall(member(A-B,["Ready"-"Closed","Closed"-"Ready"]))]) :-
    private_branch_aggregate_source(A,B,"[Some(value)]",Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported]).

test(private_conditional_branch_without_witness) :-
    private_branch_aggregate_source("Ready","Closed","[Some(value)]",Facts),
    selectchk(selected_constructor(_,resolved('State'),'State','Closed'),Facts,Changed),
    private_comparison(Changed,Statuses), assertion(Statuses == [unsupported]).

test(private_conditional_branch_rejected) :-
    private_branch_aggregate_source("Ready","Closed","[Some(false)]",Facts),
    memberchk(signature(_,choose,_,_,_,true),Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [unsupported]).

test(corrupt_private_conditional_branch_aggregate,
    [throws(error(invalid_certificate(test,result(_),private_conditional(_,adt(builtin,'Vec',[bool]))),_))]) :-
    private_branch_aggregate_source("Ready","Closed","[Some(value)]",Facts), Wrong = adt(builtin,'Vec',[bool]),
    selectchk(signature(F,choose,Ps,_,[],false),Facts,signature(F,choose,Ps,Wrong,[],false),Edited),
    selectchk(node(F,N,if,Ids,_,_,[]),Edited,node(F,N,if,Ids,Wrong,Wrong,[]),Changed),
    private_comparison(Changed,_).

private_constructor_source(Before,Tail,Facts) :-
    atomics_to_string(["type State\n  Ready\n  Closed\n  Failed\nend\ntype Pair<T>\n  Paired(T, T)\nend\ntype Wrap\n  Wrapped(State)\n  Empty\nend\ntype Solo\n  Sole(State)\nend\nfn make(first: State::Ready, second: State::Closed)\n",Before,"  ",Tail,"\nend\n"],Source),
    module_facts(Source,Facts).

test(private_constructor_results, [forall(member(Tail,["Paired(first, second)",
    "Paired(second, first)","Paired(1, 2)","Some(Wrapped(Ready))","Some(Sole(Ready))","Sole(Ready)"]))]) :-
    private_constructor_source("",Tail,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported]).

test(private_constructor_without_witness, [forall(member(Before-Tail,
    [""-"Paired(1, true)","  let broken: Int = false\n"-"Paired(first, second)",""-"Some([])"]))]) :-
    private_constructor_source(Before,Tail,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [unsupported]).

private_vector_payload_source(Payloads,Arguments,Caller,Facts) :-
    format(string(Source),"type State\n  Ready\n  Closed\n  Failed\nend\ntype Box<T>\n  Packed(~s)\nend\nfn make()\n  Packed(~s)\nend\n~s",[Payloads,Arguments,Caller]),
    module_facts(Source,Facts).

test(private_vector_payload_results, [forall(member(Templates-Arguments,[
        "T, Vec<T>"-"Ready, [Closed]","Vec<T>, T"-"[Closed], Ready",
        "T, Vec<T>"-"Ready, [Closed, Ready]"]))]) :-
    private_vector_payload_source(Templates,Arguments,"",Facts),
    memberchk(signature(_,make,_,_,[],false),Facts), private_comparison(Facts,[supported]).

test(private_vector_payload_outside_proof, [forall(member(Templates-Args-Caller-Failed,[
        "T, Vec<T>"-"1, [true]"-""-true,
        "T, Vec<T>"-"Ready, []"-""-false,
        "T"-"[1]"-"fn as_value() -> fn() -> Box<Vec<Int>>\n make\nend\n"-false]))]) :-
    private_vector_payload_source(Templates,Args,Caller,Facts),
    memberchk(signature(_,make,_,_,[],Failed),Facts), private_comparison(Facts,[unsupported]).

test(corrupt_private_vector_payload_result,
        [throws(error(invalid_certificate(test,result(_),private_constructor(_,_)),_))]) :-
    private_vector_payload_source("T, Vec<T>","Ready, [Closed]","",Facts),
    Base = adt(resolved('State'),'State',[]),
    Wrong = singleton(adt(resolved('Box'),'Box',[singleton(Base,'Ready')]),'Packed'),
    selectchk(signature(F,make,Ps,_,[],false),Facts,signature(F,make,Ps,Wrong,[],false),Edited),
    memberchk(root(F,expr,N),Edited),
    selectchk(node(F,N,call,C,_,_,[]),Edited,node(F,N,call,C,Wrong,Wrong,[]),Changed),
    private_comparison(Changed,_).

test(corrupt_private_constructor_result,
     [throws(error(invalid_certificate(test,result(_),private_constructor(_,bool)),_))]) :-
    private_constructor_source("","Paired(first, second)",Facts),
    selectchk(signature(F,make,Ps,_,[],false),Facts,signature(F,make,Ps,bool,[],false),Edited),
    memberchk(root(F,expr,N),Edited),
    selectchk(node(F,N,call,Children,_,_,[]),Edited,node(F,N,call,Children,bool,bool,[]),Changed),
    private_comparison(Changed,_).

selected_wrappers(Extra,Order,Facts) :-
    Base = "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\nfn sink(value) -> ()\n ()\nend\n",
    Wrappers = "fn selected()\n let {bad: v} = {bad: renamed}\n if true\n  v\n else\n  v\n end\nend\nfn missing()\n let v = {bad: renamed<Int, Missing>()}.bad\n begin\n  v\n end\nend\n",
    Blocked = " sink(selected())\n sink(missing())\n",
    ( Order == first -> Calls = [Extra,Blocked] ; Calls = [Blocked,Extra] ),
    atomics_to_string(Calls,Body),
    atomics_to_string([Base,Wrappers,"fn run() -> ()\n",Body,"end\n"],Source),
    module_facts(Source,Facts).

test(selected_joint_wrappers, [forall(member(Order,[first,last]))]) :-
    selected_wrappers(" sink(\"clean\")\n",Order,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported,supported,supported]).

test(unseeded_joint_wrappers) :-
    selected_wrappers("",last,Facts), private_comparison(Facts,Statuses),
    assertion(Statuses == [excluded,excluded,excluded]).

test(unknown_joint_source) :-
    selected_wrappers("",last,Facts), selectchk(reference(_,_),Facts,Incomplete),
    private_comparison(Incomplete,Statuses), assertion(Statuses == [unsupported,unsupported,unsupported]).

test(conflicting_joint_callers) :-
    selected_wrappers(" sink(42)\n sink(\"clean\")\n",first,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses = [_,unsupported,unsupported]).

test(corrupt_joint_wrapper, [forall(member(Name,[selected,missing])),
    throws(error(invalid_certificate(test,_,private_type(string,int)),_))]) :-
    selected_wrappers(" sink(\"clean\")\n",last,Facts),
    selectchk(signature(F,Name,[],string,R,B),Facts,signature(F,Name,[],int,R,B),Changed),
    private_comparison(Changed,_).

aggregate_source(Bad,Good,Order,Facts) :-
    Base = "fn original<T, U, effect E>() -> Int effects [net]\n 42\nend\npub fn renamed = original\ntype Pair<A, B>\n Pair(A, B)\nend\nfn sink(value) -> ()\n ()\nend\n",
    atomics_to_string(["fn wrap()\n let x = {bad: renamed}.bad\n ",Bad,"\nend\n"],Wrapper),
    ( Good == "" -> Other = "" ; atomics_to_string([" sink(",Good,")\n"],Other) ),
    Blocked = " sink(wrap())\n",
    ( Order == first -> Calls = [Other,Blocked] ; Calls = [Blocked,Other] ),
    atomics_to_string(Calls,Body),
    atomics_to_string([Base,Wrapper,"fn run() -> ()\n",Body," ()\nend\n"],Source),
    module_facts(Source,Facts).

test(aggregate_orders, [forall((member(Order,[first,last]),member(Bad-Good,[
        "[x]"-"[\"ok\"]", "{(x): 1}"-"{\"ok\": 1}", "{1: x}"-"{1: \"ok\"}",
        "Some(x)"-"Some(\"ok\")", "Pair(x, 1)"-"Pair(\"ok\", 1)"])))]) :-
    aggregate_source(Bad,Good,Order,Facts), private_comparison(Facts,Statuses),
    assertion(Statuses == [supported,supported]).

test(unseeded_aggregate, [forall(member(Bad,["[x]","{(x): 1}","{1: x}"]))]) :-
    aggregate_source(Bad,"",last,Facts), private_comparison(Facts,Statuses),
    assertion(Statuses == [excluded,excluded]).

test(no_aggregate_proof, [forall(member(Bad-Good,["Some(x)"-"","Pair(x, 1)"-"",
        "{1: x}"-"{false: \"ok\"}","[x]"-"[]"]))]) :-
    aggregate_source(Bad,Good,last,Facts), private_comparison(Facts,Statuses),
    assertion(Statuses == [unsupported,unsupported]).

test(corrupt_aggregate, [forall(member(Slot,[sink,wrap])),
        throws(error(invalid_certificate(test,_,private_aggregate(adt(builtin,'Dict',[int,string]),_)),_))]) :-
    aggregate_source("{1: x}","{1: \"ok\"}",last,Facts), Wrong = adt(builtin,'Dict',[string,int]),
    ( Slot == sink ->
        selectchk(signature(F,sink,[param(K,V,false,_)],unit,R,B),Facts,
            signature(F,sink,[param(K,V,false,Wrong)],unit,R,B),Changed)
    ; selectchk(signature(F,wrap,[],_,R,B),Facts,signature(F,wrap,[],Wrong,R,B),Changed) ),
    private_comparison(Changed,_).

saved_source_payloads(Facts) :-
    read_file_to_string('examples/specification/check/generic-joint-public-concrete-payload-locals-json/main.veln',Text,[]),
    module_facts(Text,Facts).

test(saved_payload_rows) :-
    saved_source_payloads(Facts), private_comparison(Facts,[]),
    assertion(memberchk(node(_,_,call,[_],_,unit,[fs]),Facts)).

test(corrupt_saved_row, [forall(member(case(Name,Before,After,Status),[
        case(callback,[],[net],rejected),case(callback,[],[fs],rejected),
        case(good,[db],[],accepted),case(good,[db],[net],accepted)])),
        throws(error(invalid_certificate(test,_,saved_effects(Status,_,After)),_))]) :-
    saved_source_payloads(Facts),
    memberchk(decision(Id,Name,none,true,true,[]),Facts),
    selectchk(node(F,Id,call,[C],Hint,T,Before),Facts,node(F,Id,call,[C],Hint,T,After),Changed),
    private_comparison(Changed,_).

publication_source(Order,Facts) :-
    read_file_to_string('examples/specification/check/generic-joint-public-private-effect-publication-json/main.veln',Source,[]),
    ( Order == original -> Text = Source
    ; sub_string(Source,I,_,_,"fn ask()"), sub_string(Source,J,_,_,"fn accepted()"),
      Len is J-I, sub_string(Source,I,Len,_,Ask), sub_string(Source,0,I,_,Before),
      sub_string(Source,J,_,0,After), atomics_to_string([Ask,Before,After],Text) ),
    module_facts(Text,Facts).

test(callback_publication, [forall(member(Order,[original,first]))]) :-
    once(publication_source(Order,Facts)), private_comparison(Facts,Statuses),
    assertion(Statuses == [supported,excluded,supported,supported]).

project_publication_facts(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/private-publication',
        ['main.veln'],[Facts]).

test(project_callback_publication_distinguishes_same_label_owners) :-
    project_publication_facts(Facts), private_comparison(Facts,[supported,excluded]).

test(project_callback_publication_rejects_corrupted_result,
    [throws(error(invalid_certificate(test,result(_),private_type(int,bool)),_))]) :-
    project_publication_facts(Facts),
    selectchk(signature(F,accepted,[],int,Effects,false),Facts,
        signature(F,accepted,[],bool,Effects,false),Changed),
    private_comparison(Changed,_).

test(project_callback_publication_rejects_corrupted_argument_admission,
    [throws(error(invalid_certificate(test,_,callback_decision(rejected,int)),_))]) :-
    project_publication_facts(Facts),
    selectchk(decision(N,consume,D,true,false,[evidence(A,rejected)]),Facts,
        decision(N,consume,D,true,true,[evidence(A,accepted)]),Changed),
    private_comparison(Changed,_).

test(project_callback_publication_does_not_read_recovered_expectation) :-
    project_publication_facts(Facts),
    memberchk(resolved_local_annotation(N,fn([],none,int,effects(['main::Ask']))),Facts),
    selectchk(node(F,N,K,[],_,Actual,[]),Facts,
        node(F,N,K,[],fn([],none,int,effects(['library::Ask'])),Actual,[]),Changed),
    private_comparison(Changed,[supported,excluded]).

nominal_private_result_facts(Facts) :-
    project_sources('examples/specification/check/generic-joint-public-nominal-private-results',
        ['main.veln'],[Facts]).

test(project_wrapper_results_preserve_existing_witnesses) :-
    nominal_private_result_facts(Facts),
    private_comparison(Facts,[supported,supported,supported,supported,supported,unsupported,unsupported]).

test(wrong_callback_publication, [forall(member(Name,[rejected,local_rejected,accepted,annotation_free])),
        throws(error(invalid_certificate(test,result(_),_),_))]) :-
    publication_source(original,Facts),
    selectchk(signature(F,Name,[],_,L,B),Facts,signature(F,Name,[],bool,L,B),Changed),
    private_comparison(Changed,_).

test(wrong_publication_decision, [forall(member(Kind,[admission,instance,effects])),
        throws(error(invalid_certificate(test,_,callback_decision(_,int)),_))]) :-
    publication_source(original,Facts),
    ( Kind == admission ->
        selectchk(decision(N,consume,D,true,false,As),Facts,decision(N,consume,D,true,true,As),Changed)
    ; Kind == instance ->
        selectchk(instance(C,[int],Rows,int),Facts,instance(C,[string],Rows,int),Changed)
    ; selectchk(node(F,N,call,Cs,E,T,[stdio]),Facts,node(F,N,call,Cs,E,T,[]),Changed) ),
    private_comparison(Changed,_).

private_tail(Tail,Facts) :-
    atomics_to_string(["fn result()\n 42\n ",Tail,"\nend\n"],Source), module_facts(Source,Facts).

non_value_tail("defer ()").
non_value_tail("defer\n  let x = 1\n  ()\n end").
non_value_tail("let ignored = true").

test(non_value_final_statement, [forall(non_value_tail(Tail))]) :-
    private_tail(Tail,Facts), private_comparison(Facts,S), assertion(S == [supported]).

test(discarded_return, [forall(non_value_tail(Tail)),
        throws(error(invalid_certificate(test,result(_),private_type(unit,int)),_))]) :-
    private_tail(Tail,Facts),
    selectchk(signature(F,result,[],unit,L,B),Facts,signature(F,result,[],int,L,B),Changed),
    private_comparison(Changed,_).

test(value_after_defer) :-
    private_tail("defer ()\n true",Facts), private_comparison(Facts,S),
    assertion(memberchk(signature(_,result,[],bool,_,_),Facts)), assertion(S == [supported]).

deferred_body(body,Lines,Lines).
deferred_body(block,Lines,Body) :- format(string(Body), " begin\n~s end\n", [Lines]).

deferred_division(inline,Divisor,"",Expr) :- format(string(Expr), "1 / ~d", [Divisor]).
deferred_division(callee,Divisor,Prefix,"bad()") :-
    format(string(Prefix), "fn bad()\n 1 / ~d\nend\n", [Divisor]).

deferred_recursive_result(Scope,Route,Divisor,Facts) :-
    deferred_division(Route,Divisor,Prefix,Expr),
    format(string(Lines), " let seed = if flag\n 1\n else\n sample(true)\n end\n defer\n ~s\n ()\n end\n seed\n", [Expr]),
    deferred_body(Scope,Lines,Body),
    format(string(Source), "~sfn sample(flag: Bool)\n~send\n", [Prefix,Body]),
    module_facts(Source,Facts).

test(private_recursive_result_across_defer_is_unmodeled,
     [forall((member(Scope,[body,block]), member(Route,[inline,callee]), member(Divisor,[0,1])))]) :-
    deferred_recursive_result(Scope,Route,Divisor,Facts),
    ( Route == inline -> Expected = [unsupported] ; Expected = [unsupported,unsupported] ),
    private_comparison(Facts,Statuses), assertion(Statuses == Expected).

test(private_recursive_deferred_boundary_does_not_read_admission) :-
    deferred_recursive_result(block,inline,1,Facts),
    selectchk(decision(N,sample,D,true,true,Args),Facts,decision(N,sample,D,true,false,Args),Changed),
    private_comparison(Changed,Statuses), assertion(Statuses == [unsupported]).

test(private_recursive_deferred_dependency_can_cross_declarations) :-
    module_facts("fn sample(flag: Bool)\n begin\n let seed = if flag\n 1\n else\n peer(flag)\n end\n defer ()\n seed\n end\nend\nfn peer(flag: Bool)\n sample(flag)\nend\n",Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [unsupported,unsupported]).

independent_deferred_tail(body,0," sample(flag)\n 1\n").
independent_deferred_tail(block,0," sample(flag)\n 1\n").
independent_deferred_tail(block,1," {keep: 1, drop: sample(flag)}.keep\n").

test(private_independent_result_across_defer_still_compares,
     [forall(independent_deferred_tail(Scope,Divisor,Tail))]) :-
    format(string(Lines), " defer\n 1 / ~d\n ()\n end\n~s", [Divisor,Tail]),
    deferred_body(Scope,Lines,Body),
    format(string(Source), "fn sample(flag: Bool)\n~send\n", [Body]),
    module_facts(Source,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported]),
    selectchk(signature(F,sample,Params,int,Row,Failed),Facts,
              signature(F,sample,Params,bool,Row,Failed),Changed),
    catch(private_comparison(Changed,_),error(invalid_certificate(test,result(F),Detail),_),true),
    assertion(Detail == private_type(int,bool)).

test(private_selection) :-
    Producer = "fn renamed<T,U>(x: T) -> T\n  x\nend\nfn relay(value)\n  value\nend\nfn run() -> ()\n  let r = {bad: renamed<Int, Missing>(42), good: \"ok\"}\n  let {bad: v} = r\n",
    Bad = "  relay(v)\n",
    forall((member(Good,["  relay(r.good)\n","  relay(match r\n    {good: a} => a\n  end)\n",
                        "  let a = r.good\n  relay(begin\n    a\n  end)\n"]),
            permutation([Bad,Good],[First,Second])),
        ( atomics_to_string([Producer,First,Second,"  ()\nend\n"],Source), module_facts(Source,Facts),
          memberchk(signature(F,relay,[param(_,_,false,string)],string,_,_),Facts),
          memberchk(decision(_,relay,some(F),true,false,[evidence(_,rejected)]),Facts),
          private_comparison(Facts,Statuses), assertion(Statuses == [supported,supported]) )).

rejected_only_source(Extra,Facts) :-
    atomics_to_string(["fn renamed<T,U>(x: T) -> T\n  x\nend\nfn relay(value)\n  value\nend\nfn run() -> ()\n  let r = {bad: renamed<Int, Missing>(42), good: \"ok\"}\n  let {bad: v} = r\n  relay(v)\n",Extra,"  ()\nend\n"],Source),
    module_facts(Source,Facts).

branch_evidence(Alternative,Facts) :-
    atomics_to_string(["fn renamed<T,U>(x: T) -> T\n  x\nend\nfn relay(value)\n  value\nend\nfn run() -> ()\n  let v = renamed<Int, Missing>(42)\n  let a = if true\n    v\n  else\n    v\n  end\n  let b = match 1\n    1 => a\n    _ => ",Alternative,"\n  end\n  relay(begin\n    b\n  end)\n  ()\nend\n"],Source),
    module_facts(Source,Facts).

wrapper_program(Calls,Order,Facts) :-
    Base = "fn renamed<T,U>(x: T) -> T\n  x\nend\nfn relay(value)\n  value\nend\n",
    Inner = "fn wrap()\n  renamed<Int, Missing>(42)\nend\n",
    Outer = "fn pass()\n  wrap()\nend\n",
    atomics_to_string(["fn run() -> ()\n",Calls,"  ()\nend\n"],Run),
    ( Order == forward -> Blocks = [Base,Inner,Outer,Run] ; Blocks = [Run,Outer,Inner,Base] ),
    atomics_to_string(Blocks,Source), module_facts(Source,Facts).

tail_caller(Order,Facts) :-
    Definitions = ["fn renamed<T,U>(x: T) -> T\n  x\nend\n",
                   "fn inner()\n  renamed<Int, Missing>(42)\nend\n",
                   "fn wrap()\n  inner()\nend\n",
                   "fn caller() -> String\n  wrap()\nend\n"],
    ( Order == forward -> Parts = Definitions ; reverse(Definitions,Parts) ),
    atomics_to_string(Parts,Source), module_facts(Source,Facts).

test(written_caller, [forall(member(Order,[forward,reverse]))]) :-
    tail_caller(Order,Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported,supported]).

test(corrupt_caller_target,[forall(member(Name,[inner,wrap])),
        throws(error(invalid_certificate(test,_,private_type(string,int)),_))]) :-
    tail_caller(forward,Facts),
    selectchk(signature(F,Name,[],string,[],Failed),Facts,signature(F,Name,[],int,[],Failed),Changed),
    private_comparison(Changed,_).

test(no_tail_context,[forall(member(Body,["  wrap()\n  \"ok\"", "  defer wrap()", "  defer\n    wrap()\n  end"]))]) :-
    atomics_to_string(["fn wrap()\n  wrap()\nend\nfn caller() -> String\n",Body,"\nend\n"],Source),
    module_facts(Source,Facts), private_comparison(Facts,Statuses),
    assertion(Statuses == [unsupported]).

test(independent_callee_body) :-
    module_facts("fn make()\n  known\nend\nfn known() -> Int\n  1\nend\nfn caller() -> String\n  make()\nend\n",Facts),
    memberchk(signature(_,make,[],fn([],none,int,effects([])),[],false),Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [supported]).

factory_parts(["fn output(n: Int) -> String effects [stdio]\n  \"ok\"\nend\n",
               "fn one()\n  output\nend\n", "fn two()\n  one\nend\n"]).

callback_program(Binding,Read,Order,Facts) :-
    Callback = "fn cb(n, label)\n  label\nend\n",
    format(string(Caller),'fn run() -> fn(Int, String) -> String~n~s  ~w~nend~n',[Binding,Read]),
    ( Order == first -> Parts = [Callback,Caller] ; Parts = [Caller,Callback] ),
    atomics_to_string(Parts,Source), module_facts(Source,Facts).

test(callback_depth) :-
    forall((member(Order,[first,last]),member(Binding-Read,[
        ""-cb, "  let f = cb\n"-f, "  let f = cb\n  let g = f\n"-g,
        "  let f = cb\n  let g = f\n  let h = g\n"-h,
        "  let f = cb\n  let g: fn(Int, String) -> String = f\n  let h = g\n"-h])),
        ( callback_program(Binding,Read,Order,Facts), private_comparison(Facts,Slots),
          assertion(Slots == [supported,supported,supported]) )).

test(shadowed_callback_declaration) :-
    module_facts("fn cb(x)\n x\nend\nfn run(cb: fn(String) -> String) -> fn(String) -> String\n let f = cb\n let g = f\n g\nend\n",Facts),
    memberchk(signature(_,run,_,fn([string],none,string,effects([])),[],false),Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [unsupported,unsupported]).

test(callback_unsupported, [forall(member(Context-Flag,[fn([int,none],none,string,effects([]))-false,
                                                       fn([int,string],none,string,effects([]))-true]))]) :-
    private_comparison([signature(1,cb,[param(k,n,false,none),param(l,m,false,none)],unit,[],false),
        omitted(1,[k,l],false),signature(2,f,[],unit,[],Flag),reference(3,1),
        node(2,3,name([cb]),[],Context,none,[])],Slots),
    assertion(Slots == [unsupported,unsupported]).

test(callback_conflict) :-
    callback_program("",cb,first,Facts),
    memberchk(signature(F,run,_,_,_,_),Facts), memberchk(reference(_,D),Facts),
    private_comparison([reference(101,D),node(F,101,name([cb]),[],
        fn([string,string],none,string,effects([])),none,[])|Facts],Slots),
    assertion(Slots == [conflicting,supported,supported]).

test(corrupt_callback_parameter, [throws(error(invalid_certificate(test,binding(_),private_type(int,string)),_))]) :-
    callback_program("  let f = cb\n",f,last,Facts),
    selectchk(signature(F,cb,[param(K,n,false,int),P],R,E,B),Facts,
              signature(F,cb,[param(K,n,false,string),P],R,E,B),Changed),
    private_comparison(Changed,_).

test(finite_factory_order) :-
    factory_parts(Parts),
    forall(permutation(Parts,Order),
        ( atomics_to_string(Order,Source), module_facts(Source,Facts),
          private_comparison(Facts,Slots), assertion(Slots == [supported,supported]) )),
    module_facts("fn left()\n  right\nend\nfn right()\n  left\nend\n",Cycle),
    private_comparison(Cycle,Empty), assertion(Empty == [unsupported,unsupported]).

test(corrupt_factory, [forall(member(Name-Wrong,[one-string,one-fn([int],none,string,effects([])),
        two-fn([],none,fn([int],none,string,effects([])),effects([stdio]))])),
        throws(error(invalid_certificate(test,result(_),private_callable(_,Wrong)),_))]) :-
    factory_parts(Parts), atomics_to_string(Parts,Source), module_facts(Source,Facts),
    selectchk(signature(F,Name,[],_,[],false),Facts,signature(F,Name,[],Wrong,[],false),Changed),
    private_comparison(Changed,_).

test(closed_wrappers) :-
    Call = "  relay(pass())\n",
    forall(member(Order,[forward,reverse]),
        ( wrapper_program(Call,Order,Only), private_comparison(Only,Empty),
          assertion(Empty == [excluded,excluded,excluded,excluded]),
          forall(permutation([Call,"  relay(\"ok\")\n"],Parts),
              ( atomics_to_string(Parts,Calls), wrapper_program(Calls,Order,Facts),
                private_comparison(Facts,Full),
                assertion(Full == [supported,supported,supported,supported]) )) )),
    wrapper_program("  relay(pass())\n  wrap()\n",forward,Shared),
    private_comparison(Shared,Unknown),
    assertion(Unknown == [unsupported,unsupported,unsupported,unsupported]).

test(corrupt_wrapper,[forall((member(Name,[pass,wrap]),
        member(Extra-Detail,[""-rejected_only(int),"  relay(\"ok\")\n"-private_type(string,int)]))),
        throws(error(invalid_certificate(test,_,Detail),_))]) :-
    string_concat("  relay(pass())\n",Extra,Calls), wrapper_program(Calls,forward,Facts),
    selectchk(signature(F,Name,[],_,[],Failed),Facts,Rest),
    private_comparison([signature(F,Name,[],int,[],Failed)|Rest],_).

saved_result(Initializer,Calls,Facts) :-
    atomics_to_string(["fn renamed<T,U>(x: T) -> T\n  x\nend\nfn relay(value)\n  value\nend\nfn run() -> Result<(), String>\n  let r: Result<Int, String> = ",Initializer,"\n  let x = r?\n",Calls,"  Ok(())\nend\n"],Source),
    module_facts(Source,Facts).

test(saved_result) :-
    Bad = "Ok(renamed<Int, Missing>(42))", Call = "  relay(x)\n",
    saved_result(Bad,Call,Only), private_comparison(Only,Excluded),
    assertion(Excluded == [excluded,excluded]),
    forall(permutation([Call,"  relay(\"ok\")\n"],Order),
        ( atomics_to_string(Order,Calls), saved_result(Bad,Calls,Facts),
          private_comparison(Facts,Checked), assertion(Checked == [supported,supported]) )),
    saved_result("Ok(42)",Call,Clean), private_comparison(Clean,Accepted),
    assertion(Accepted == [supported,supported]),
    saved_result("Err(\"no\")",Call,Error), private_comparison(Error,Unknown),
    assertion(Unknown == [unsupported,unsupported]).

test(corrupt_saved_result,[forall(member(P-T,[int-none,none-int])),
     throws(error(invalid_certificate(test,_,rejected_only(int)),_))]) :-
    saved_result("Ok(renamed<Int, Missing>(42))","  relay(x)\n",Facts),
    selectchk(signature(F,relay,[param(K,value,false,none)],none,[],true),Facts,Rest),
    private_comparison([signature(F,relay,[param(K,value,false,P)],T,[],true)|Rest],_).

projection(some,"Option<Int>","Some(~s)","Some(x)").
projection(ok,"Result<Int, String>","Ok(~s)","Ok(x)").
projection(err,"Result<String, Int>","Err(~s)","Err(x)").
projection(head,"List<Int>","Cons(~s, Cons(42, Nil))","Cons(x, _)").
projection(nested,"List<Int>","Cons(42, Cons(~s, Nil))","Cons(_, Cons(x, _))").

projected(Case,Producer,Calls,Facts) :-
    projection(Case,Type,Constructor,Pattern), format(string(Value),Constructor,[Producer]),
    atomics_to_string(["fn renamed<T,U>(x: T) -> T\n  x\nend\nfn relay(value)\n  value\nend\nfn run() -> ()\n  let r: ",
        Type," = ",Value,"\n  let v = match r\n    ",Pattern," => x\n    _ => ",Producer,"\n  end\n",Calls,"  ()\nend\n"],Source),
    module_facts(Source,Facts).

test(projected_payload,[forall(projection(Case,_,_,_))]) :-
    Bad = "renamed<Int, Missing>(42)", Call = "  relay(v)\n",
    projected(Case,Bad,Call,Only), private_comparison(Only,Empty),
    assertion(Empty == [excluded,excluded]),
    forall(permutation([Call,"  relay(\"ok\")\n"],Order),
        ( atomics_to_string(Order,Calls), projected(Case,Bad,Calls,Facts),
          private_comparison(Facts,Checked), assertion(Checked == [supported,supported]) )),
    projected(Case,"42",Call,Clean), private_comparison(Clean,Accepted),
    assertion(Accepted == [supported,supported]).

test(corrupt_projected_admission,[throws(error(invalid_certificate(test,_,uncommitted_argument(_,_,_)),_))]) :-
    projected(err,"renamed<Int, Missing>(42)","  relay(v)\n",Facts),
    selectchk(decision(N,relay,D,true,false,[evidence(A,rejected)]),Facts,Rest),
    private_comparison([decision(N,relay,D,true,true,[evidence(A,accepted)])|Rest],_).

test(corrupt_projected_slot,[forall(member(P-T,[int-none,none-int])),
     throws(error(invalid_certificate(test,_,rejected_only(int)),_))]) :-
    projected(nested,"renamed<Int, Missing>(42)","  relay(v)\n",Facts),
    selectchk(signature(F,relay,[param(K,value,false,none)],none,[],true),Facts,Rest),
    private_comparison([signature(F,relay,[param(K,value,false,P)],T,[],true)|Rest],_).

test(refused_alternatives) :-
    branch_evidence("v",Refused),
    private_comparison(Refused,Empty), assertion(Empty == [excluded,excluded]),
    branch_evidence("42",Mixed),
    private_comparison(Mixed,Clean), assertion(Clean == [supported,supported]),
    % A missing premise is not a proof of refusal, even with a recovery type.
    selectchk(node(F,N,match,[Base,Arm,_],X,T,R),Refused,Others),
    private_comparison([node(F,N,match,[Base,Arm,99999],X,T,R)|Others],Unknown),
    assertion(Unknown == [unsupported,unsupported]).

test(corrupt_branch_admission,
     [throws(error(invalid_certificate(test,_,uncommitted_argument(_,_,_)),_))]) :-
    branch_evidence("v",Facts),
    selectchk(decision(N,relay,D,true,false,[evidence(A,rejected)]),Facts,Rest),
    private_comparison([decision(N,relay,D,true,true,[evidence(A,accepted)])|Rest],_).

test(rejected_only) :-
    rejected_only_source("  relay(r.bad)\n",Facts),
    private_comparison(Facts,Statuses), assertion(Statuses == [excluded,excluded]),
    rejected_only_source("  relay(r.good)\n",Independent),
    private_comparison(Independent,Clean), assertion(Clean == [supported,supported]).

test(clean_selection_without_failed_producer,
     [forall(permutation(["  relay(42)\n","  relay(if true\n    1\n  else\n    2\n  end)\n"],[First,Second])),
      throws(error(invalid_certificate(test,_,independent_argument(_,_,_)),_))]) :-
    atomics_to_string(["fn relay(x)\n  x\nend\nfn run() -> ()\n",First,Second,"  ()\nend\n"],Source),
    module_facts(Source,Facts), memberchk(node(_,A,if,_,_,_,_),Facts),
    selectchk(decision(N,relay,D,true,true,[evidence(A,accepted)]),Facts,Rest),
    private_comparison([decision(N,relay,D,true,false,[evidence(A,rejected)])|Rest],_).

test(corrupt_independent_argument,
     [forall((member(Extra,["  relay(r.good)\n","  relay(\"ok\")\n"]),
              member(Decision-Status,[false-rejected,false-accepted,true-recovery]))),
      throws(error(invalid_certificate(test,_,independent_argument(_,_,_)),_))]) :-
    rejected_only_source(Extra,Facts),
    selectchk(decision(N,relay,D,true,true,[evidence(A,accepted)]),Facts,Rest),
    private_comparison([decision(N,relay,D,true,Decision,[evidence(A,Status)])|Rest],_).

test(corrupt_uncommitted_evidence,
     [throws(error(invalid_certificate(test,_,uncommitted_argument(_,_,_)),_))]) :-
    rejected_only_source("",Facts),
    selectchk(decision(N,relay,D,true,false,[evidence(A,rejected)]),Facts,Rest),
    private_comparison([decision(N,relay,D,true,true,[evidence(A,accepted)])|Rest],_).

test(corrupt_rejected_slot,[forall(member(P-T,[int-none,none-int])),
     throws(error(invalid_certificate(test,_,rejected_only(int)),_))]) :-
    rejected_only_source("",Facts),
    selectchk(signature(F,relay,[param(K,value,false,none)],none,[],true),Facts,Rest),
    private_comparison([signature(F,relay,[param(K,value,false,P)],T,[],true)|Rest],_).

test(corrupt_private_slot, [forall(member(Param-Return,[int-string,string-none])),
        throws(error(invalid_certificate(test,_,private_type(string,_)),_))]) :-
    recursive_relay(Left,Right,Start), atomics_to_string([Left,Right,Start],Source),
    module_facts(Source,Facts),
    selectchk(signature(F,left,[param(K,x,false,string)],string,[],false),Facts,Others),
    private_comparison([signature(F,left,[param(K,x,false,Param)],Return,[],false)|Others],_).

test(index_preserves_proofs) :-
    rules(Rules), index_rules(Rules,Index),
    findall(K-T-P,derive(Rules,synth([],literal(K),T,row([],[])),P),Expected),
    findall(K-T-P,derive(Index,synth([],literal(K),T,row([],[])),P),Indexed),
    assertion(Indexed == Expected).

test(synthesis_without_observations) :-
    rules(Rules), findall(K-T,derive(Rules,synth([],literal(K),T,row([],[])),_),Answers),
    msort(Answers,Sorted),
    assertion(Sorted == [bool-bool,float-float,int-int,string-string,unit-unit]).

certificate(Facts,Summary) :- certificate_sources([test-Facts],Summary).

certificate_sources(Sources,Summary) :-
    rules(Rules), length(Sources,Count),
    maplist(certificate_source, Sources, Batches),
    append([[case(sample)]|Batches], Flattened),
    append(Flattened,[end_corpus(1,Count)],Values),
    with_output_to(string(Text), (writeln('typing_facts(57).'),
        forall(member(V,Values),format('fact(~q).~n',[V])))),
    setup_call_cleanup(open_string(Text,S),
        with_output_to(string(Summary),check_certificates(Rules,S)), close(S)).

certificate_source(Path-Facts,[source(Path,0)|Values]) :- append(Facts,[end_source],Values).

test(check_module_initializer_result_obligation) :-
    initializer_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"incompatible bool: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual record: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized prefix: 1")).

published_initializer_facts(Facts) :-
    module_facts("let fixed: Int = 7\nlet accepted: Int = fixed\nlet refused: Bool = fixed\nlet via_record: {value: Int} = {value: fixed}\nlet unavailable: Bool = refused\nlet loop_one: Int = loop_two\nlet loop_two: Int = loop_one\n",Facts).

test(check_published_initializer_reads) :-
    published_initializer_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"compatible name: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible name: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual record: 1")),
    findall(Name,(member(node(F,N,name([Name]),[],none,none,[]),Facts),
                  \+ memberchk(module_initializer(F,_,_),Facts),
                  \+ memberchk(module_value_reference(N,_),Facts)),Unobserved),
    assertion(Unobserved == [refused,loop_two,loop_one]).

test(corrupt_published_initializer_context,
     [throws(error(invalid_certificate(test,_,module_initializer_context(bool,int)),_))]) :-
    published_initializer_facts(Facts), memberchk(module_initializer(F,bool,true),Facts),
    memberchk(root(F,expr,N),Facts), selectchk(node(F,N,name([fixed]),[],bool,int,[]),Facts,
              node(F,N,name([fixed]),[],int,int,[]),Changed),
    certificate(Changed,_).

test(corrupt_published_initializer_admission,
     [throws(error(invalid_certificate(test,_,root(name([fixed]),bool,rejected,failed(false))),_))]) :-
    published_initializer_facts(Facts),
    selectchk(module_initializer(F,bool,true),Facts,module_initializer(F,bool,false),Changed),
    certificate(Changed,_).

test(corrupt_module_initializer_body_status,
        [throws(error(invalid_certificate(test,_,root(bool,int,rejected,failed(false))),_))]) :-
    initializer_facts(Facts),
    selectchk(module_initializer(F,int,true),Facts,module_initializer(F,int,false),Changed),
    certificate(Changed,_).

test(check_handler_clause_parameter_reads) :-
    clause_parameter_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 3")),
    assertion(sub_string(Summary,_,_,_,"incompatible local: 1")).

test(corrupt_handler_clause_parameter_identity,
        [throws(error(invalid_certificate(test,_,synthesis(local(_,x),int)),_))]) :-
    clause_parameter_facts(Facts),
    memberchk(handler_clause(G,'Sample',value,[param(Outer,x,false,bool),_,param(Inner,x,false,int)],int,false),Facts),
    selectchk(node(G,N,local(Inner,x),[],int,int,[]),Facts,node(G,N,local(Outer,x),[],int,int,[]),Changed),
    certificate(Changed,_).

test(check_committed_clause_pattern_binding) :-
    clause_match_facts(Facts,F,Key,_), certificate(Facts,Summary),
    selectchk(match_binding(F,Key,int),Facts,Without), certificate(Without,Missing),
    assertion(sub_string(Summary,_,_,_,"no_declaration local: 2")),
    assertion(sub_string(Missing,_,_,_,"no_declaration local: 3")).

test(corrupt_committed_clause_pattern_read,
        [throws(error(invalid_certificate(test,_,synthesis(local(_,kept),bool)),_))]) :-
    clause_match_facts(Facts,F,Key,Read),
    selectchk(node(F,Read,local(Key,kept),[],E,int,[]),Facts,
              node(F,Read,local(Key,kept),[],E,bool,[]),Changed),
    certificate(Changed,_).

test(completed_clause_initializer_declaration) :-
    module_facts("effect Sample\n value() -> Int\nend\nhandler sample() for Sample\n value() => begin\n  let inferred = {}\n  let typed: Dict<String, Int> = inferred\n  0\n end\nend\n",Facts),
    memberchk(handler_clause(F,'Sample',value,[],int,false),Facts),
    memberchk(decompose(_,false,binding(Key,inferred)),Facts),
    assertion(memberchk(completed_local(F,Key,adt(builtin,'Dict',[string,int])),Facts)).

test(check_handler_clause_result_obligation) :-
    handler_clause_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"compatible int: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible bool: 1")),
    assertion(sub_string(Summary,_,_,_,"missing int: 2")).

test(corrupt_handler_clause_body_status,
        [throws(error(invalid_certificate(test,_,root(bool,int,rejected,failed(false))),_))]) :-
    handler_clause_facts(Facts),
    selectchk(handler_clause(F,'Sample',value,Params,int,true),Facts,
              handler_clause(F,'Sample',value,Params,int,false),Changed),
    certificate(Changed,_).

handler_row_facts(Facts) :-
    module_facts("effect Supply\n value() -> Int\nend\neffect Request\n value() -> Int\nend\nhandler supply(x: Int) for Supply\n value() => x\nend\nhandler request() for Request effects [Supply]\n value() => perform Supply::value()\nend\nfn flat() -> Int\n handle perform Request::value() with\n  supply(42),\n  request()\n end\nend\nfn reverse_order() -> Int effects [Supply]\n handle perform Request::value() with\n  request(),\n  supply(42)\n end\nend\nfn outer_argument() -> Int effects [Supply]\n handle handle 0 with request() with supply(perform Supply::value())\nend\nfn wrong_type() -> Int\n handle 0 with supply(false)\nend\nfn wrong_arity() -> Int\n handle 0 with supply()\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(handler_rows_in_written_order) :-
    handler_row_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 4")),
    assertion(sub_string(Summary,_,_,_,"refused handle: 2")).

test(corrupt_handler_row,[throws(error(invalid_certificate(test,_,handler_result(int,['Supply'],[])),_))]) :-
    handler_row_facts(Facts), memberchk(signature(F,reverse_order,_,_,_,_),Facts),
    selectchk(node(F,N,handle(2),Cs,E,T,['Supply']),Facts,node(F,N,handle(2),Cs,E,T,[]),Changed),
    certificate(Changed,_).

test(corrupt_handler_argument_decision,
     [throws(error(invalid_certificate(test,_,handler_admission(entry(0),false,true)),_))]) :-
    handler_row_facts(Facts), memberchk(signature(F,wrong_type,_,_,_,_),Facts),
    memberchk(node(F,N,handle(1),_,_,_,_),Facts),
    selectchk(handler_entry(N,0,H,E,Ps,D,Args,false),Facts,
              handler_entry(N,0,H,E,Ps,D,Args,true),Changed),
    certificate(Changed,_).

handled_block_facts(Facts) :-
    module_facts("effect Ask\n\tvalue() -> Int\nend\n\neffect Pending\n\tflush() -> ()\nend\n\nhandler answer(x: Int) for Ask\n\tvalue() => x\nend\n\nfn cleanup() -> Int effects [Pending]\n\thandle\n\t\tdefer perform Pending::flush()\n\t\tperform Ask::value()\n\twith\n\t\tanswer(42)\n\tend\nend\n\nfn declaration() -> ()\n\thandle\n\t\tlet saved = perform Ask::value()\n\twith\n\t\tanswer(42)\n\tend\nend\n\nfn wrong() -> Int\n\thandle\n\t\t0\n\twith\n\t\tanswer(false)\n\tend\nend\n\nfn good_root() -> Int\n\t1\nend\n\nfn bad_root() -> Int\n\tfalse\nend\n",Facts).

test(handled_block_results_and_cleanup_effects) :-
    handled_block_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 2")),
    assertion(sub_string(Summary,_,_,_,"refused handle: 1")).

test(corrupt_handled_cleanup_row,
     [throws(error(invalid_certificate(test,_,handler_result(int,['Pending'],[])),_))]) :-
    handled_block_facts(Facts), memberchk(signature(F,cleanup,_,_,_,_),Facts),
    selectchk(node(F,N,perform(Effect,flush),[],E,unit,['Pending']),Facts,
              node(F,N,perform(Effect,flush),[],E,unit,[]),Changed),
    certificate(Changed,_).

handler_conditional_facts(Facts) :-
    module_facts("effect Gate\n check() -> Bool\nend\neffect Ask\n value() -> Int\nend\neffect Log\n count() -> Int\nend\nhandler ask(seed: Int) for Ask\n value() => seed\nend\nfn both() -> Int effects [Gate, Log]\n handle\n  if perform Gate::check()\n   perform Ask::value()\n  else\n   perform Log::count()\n  end\n with\n  ask(42)\n end\nend\nfn reject() -> Int effects [Gate, Ask, Log]\n handle\n  if perform Gate::check()\n   perform Ask::value()\n  else\n   perform Log::count()\n  end\n with\n  ask(false)\n end\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(handled_conditional_rows) :-
    handler_conditional_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 1")),
    assertion(sub_string(Summary,_,_,_,"refused handle: 1")).

test(corrupt_conditional_branch_row,
     [throws(error(invalid_certificate(test,_,handler_result(int,['Gate','Log'],['Gate'])),_))]) :-
    handler_conditional_facts(Facts), memberchk(signature(F,both,_,_,_,_),Facts),
    selectchk(node(F,N,perform(Effect,count),[],E,int,['Log']),Facts,
              node(F,N,perform(Effect,count),[],E,int,[]),Changed),
    certificate(Changed,_).

test(conditional_row_rejects_nonboolean_guard) :-
    rules(Rules),
    assertion(\+ derive(Rules,handler_conditional(body(int,[yes]),body(int,[no]),body(int,[no]),_,_),_)).

nested_handler_scope_facts(Facts) :-
    module_facts("effect Outer\n value() -> Int\nend\neffect Inner\n value() -> Int\nend\neffect Kept\n value() -> Int\nend\nhandler outer() for Outer\n value() => 0\nend\nhandler inner() for Inner\n value() => 0\nend\nfn keep(value: Int) -> Int\n value\nend\nfn reject(value: Bool) -> Bool\n value\nend\nfn nested() -> Int effects [Kept]\n handle\n  let unmodeled = [0]\n  handle\n   perform Outer::value()\n   perform Inner::value()\n   perform Kept::value()\n  with\n   inner()\n  end\n with\n  outer()\n end\nend\nfn argument() -> Int effects [Outer]\n keep(handle perform Outer::value() with inner())\nend\nfn rejected_argument() -> Bool effects [Outer]\n reject(handle perform Outer::value() with inner())\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(handler_inside_known_effect_context) :-
    nested_handler_scope_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported handle: 2")).

test(corrupt_handler_residual_under_outer_mask,
     [forall(member(Effects,[[],['Kept','Outer']])),
      throws(error(invalid_certificate(test,_,handler_result(int,['Kept'],_)),_))]) :-
    nested_handler_scope_facts(Facts),
    memberchk(signature(F,nested,_,_,_,false),Facts),
    member(node(F,H,handle(1),[Block],_,_,_),Facts),
    memberchk(handler_entry(H,0,_,'Inner',_,_,_,true),Facts),
    memberchk(node(F,Block,begin,Ops,_,_,_),Facts),
    member(Op,Ops),
    selectchk(node(F,Op,perform(['Kept'],value),[],E,int,['Kept']),Facts,
              node(F,Op,perform(['Kept'],value),[],E,int,Effects),Changed), !,
    certificate(Changed,_).

test(corrupt_handler_residual_in_accepted_argument,
     [throws(error(invalid_certificate(test,_,handler_result(int,['Outer'],[])),_))]) :-
    nested_handler_scope_facts(Facts),
    memberchk(signature(F,argument,_,_,_,false),Facts),
    selectchk(node(F,Op,perform(['Outer'],value),[],E,int,['Outer']),Facts,
              node(F,Op,perform(['Outer'],value),[],E,int,[]),Changed),
    certificate(Changed,_).

handler_parameter_facts(Facts) :-
    module_facts("type State\n Ready\n Closed\nend\neffect Supply\n value(x: Int) -> Int\nend\nhandler supply(seed: Int) for Supply\n value(x) => seed\nend\nfn ordinary(seed: Int) -> Int\n handle perform Supply::value(seed) with supply(seed)\nend\nfn refined(state: State) -> State\n match state\n  Ready => handle state with supply(0)\n  Closed => state\n end\nend\nfn shadowed(seed: Int) -> Int\n let saved: Int = seed\n handle perform Supply::value(saved) with supply(seed)\nend\nfn failed(seed: Int) -> Int\n let bad: String = 0\n handle perform Supply::value(seed) with supply(seed)\nend\n",Facts).

handler_nullary_facts(Facts) :-
    module_facts("type Left\n Tag\nend\ntype Right\n Tag\nend\neffect Ask\n value() -> Int\nend\nhandler answer(mode: Left) for Ask\n value() => 7\nend\nfn good() -> Int\n handle perform Ask::value() with answer(Left::Tag)\nend\nfn wrong() -> Int\n handle perform Ask::value() with answer(Right::Tag)\nend\nfn body() -> Left\n handle Left::Tag with answer(Left::Tag)\nend\nfn anchor() -> Int\n 0\nend\nfn rejected() -> Int\n false\nend\n",Facts).

test(handler_uses_selected_nullary_source_constructors) :-
    handler_nullary_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 2")),
    assertion(sub_string(Summary,_,_,_,"refused handle: 1")).

test(corrupt_handler_nullary_context_admission,
    [throws(error(invalid_certificate(test,_,handler_admission(entry(0),false,true)),_))]) :-
    handler_nullary_facts(Facts),
    memberchk(signature(F,wrong,[],int,[],true),Facts),
    memberchk(node(F,H,handle(1),_,_,_,_),Facts),
    selectchk(handler_entry(H,0,Target,Effect,Params,Retained,Args,false),Facts,
              handler_entry(H,0,Target,Effect,Params,Retained,Args,true),Corrupt),
    certificate(Corrupt,_).

test(corrupt_handler_nullary_context_result,
    [throws(error(invalid_certificate(test,_,handler_type(singleton(adt(owner(resolved,'Left'),'Left',[]),'Tag'),bool)),_))]) :-
    handler_nullary_facts(Facts),
    memberchk(signature(F,good,[],int,[],false),Facts),
    K = name(['Left','Tag']),
    selectchk(node(F,N,K,[],E,_,[]),Facts,node(F,N,K,[],E,bool,[]),Corrupt),
    certificate(Corrupt,_).

handler_block_local_facts(Facts) :-
    module_facts("effect Supply\n value(n: Int) -> Int\n cleanup(n: Int) -> ()\nend\neffect Seed\n value() -> Int\nend\nhandler supply() for Supply\n value(n) => n\n cleanup(n) => ()\nend\nfn sample() -> Int effects [Seed]\n handle begin\n  begin\n   let n = false\n   n\n  end\n  let n = perform Seed::value()\n  perform Supply::value(n)\n end with supply()\nend\nfn annotated() -> Int\n handle begin\n  let n: Int = 1\n  perform Supply::value(n)\n end with supply()\nend\nfn cleanup() -> Int\n handle begin\n  defer\n   let n = 1\n   perform Supply::cleanup(n)\n  end\n  0\n end with supply()\nend\nfn anchor() -> Int\n 0\nend\nfn rejected() -> Int\n false\nend\n",Facts).

test(handler_block_reads_earlier_bindings_by_key) :-
    handler_block_local_facts(Facts),
    memberchk(signature(F,sample,[],int,['Seed'],false),Facts),
    memberchk(node(F,_,local(Outer,n),[],_,int,[]),Facts),
    memberchk(node(F,_,local(Inner,n),[],_,bool,[]),Facts),
    assertion(Outer \== Inner),
    memberchk(signature(_,annotated,[],int,[],false),Facts),
    memberchk(signature(_,cleanup,[],int,[],false),Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported handle: 2")).

test(corrupt_handler_block_read,
    [throws(error(invalid_certificate(test,_,handler_type(int,bool)),_))]) :-
    handler_block_local_facts(Facts), memberchk(signature(F,sample,[],int,_,false),Facts),
    selectchk(node(F,N,local(Key,n),[],E,int,[]),Facts,
              node(F,N,local(Key,n),[],E,bool,[]),Corrupt),
    certificate(Corrupt,_).

test(corrupt_handler_block_initializer_row,
    [throws(error(invalid_certificate(test,_,handler_result(int,['Seed'],[])),_))]) :-
    handler_block_local_facts(Facts), memberchk(signature(F,sample,[],int,_,false),Facts),
    selectchk(node(F,N,perform(['Seed'],value),[],E,int,['Seed']),Facts,
              node(F,N,perform(['Seed'],value),[],E,int,[]),Corrupt),
    certificate(Corrupt,_).

handler_root_facts(Facts) :-
    module_facts("effect Supply\n value(n: Int) -> Int\nend\neffect Seed\n value() -> Int\nend\nhandler supply(n: Int) for Supply\n value(x) => n\nend\nfn seed() -> Int effects [Seed]\n perform Seed::value()\nend\nfn sample() -> Int effects [Seed]\n begin\n  let earlier = false\n  earlier\n end\n let earlier = seed()\n handle perform Supply::value(earlier) with supply(earlier)\nend\nfn refused() -> Int\n let earlier = false\n handle 0 with supply(earlier)\nend\nfn annotated() -> Int\n let earlier: Int = 1\n handle 0 with supply(earlier)\nend\nfn with_argument() -> Int\n let earlier = copy(1)\n handle 0 with supply(earlier)\nend\nfn copy(n: Int) -> Int\n n\nend\nfn anchor() -> Int\n 0\nend\nfn rejected() -> Int\n false\nend\n",Facts).

test(handler_reads_preceding_unannotated_root_without_initializer_row) :-
    handler_root_facts(Facts),
    memberchk(signature(F,sample,[],int,['Seed'],false),Facts),
    memberchk(root(F,let(binding(K,earlier),none),Initializer),Facts),
    memberchk(node(F,Initializer,call,_,none,int,['Seed']),Facts),
    memberchk(node(F,H,handle(1),[Body,Argument],_,int,[]),Facts),
    memberchk(node(F,Argument,local(K,earlier),[],_,int,[]),Facts),
    memberchk(node(F,Body,perform(['Supply'],value),[Read],_,int,[]),Facts),
    memberchk(node(F,Read,local(K,earlier),[],_,int,[]),Facts),
    memberchk(handler_entry(H,0,supply,'Supply',[int],[],[Argument],true),Facts),
    memberchk(signature(_,refused,[],int,[],true),Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported handle: 3")).

test(corrupt_handler_root_read,
    [throws(error(invalid_certificate(test,_,handler_type(int,bool)),_))]) :-
    handler_root_facts(Facts), memberchk(signature(F,sample,[],int,_,false),Facts),
    memberchk(node(F,_,handle(1),[_,N],_,int,[]),Facts),
    selectchk(node(F,N,local(Key,earlier),[],E,int,[]),Facts,
              node(F,N,local(Key,earlier),[],E,bool,[]),Corrupt),
    certificate(Corrupt,_).

test(handled_parameter_reads_require_independent_declaration) :-
    handler_parameter_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted handle: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported handle: 3")).

test(corrupt_handled_parameter_read,
     [throws(error(invalid_certificate(test,_,handler_type(int,bool)),_))]) :-
    handler_parameter_facts(Facts), memberchk(signature(F,ordinary,_,_,_,_),Facts),
    memberchk(node(F,_,handle(1),[_,N],_,_,_),Facts),
    selectchk(node(F,N,local(Key,seed),[],E,int,[]),Facts,
              node(F,N,local(Key,seed),[],E,bool,[]),Changed),
    certificate(Changed,_).

nominal_call_facts(Facts) :-
    module_facts("effect Request\n value(x: Int) -> Int\nend\nfn read_it(x: Int) -> Int effects [Request]\n perform Request::value(x)\nend\nfn admitted_call() -> Int effects [Request]\n read_it(4)\nend\nfn refused_call() -> Int\n read_it(false)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(resolved_nominal_invocation_rows) :-
    nominal_call_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 1")),
    assertion(sub_string(Summary,_,_,_,"refused call: 1")).

test(corrupt_nominal_invocation_row,
     [throws(error(invalid_certificate(test,_,direct_effects(['Request'],['Other'])),_))]) :-
    nominal_call_facts(Facts),
    selectchk(node(F,N,call,Cs,E,T,['Request']),Facts,node(F,N,call,Cs,E,T,['Other']),Changed),
    certificate(Changed,_).

imported_nominal_rows(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/nominal-rows',['app.veln'],[Facts]).

test(imported_nominal_invocation_rows_without_body) :-
    imported_nominal_rows(Facts),
    memberchk(external_signature(L,'first.veln',show,_,int,['first::Log',stdio]),Facts),
    memberchk(external_signature(R,'second.veln',show,_,int,['second::Log']),Facts),
    memberchk(declared_nominal_row(L,[stdio],['first::Log']),Facts),
    memberchk(declared_nominal_row(R,[],['second::Log']),Facts),
    assertion(\+ memberchk(performed(_,_,_,_,_,_),Facts)),
    assertion(\+ memberchk(handler_entry(_,_,_,_,_,_,_,_),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 2")),
    assertion(sub_string(Summary,_,_,_,"refused call: 1")).

test(corrupt_imported_nominal_invocation_row,
     [throws(error(invalid_certificate(test,_,direct_effects(['first::Log',stdio],['second::Log',stdio])),_))]) :-
    imported_nominal_rows(Facts),
    selectchk(node(F,N,call,C,E,T,['first::Log',stdio]),Facts,
              node(F,N,call,C,E,T,['second::Log',stdio]),Changed),
    certificate(Changed,_).

test(corrupt_imported_signature_and_invocation_row,
     [throws(error(invalid_certificate(test,_,declared_effects(['first::Log',stdio],['second::Log',stdio])),_))]) :-
    imported_nominal_rows(Facts),
    selectchk(external_signature(D,'first.veln',show,Ps,int,['first::Log',stdio]),Facts,
              external_signature(D,'first.veln',show,Ps,int,['second::Log',stdio]),Edited),
    selectchk(node(F,N,call,C,E,T,['first::Log',stdio]),Edited,
              node(F,N,call,C,E,T,['second::Log',stdio]),Changed),
    certificate(Changed,_).

test(invalid_or_open_declaration_has_no_nominal_row) :-
    module_facts("effect Log\n next() -> Int\nend\nfn unknown() -> Int effects [Log, Missing]\n 1\nend\nfn open<effect E>() -> Int effects [Log, ...E]\n 1\nend\n",Facts),
    assertion(\+ memberchk(declared_nominal_row(_,_,_),Facts)).

projection_without_result_facts(Facts) :-
    module_facts("fn projected(value: Result<Int, String>) -> Int\n let copy = value?\n copy\nend\nfn contextual(value: Result<Int, String>) -> Int\n value?\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(projection_without_enclosing_result) :-
    projection_without_result_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized try: 2")).

test(corrupt_uncontextual_projection,
     [throws(error(invalid_certificate(test,_,payload(int,bool)),_))]) :-
    projection_without_result_facts(Facts),
    selectchk(node(F,N,try,Cs,none,int,[]),Facts,node(F,N,try,Cs,none,bool,[]),Changed),
    certificate(Changed,_).

callsite_facts(Facts) :-
    module_facts("fn line() -> Int callsite\n  callsite.start_line\nend\nfn wrong() -> {other: Int} callsite\n  callsite\nend\nfn ordinary(callsite: Int) -> Int\n  callsite\nend\n",Facts).

test(callsite_reads_and_ordinary_shadow) :-
    callsite_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 1")),
    assertion(sub_string(Summary,_,_,_,"compatible local: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible local: 1")),
    assertion(sub_string(Summary,_,_,_,"0 without a declaration")).

test(corrupt_callsite_type,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,callsite),record(['start_line'-string]))),_))]) :-
    callsite_facts(Facts),
    memberchk(signature(F,wrong,[],record([other-int]),[],true),Facts),
    selectchk(node(F,N,local(K,callsite),[],E,record(_),[]),Facts,
              node(F,N,local(K,callsite),[],E,record(['start_line'-string]),[]),Changed),
    certificate(Changed,_).

stdio_facts(Facts) :-
    module_facts("fn good(text: String) -> () effects [stdio]\n  stdio::print(text)\nend\nfn wrong() -> ()\n  stdio::println(7)\nend\nfn wrong_count() -> ()\n  stdio::eprintln()\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(qualified_stdio_calls) :-
    stdio_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 1")),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")),
    assertion(sub_string(Summary,_,_,_,"target name: 3")).

channel_bounded_inputs(Facts) :-
    module_facts("fn contextual() -> {tx: Sender<String>, rx: Receiver<String>} effects [concurrency]\n  channel::bounded(1)\nend\nfn wrong_capacity() -> () effects [concurrency]\n  let pair = channel::bounded<Int>(false)\n  ()\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(channel_bounded_from_source) :-
    channel_bounded_inputs(Facts), certificate(Facts,Summary),
    forall(member(Expected,["admitted call: 1","refused call: 1","target name: 2","target apply: 1"]),
           assertion(sub_string(Summary,_,_,_,Expected))).

source_channel_bounded_facts(Facts) :-
    module_facts("type Report\n Ready\nend\ntype Other\n Ready\nend\nfn chosen_other(item: Other) -> ()\n ()\nend\nfn sample() -> () effects [concurrency]\n let pair = channel::bounded<Report>(1)\n let bad = channel::bounded<Report>(false)\n let unresolved = channel::bounded<Absent>(1)\n ()\nend\nfn good() -> Int\n 1\nend\nfn wrong() -> Int\n false\nend\n", Facts).

test(channel_bounded_uses_resolved_item) :-
    source_channel_bounded_facts(Facts),
    findall(C, member(resolved_type_arguments(C,[adt(resolved(_),'Report',[])]),Facts), Report),
    assertion(Report = [_,_]),
    memberchk(node(_,Unresolved,apply(['Absent']),_,_,_,_),Facts),
    assertion(\+ memberchk(resolved_type_arguments(Unresolved,_),Facts)),
    certificate(Facts,Summary),
    forall(member(Check,["admitted call: 1","refused call: 1","target apply: 2","unsupported call: 1"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_channel_bounded_source_item,
        [throws(error(invalid_certificate(test,_,bounded_signature(adt(owner(resolved,_),_,[]),_,_,_,true)),_))]) :-
    source_channel_bounded_facts(Facts),
    memberchk(signature(_,chosen_other,[param(_,item,false,adt(resolved(Other),'Other',[]))],unit,[],false),Facts),
    selectchk(resolved_type_arguments(C,[adt(resolved(_),'Report',[])]),Facts,
              resolved_type_arguments(C,[adt(resolved(Other),'Other',[])]),Changed),
    certificate(Changed,_).

test(corrupt_channel_bounded_result,
     [throws(error(invalid_certificate(test,_,bounded_signature(string,_,_,none,true)),_))]) :-
    channel_bounded_inputs(Facts), memberchk(signature(F,contextual,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,Hint,_,[concurrency]),Facts,
              node(F,N,call,Cs,Hint,none,[concurrency]),Changed),
    certificate(Changed,_).

channel_select_many_inputs(Facts) :-
    module_facts("fn choose(rx: List<Receiver<Int>>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select_many_priority(rx)\nend\nfn wrapped(rx: List<Receiver<String>>) -> Result<Option<{index: Int, value: String}>, SelectError> effects [concurrency]\n channel::select_many_timeout_result(rx, 0)\nend\nfn cancel(rx: List<Receiver<Int>>, token: CancelToken) -> Result<Option<{index: Int, value: Int}>, SelectError> effects [time, concurrency]\n channel::select_many_timeout_cancellable(rx, 0, token)\nend\nfn wrong_timeout(rx: List<Receiver<Int>>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select_many_timeout(rx, false)\nend\nfn wrong_token(rx: List<Receiver<Int>>, owner: CancelOwner) -> Result<Option<{index: Int, value: Int}>, SelectError> effects [time, concurrency]\n channel::select_many_timeout_cancellable(rx, 0, owner)\nend\nfn extra(rx: List<Receiver<Int>>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select_many_timeout(rx, 0, 1)\nend\nfn conflicting(rx: List<Receiver<Int>>) -> Option<{index: Int, value: Bool}> effects [concurrency]\n channel::select_many_timeout(rx, 0)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(channel_select_many_compares_known_receivers_and_arguments) :-
    channel_select_many_inputs(Facts), certificate(Facts,Summary),
    forall(member(Check,["admitted call: 3","refused call: 4","target name: 7"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_channel_select_many_result,
        [throws(error(invalid_certificate(test,_,result(adt(builtin,'Option',[record([index-int,value-int])]),
            adt(builtin,'Option',[record([index-int,value-bool])]))),_))]) :-
    channel_select_many_inputs(Facts),
    memberchk(signature(F,choose,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,E,_,[concurrency]),Facts,
              node(F,N,call,Cs,E,adt(builtin,'Option',[record([index-int,value-bool])]),[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_channel_select_many_effect,
        [throws(error(invalid_certificate(test,_,direct_effects([concurrency,time],[concurrency])),_))]) :-
    channel_select_many_inputs(Facts),
    memberchk(signature(F,cancel,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,E,T,[time,concurrency]),Facts,
              node(F,N,call,Cs,E,T,[concurrency]),Changed),
    certificate(Changed,_).

channel_select_pair_inputs(Facts) :-
    module_facts("fn choose(left: Receiver<Int>, right: Receiver<Int>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select(left, right)\nend\nfn wrapped(left: Receiver<String>, right: Receiver<String>) -> Result<Option<{index: Int, value: String}>, SelectError> effects [concurrency]\n channel::select_priority_result(left, right)\nend\nfn cancel(left: Receiver<Int>, right: Receiver<Int>, token: CancelToken) -> Result<Option<{index: Int, value: Int}>, SelectError> effects [time, concurrency]\n channel::select_timeout_cancellable(left, right, 0, token)\nend\nfn wrong_pair(left: Receiver<Int>, right: Receiver<String>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select_priority(left, right)\nend\nfn wrong_timeout(left: Receiver<Int>, right: Receiver<Int>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select_timeout(left, right, false)\nend\nfn wrong_token(left: Receiver<Int>, right: Receiver<Int>, owner: CancelOwner) -> Result<Option<{index: Int, value: Int}>, SelectError> effects [time, concurrency]\n channel::select_timeout_cancellable(left, right, 0, owner)\nend\nfn extra(left: Receiver<Int>, right: Receiver<Int>) -> Option<{index: Int, value: Int}> effects [concurrency]\n channel::select(left, right, 0)\nend\nfn conflicting(left: Receiver<Int>, right: Receiver<Int>) -> Option<{index: Int, value: String}> effects [concurrency]\n channel::select(left, right)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(channel_select_pair_compares_both_receivers_and_controls) :-
    channel_select_pair_inputs(Facts), certificate(Facts,Summary),
    forall(member(Check,["admitted call: 3","refused call: 5","target name: 8"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_channel_select_pair_result,
     [throws(error(invalid_certificate(test,_,result(adt(builtin,'Option',[record([index-int,value-int])]),
                                    adt(builtin,'Option',[record([index-int,value-bool])]))),_))]) :-
    channel_select_pair_inputs(Facts), memberchk(signature(F,choose,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,E,_,[concurrency]),Facts,
              node(F,N,call,Cs,E,adt(builtin,'Option',[record([index-int,value-bool])]),[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_channel_select_pair_effect,
     [throws(error(invalid_certificate(test,_,direct_effects([concurrency,time],[concurrency])),_))]) :-
    channel_select_pair_inputs(Facts), memberchk(signature(F,cancel,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,E,T,[time,concurrency]),Facts,
              node(F,N,call,Cs,E,T,[concurrency]),Changed),
    certificate(Changed,_).

task_join_inputs(Facts) :-
    module_facts("fn joined(work: Task<Int>) -> Result<Int, JoinError> effects [concurrency]\n task::join(work)\nend\nfn extra(work: Task<String>) -> Result<String, JoinError> effects [concurrency]\n task::join(work, 0)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n", Facts).

test(task_join_uses_handle_item) :-
    task_join_inputs(Facts), certificate(Facts,Summary),
    forall(member(Check,["admitted call: 1","refused call: 1","target name: 2"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_task_join_result,
        [throws(error(invalid_certificate(test,_,result(adt(builtin,'Result',[int,_]),adt(builtin,'Result',[bool,_]))),_))]) :-
    task_join_inputs(Facts),
    memberchk(signature(F,joined,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,E,adt(builtin,'Result',[int,Error]),[concurrency]),Facts,
              node(F,N,call,Cs,E,adt(builtin,'Result',[bool,Error]),[concurrency]),Changed),
    certificate(Changed,_).

task_creation_inputs(Facts) :-
    module_facts("fn simple() -> Int\n 1\nend\nfn produce(note: String) -> String effects [db]\n note\nend\nfn duplicate(note: String) -> String effects [concurrency]\n note\nend\nfn start() -> Task<Int> effects [concurrency]\n task::spawn(simple)\nend\nfn start_with() -> Task<String> effects [concurrency, db]\n task::spawn_with(produce, \"ok\")\nend\nfn start_duplicate() -> Task<String> effects [concurrency]\n task::spawn_with(duplicate, \"ok\")\nend\nfn wrong_context() -> Task<String> effects [concurrency, db]\n task::spawn_with(produce, false)\nend\nfn extra() -> Task<Int> effects [concurrency]\n task::spawn(simple, 1)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(task_creation_checks_context_and_combines_distinct_effects) :-
    task_creation_inputs(Facts), certificate(Facts,Summary),
    forall(member(Check,["admitted call: 3","refused call: 2","target name: 5"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_task_creation_result,
     [throws(error(invalid_certificate(test,_,result(adt(owner(resolved,'Task'),'Task',[int]),_)),_))]) :-
    task_creation_inputs(Facts), memberchk(signature(F,start,_,_,_,_),Facts),
    selectchk(node(F,N,call,Cs,E,adt(resolved('Task'),'Task',[int]),[concurrency]),Facts,
              node(F,N,call,Cs,E,adt(resolved('Task'),'Task',[bool]),[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_task_creation_row,
     [throws(error(invalid_certificate(test,_,direct_effects([concurrency,db],[concurrency])),_))]) :-
    task_creation_inputs(Facts), memberchk(signature(F,start_with,_,_,_,_),Facts),
    selectchk(node(F,N,call,Cs,E,T,[concurrency,db]),Facts,
              node(F,N,call,Cs,E,T,[concurrency]),Changed),
    certificate(Changed,_).

explicit_task_creation_inputs(Facts) :-
    module_facts("fn simple() -> Int\n 1\nend\nfn job(note: String) -> String effects [db]\n note\nend\nfn start() -> Task<Int> effects [concurrency]\n task::spawn<Int>(simple)\nend\nfn start_with() -> Task<String> effects [concurrency, db]\n task::spawn_with<String, String>(job, \"ok\")\nend\nfn wrong_item() -> Task<Int> effects [concurrency, db]\n task::spawn_with<Int>(job, \"ok\")\nend\nfn wrong_context() -> Task<String> effects [concurrency, db]\n task::spawn_with<String, Bool>(job, false)\nend\nfn unrelated_type_error() -> Int\n false\nend\n", Facts).

test(explicit_task_creation_checks_values_against_written_slot_order) :-
    explicit_task_creation_inputs(Facts), certificate(Facts,Summary),
    forall(member(Check,["admitted call: 2","refused call: 2","target name: 4","target apply: 4"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_explicit_task_result_uses_written_item_not_job_result,
     [throws(error(invalid_certificate(test,_,result(adt(owner(resolved,'Task'),'Task',[int]),_)),_))]) :-
    explicit_task_creation_inputs(Facts), memberchk(signature(F,wrong_item,_,_,_,true),Facts),
    selectchk(node(F,N,call,Cs,E,adt(resolved('Task'),'Task',[int]),[]),Facts,
              node(F,N,call,Cs,E,adt(resolved('Task'),'Task',[string]),[]),Changed),
    certificate(Changed,_).

test(corrupt_explicit_task_context_cannot_follow_observed_value,
     [throws(error(invalid_certificate(test,_,arguments('task::spawn_with',_,_,_)),_))]) :-
    explicit_task_creation_inputs(Facts), memberchk(signature(F,wrong_context,_,_,_,true),Facts),
    selectchk(node(F,N,bool,[],bool,bool,[]),Facts,
              node(F,N,bool,[],string,bool,[]),Changed),
    certificate(Changed,_).

task_cancellation_inputs(Facts) :-
    module_facts("fn cancel_ok(work: Task<Int>) -> () effects [concurrency]\n task::cancel(work)\nend\nfn cancel_extra(work: Task<String>) -> () effects [concurrency]\n task::cancel(work, 0)\nend\npub fn classified(error: JoinError) -> Bool\n task::join_error_is_cancelled(error)\nend\nfn wrong_classifier(token: CancelToken) -> Bool\n task::join_error_is_cancelled(token)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n", Facts).

test(task_cancellation_compares_handle_and_error_classifier) :-
    task_cancellation_inputs(Facts),
    assertion(memberchk(signature(_,classified,_,bool,[],false),Facts)),
    certificate(Facts,Summary),
    forall(member(Check,["admitted call: 2","refused call: 2","target name: 4"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_task_cancel_extra_argument_effect,
     [throws(error(invalid_certificate(test,_,direct_effects([],[concurrency])),_))]) :-
    task_cancellation_inputs(Facts), memberchk(signature(F,cancel_extra,_,unit,_,_),Facts),
    selectchk(node(F,N,call,Cs,E,unit,[]),Facts,
              node(F,N,call,Cs,E,unit,[concurrency]),Changed),
    certificate(Changed,_).

test(task_classifier_preserves_operand_effects) :-
    module_facts("fn obtain(error: JoinError) -> JoinError effects [stdio]\n stdio::println(\"obtain\")\n error\nend\npub fn classified(error: JoinError) -> Bool effects [stdio]\n task::join_error_is_cancelled(obtain(error))\nend\npub fn missing_effect(error: JoinError) -> Bool\n task::join_error_is_cancelled(obtain(error))\nend\nfn bad_root() -> Int\n false\nend\n", Facts),
    memberchk(signature(F,classified,_,bool,[stdio],false),Facts),
    memberchk(node(F,N,call,[_,Operand],bool,bool,[]),Facts),
    assertion(memberchk(decision(N,'task::join_error_is_cancelled',runtime,true,true,_),Facts)),
    assertion(memberchk(node(F,Operand,call,_,_,_,[stdio]),Facts)),
    assertion(memberchk(signature(_,missing_effect,_,bool,[stdio],true),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 5")).

test(task_classifier_rejects_string_at_frontend) :-
    module_facts("pub fn classify(text: String) -> Bool\n task::join_error_is_cancelled(text)\nend\n", Facts),
    memberchk(signature(F,classify,_,bool,[],true),Facts),
    memberchk(node(F,N,call,_,bool,bool,[]),Facts),
    assertion(memberchk(decision(N,'task::join_error_is_cancelled',runtime,true,false,_),Facts)).

test(corrupt_task_classifier_invocation_effect,
     [throws(error(invalid_certificate(test,_,direct_effects([],[concurrency])),_))]) :-
    task_cancellation_inputs(Facts), memberchk(signature(F,classified,_,bool,[],false),Facts),
    selectchk(node(F,N,call,Cs,E,bool,[]),Facts,
              node(F,N,call,Cs,E,bool,[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_task_classifier_argument_hint,
     [throws(error(invalid_certificate(test,_,arguments('task::join_error_is_cancelled',_,_,_)),_))]) :-
    task_cancellation_inputs(Facts), memberchk(signature(F,wrong_classifier,_,bool,_,_),Facts),
    Token = adt(resolved('CancelToken'),'CancelToken',[]),
    selectchk(node(F,N,local(K,token),[],adt(resolved('JoinError'),'JoinError',[]),Token,[]),Facts,
              node(F,N,local(K,token),[],Token,Token,[]),Changed),
    certificate(Changed,_).

channel_sender_inputs(Facts) :-
    module_facts("fn close_ok(sender: Sender<Int>) -> () effects [concurrency]\n channel::close(sender)\nend\nfn close_extra(sender: Sender<Int>) -> () effects [concurrency]\n channel::close(sender, 0)\nend\nfn clone_conflicting_result(sender: Sender<Int>) -> Sender<String> effects [concurrency]\n channel::clone(sender)\nend\nfn clone_extra(sender: Sender<String>) -> Sender<String> effects [concurrency]\n channel::clone(sender, 0)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(channel_sender_operations_use_the_operand_item) :-
    channel_sender_inputs(Facts), certificate(Facts,Summary),
    forall(member(Expected,["admitted call: 2","refused call: 2","target name: 4"]),
           assertion(sub_string(Summary,_,_,_,Expected))).

test(corrupt_channel_clone_result,
     [throws(error(invalid_certificate(test,_,result(
         adt(owner(resolved,'Sender'),'Sender',[int]),adt(resolved('Sender'),'Sender',[string]))),_))]) :-
    channel_sender_inputs(Facts), memberchk(signature(F,clone_conflicting_result,_,StringSender,_,true),Facts),
    selectchk(node(F,N,call,Cs,StringSender,_,[concurrency]),Facts,
              node(F,N,call,Cs,StringSender,StringSender,[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_channel_close_extra_argument_effect,
     [throws(error(invalid_certificate(test,_,direct_effects([],[concurrency])),_))]) :-
    channel_sender_inputs(Facts), memberchk(signature(F,close_extra,_,unit,_,_),Facts),
    selectchk(node(F,N,call,Cs,E,unit,[]),Facts,
              node(F,N,call,Cs,E,unit,[concurrency]),Changed),
    certificate(Changed,_).

channel_send_inputs(Facts) :-
    module_facts("fn send(tx: Sender<Int>) -> Result<(), SendError> effects [concurrency]\n  channel::send(tx, 1)\nend\nfn mismatch(tx: Sender<Int>) -> Result<(), SendError> effects [concurrency]\n  channel::send(tx, false)\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(channel_send_from_source) :-
    channel_send_inputs(Facts), certificate(Facts,Summary),
    forall(member(Expected,["admitted call: 1","refused call: 1","target name: 2"]),
           assertion(sub_string(Summary,_,_,_,Expected))).

test(corrupt_channel_send_effect,
     [throws(error(invalid_certificate(test,_,direct_effects([],[concurrency])),_))]) :-
    channel_send_inputs(Facts), memberchk(signature(F,mismatch,_,_,_,true),Facts),
    selectchk(node(F,N,call,Cs,E,T,[]),Facts,node(F,N,call,Cs,E,T,[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_channel_send_parameter,
     [throws(error(invalid_certificate(test,_,arguments('channel::send',_,_,_)),_))]) :-
    channel_send_inputs(Facts),
    selectchk(node(F,N,bool,[],int,bool,[]),Facts,node(F,N,bool,[],bool,bool,[]),Changed),
    certificate(Changed,_).

channel_receive_inputs(Facts) :-
    module_facts("fn receive(input: Receiver<Int>) -> Option<Int> effects [concurrency]\n  channel::recv(input)\nend\nfn mismatched(input: Receiver<String>) -> Option<Int> effects [concurrency]\n  channel::recv(input)\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(channel_receive_from_source) :-
    channel_receive_inputs(Facts), certificate(Facts,Summary),
    forall(member(Expected,["admitted call: 1","refused call: 1","target name: 2"]),
           assertion(sub_string(Summary,_,_,_,Expected))).

test(receiver_result_widening_preserves_item) :-
    module_facts("type State\n Ready\n Closed\nend\nfn recv(input: Receiver<State::Ready>) -> Option<State> effects [concurrency]\n channel::recv(input)\nend\nfn pair(a: Receiver<State::Ready>, b: Receiver<State::Ready>) -> Option<{index: Int, value: State}> effects [concurrency]\n channel::select(a, b)\nend\nfn many(xs: List<Receiver<State::Ready>>) -> Option<{index: Int, value: State}> effects [concurrency]\n channel::select_many_priority(xs)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    forall(member(Name,[recv,pair,many]),
        assertion(memberchk(signature(_,Name,_,_,[concurrency],false),Facts))),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 3")).

test(corrupt_channel_receive_result,
     [throws(error(invalid_certificate(test,_,receive_signature(_,_,_,adt(builtin,'Option',[string]),true)),_))]) :-
    channel_receive_inputs(Facts), memberchk(signature(F,receive,_,_,_,false),Facts),
    selectchk(node(F,N,call,Cs,Expected,adt(builtin,'Option',[int]),[concurrency]),Facts,
              node(F,N,call,Cs,Expected,adt(builtin,'Option',[string]),[concurrency]),Changed),
    certificate(Changed,_).

test(corrupt_channel_receive_admission,
     [throws(error(invalid_certificate(test,_,receive_admission(false,true,[],[],_)),_))]) :-
    channel_receive_inputs(Facts),
    selectchk(decision(N,'channel::recv',runtime,true,false,Evidence),Facts,
              decision(N,'channel::recv',runtime,true,true,Evidence),Changed),
    certificate(Changed,_).

test(corrupt_stdio_admission,
     [throws(error(invalid_certificate(test,_,admission(_,rejected,true)),_))]) :-
    stdio_facts(Facts),
    selectchk(decision(N,'stdio::println',runtime,true,false,Args),Facts,
              decision(N,'stdio::println',runtime,true,true,Args),Changed),
    certificate(Changed,_).

test(corrupt_stdio_effects,
     [throws(error(invalid_certificate(test,_,direct_effects([stdio],[])),_))]) :-
    stdio_facts(Facts), memberchk(decision(N,'stdio::print',runtime,_,_,_),Facts),
    selectchk(node(F,N,call,Cs,unit,unit,[stdio]),Facts,node(F,N,call,Cs,unit,unit,[]),Changed),
    certificate(Changed,_).

test(corrupt_stdio_target,
     [throws(error(invalid_certificate(test,_,target(runtime([stdio,print]),_,_,_,_)),_))]) :-
    stdio_facts(Facts),
    selectchk(node(F,N,name([stdio,print]),[],none,none,[]),Facts,
              node(F,N,name([other,print]),[],none,none,[]),Changed),
    certificate(Changed,_).

string_concat_facts(Facts) :-
    module_facts("fn join(left: String) -> String\n  string::concat(left, \"\")\nend\nfn wrong_type() -> String\n  string::concat(7, \"\")\nend\nfn wrong_arity() -> String\n  string::concat(\"\")\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(fixed_string_concat_calls) :-
    string_concat_facts(Facts), certificate(Facts,Summary),
    forall(member(Expected,["admitted call: 1","refused call: 2","target name: 3"]),
           assertion(sub_string(Summary,_,_,_,Expected))).

test(corrupt_string_concat_result,
     [throws(error(invalid_certificate(test,_,result(string,bool)),_))]) :-
    string_concat_facts(Facts), memberchk(decision(N,'string::concat',runtime,true,true,_),Facts),
    selectchk(node(F,N,call,Cs,E,string,[]),Facts,node(F,N,call,Cs,E,bool,[]),Changed),
    certificate(Changed,_).

time_facts(Facts) :-
    module_facts("fn clock() -> Int effects [time]\n  time::monotonic_ms()\nend\nfn deadline() -> Deadline effects [time]\n  time::deadline_after_ms(12)\nend\nfn wait(value: Deadline) -> () effects [time]\n  time::wait_until(value)\nend\nfn wrong() -> Deadline\n  time::deadline_after_ms(false)\nend\nfn wrong_count() -> ()\n  time::wait_until()\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(fixed_time_calls) :-
    time_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 3")),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")),
    assertion(sub_string(Summary,_,_,_,"target name: 5")).

test(ambiguous_time_type_is_not_checked) :-
    module_facts("type Deadline\n  Pretend\nend\nfn wait() -> () effects [time]\n  time::wait_until(Pretend)\nend\nfn clock() -> Int effects [time]\n  time::monotonic_ms()\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 1")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | call | rules | runtime_call_signature | 1 |" )).

test(corrupt_deadline_identity,
     [throws(error(invalid_certificate(test,_,result(adt(owner(resolved,'Deadline'),'Deadline',[]),
           adt(resolved('other::Deadline'),'Deadline',[]))),_))]) :-
    time_facts(Facts), memberchk(decision(N,'time::deadline_after_ms',runtime,_,true,_),Facts),
    selectchk(node(F,N,call,Cs,E,adt(resolved('Deadline'),'Deadline',[]),[time]),Facts,
              node(F,N,call,Cs,E,adt(resolved('other::Deadline'),'Deadline',[]),[time]),Changed),
    certificate(Changed,_).

process_facts(Facts) :-
    module_facts("fn arguments() -> Vec<String> effects [process]\n process::args()\nend\nfn lookup(key: String) -> Option<String> effects [process]\n process::env(key)\nend\nfn directory() -> Result<Path, ProcessError> effects [process]\n process::cwd()\nend\nfn finish() -> () effects [process]\n process::exit(1)\nend\nfn wrong_key() -> Option<String>\n process::env(1)\nend\nfn extra_arg() -> Vec<String>\n process::args(1)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(fixed_process_calls_compare_arguments_and_invocation_effect) :-
    process_facts(Facts), certificate(Facts,Summary),
    forall(member(Check,["admitted call: 4","refused call: 2","target name: 6"]),
        assertion(sub_string(Summary,_,_,_,Check))).

test(corrupt_process_cwd_error_owner,
     [throws(error(invalid_certificate(test,_,result(
         adt(builtin,'Result',[adt(builtin,'Path',[]),adt(owner(resolved,'ProcessError'),'ProcessError',[])]),_)),_))]) :-
    process_facts(Facts), memberchk(decision(N,'process::cwd',runtime,true,true,[]),Facts),
    selectchk(node(F,N,call,Cs,E,adt(builtin,'Result',[Path,Error]),[process]),Facts,
              node(F,N,call,Cs,E,adt(builtin,'Result',[Path,adt(resolved('other::ProcessError'),'ProcessError',[])]),[process]),Changed),
    assertion(Error == adt(resolved('ProcessError'),'ProcessError',[])),
    certificate(Changed,_).

test(corrupt_process_env_refusal_effect,
     [throws(error(invalid_certificate(test,_,direct_effects([],[process])),_))]) :-
    process_facts(Facts), memberchk(decision(N,'process::env',runtime,true,false,_),Facts),
    selectchk(node(F,N,call,Cs,E,T,[]),Facts,
              node(F,N,call,Cs,E,T,[process]),Changed),
    certificate(Changed,_).

test(imported_calls_and_function_values) :-
    project_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 3")),
    assertion(sub_string(Summary,_,_,_,"refused call: 1")),
    assertion(sub_string(Summary,_,_,_,"target apply: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 2")).

test(project_sources_with_the_same_package_relative_path) :-
    project_sources('examples/specification/check/generic-cross-package-source-identity-effect-declared',
                    ['main.veln'],[Facts]),
    findall(Name,member(signature(_,Name,_,_,_,_),Facts),Names),
    assertion(Names == [wrapper,main]),
    memberchk(external_signature(D,'main.veln',emit,_,_,[stdio]),Facts),
    assertion(memberchk(declaration_owner(D,'review/dep','review/dep::main'),Facts)),
    assertion(memberchk(decision(_,emit,some(D),true,true,_),Facts)),
    findall(Node,member(node(_,Node,_,_,_,_,_),Facts),Nodes),
    sort(Nodes,Distinct), assertion(same_length(Nodes,Distinct)).

test(manifest_project_preserves_imported_generic_decisions) :-
    project_sources('examples/specification/check/generic-cross-package-explicit-calls-json',
                    ['main.veln'],[Facts]),
    memberchk(external_signature(D,'api.veln',first,[param(_,_,false,T),param(_,_,false,T)],T,[]),Facts),
    assertion(T = rigid(_,'T')),
    assertion(memberchk(declaration_owner(D,'example/dep','example/dep::api'),Facts)),
    assertion(\+ memberchk(signature(_,first,_,_,_,_),Facts)),
    assertion(memberchk(decision(_,first,some(D),true,false,
                                 [evidence(_,accepted),evidence(_,rejected)]),Facts)),
    assertion(memberchk(decision(_,first,some(D),true,true,
                                 [evidence(_,accepted),evidence(_,accepted)]),Facts)).

test(joint_public_project_preserves_selected_rows) :-
    project_sources('examples/specification/run/generic-joint-public-stable-shared-rows',
                    ['main.veln','consume_210.veln'],[Main,Consume]),
    memberchk(external_signature(D,'consume_210.veln',caller,[],int,[net]),Main),
    assertion(memberchk(decision(_, 'consume_210::caller',some(D),true,true,[]),Main)),
    assertion(\+ memberchk(signature(_,caller,_,_,_,_),Main)),
    assertion(memberchk(signature(_,caller,[],int,[net],false),Consume)).

test(corrupt_import_target,
     [throws(error(invalid_certificate(test,_,target(imported(fixed),_,_,int,_)),_))]) :-
    project_facts(Facts),
    selectchk(node(F,N,name([library,fixed]),[],none,none,[]),Facts,
              node(F,N,name([library,fixed]),[],none,int,[]),Changed),
    certificate(Changed,_).

test(corrupt_import_declaration,
     [throws(error(invalid_certificate(test,_,reference(_,_,_)),_))]) :-
    project_facts(Facts),
    selectchk(external_signature(D,F,fixed,Ps,int,[]),Facts,external_signature(D,F,fixed,Ps,bool,[]),Changed),
    certificate(Changed,_).

test(body_tails_from_source) :-
    module_facts("fn block(x: Int) -> Int\n  begin\n    false\n    x\n  end\nend\nfn choose(b: Bool) -> ()\n  if b\n    let x = 1\n  else\n    defer ()\n  end\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized begin: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized branch: 2")).

test(deferred_expression_tail) :-
    certificate([signature(1,f,[],unit,[],true),deferred(2),root(1,expr,2),
        node(1,2,begin,[3],none,int,[]),node(1,3,int,[],none,int,[]),
        node(1,4,begin,[],none,unit,[]),
        root(1,expr,5),node(1,5,unit,[],unit,unit,[]),
        root(1,expr,6),node(1,6,int,[],unit,int,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized begin: 2")).

test(corrupt_body, [forall(member(case(Facts,Actual,Hint,Error),[
    case([],bool,int,body_result(value(int),bool)),
    case([],int,none,tail_context(int,none)),
    case([decompose(3,false,binding(k,v))],int,none,body_result(empty,int)),
    case([deferred(3)],int,none,body_result(empty,int))])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    append([signature(1,f,[],int,[],false),node(1,2,branch,[3],int,Actual,[])|Facts],
           [node(1,3,int,[],Hint,int,[])],Input), certificate(Input,_).

test(coverage) :-
    certificate([signature(1,f,[],string,[],true),
        root(1,let(binding(k,i),some('Int')),2), node(1,2,int,[],int,int,[]),
        root(1,expr,3),node(1,3,bool,[],string,bool,[]),
        node(4,5,vec,[6],none,none,[]), node(4,6,int,[],none,none,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"2/4 expressions checked (50.00%)")),
    assertion(sub_string(Summary,_,_,_,"1 unsupported, 1 without a synthesized type")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | vec | facts | body_observations | 1 |")),
    assertion(sub_string(Summary,_,_,_,"| missing | int | facts | body_observations | 1 |")).

test(callable_gap_origin_uses_selection_not_spelling_or_admission) :-
    certificate([
        external_signature(20,'dependency.veln',map,[],int,[]),
        external_signature(21,'prelude.veln',map,[],int,[]),
        declaration_owner(21,std,'std::prelude'),
        signature(22,map,[],int,[],false),
        reference(3,20), reference(5,21), reference(6,22),
        blocked_selection(3,call_target,unresolved),
        blocked_selection(8,call_target,unresolved),
        signature(1,f,[],int,[],true),
        node(1,2,call,[3],none,none,[]),node(1,3,name([map]),[],none,none,[]),
        node(1,4,apply(['Int']),[5],none,none,[]),node(1,5,name([map]),[],none,none,[]),
        node(1,6,name([map]),[],none,none,[]),
        node(1,7,call,[8],none,none,[]),node(1,8,name([map]),[],none,none,[]),
        root(1,let(binding(k,i),some('Int')),9),node(1,9,int,[],int,int,[]),
        root(1,expr,10),node(1,10,bool,[],int,bool,[])
    ],Summary),
    forall(member(Row,[
        "| call | invocation | external_source | facts | call_decision | 1 |",
        "| name | target | external_source | facts | call_decision | 1 |",
        "| apply | value | prelude | rules | standalone_type_application | 1 |",
        "| name | value | prelude | rules | reference_in_failed_body | 1 |",
        "| name | value | same_source | rules | reference_in_failed_body | 1 |",
        "| call | invocation | not_observed | outside | unresolved_selection | 1 |",
        "| name | target | not_observed | outside | unresolved_selection | 1 |"
    ]), assertion(sub_string(Summary,_,_,_,Row))).

test(handler_gap_requires_in_range_unselected_entry_at_exact_node) :-
    Input = [signature(1,example,[],unit,[],true),
        node(1,2,handle(2),[4],none,unit,[]),
        handler_entry(2,0,selected,'Sample',[int],[],[],false),
        node(1,3,handle(1),[4],none,unit,[]), node(1,4,unit,[],none,unit,[]),
        signature(5,good,[],int,[],false),root(5,expr,6),node(5,6,int,[],int,int,[]),
        signature(7,bad,[],int,[],true),root(7,expr,8),node(7,8,bool,[],int,bool,[])],
    WrongPosition = [handler_selection_failure(2,0,unresolved),
                     handler_selection_failure(2,2,unresolved)|Input],
    certificate(WrongPosition,Without),
    assertion(sub_string(Without,_,_,_,"| unsupported | handle | facts | handler_declaration | 2 |")),
    forall(member(Reason-Detail,[unresolved-unresolved_handler_target,
                                private_companion_target-private_handler_companion_target,
                                quarantined_import-quarantined_handler_import]),
        ( certificate([handler_selection_failure(2,1,Reason)|WrongPosition],Summary),
          format(string(Row),'| unsupported | handle | selection | ~w | 1 |',[Detail]),
          assertion(sub_string(Summary,_,_,_,Row)),
          assertion(sub_string(Summary,_,_,_,"| unsupported | handle | facts | handler_declaration | 1 |")) )).

test(effect_signature_scope_requires_exact_quarantined_declaration) :-
    Input = [signature(1,example,[],int,[],true),
        node(1,2,handle(2),[5],none,int,[]),
        node(1,3,perform(['Sample'],get),[],none,none,[]),
        node(1,4,perform(['Sample'],get),[],none,none,[]),
        node(1,5,int,[],none,int,[]),
        signature(6,good,[],int,[],false),root(6,expr,7),node(6,7,int,[],int,int,[]),
        signature(8,bad,[],int,[],true),root(8,expr,9),node(8,9,bool,[],int,bool,[])],
    Wrong = [handler_signature_gap(2,2,quarantined),operation_signature_gap(5,quarantined)|Input],
    Partial = [handler_signature_gap(2,1,quarantined)|Wrong],
    certificate(Partial,Before),
    assertion(sub_string(Before,_,_,_,"| unsupported | handle | facts | handler_declaration | 1 |")),
    assertion(sub_string(Before,_,_,_,"| unsupported | perform | facts | operation_signature | 2 |")),
    certificate([handler_signature_gap(2,0,incomplete_type),operation_signature_gap(3,incomplete_type)|Partial],Incomplete),
    assertion(sub_string(Incomplete,_,_,_,"| unsupported | handle | facts | incomplete_handler_signature | 1 |")),
    assertion(sub_string(Incomplete,_,_,_,"| unsupported | perform | facts | incomplete_operation_signature | 1 |")),
    certificate([handler_entry(2,0,selected,'Sample',[int],[],[],false),
                 handler_signature_gap(2,0,quarantined),
                 operation_signature_gap(3,quarantined)|Partial],Recovered),
    assertion(sub_string(Recovered,_,_,_,"| unsupported | handle | outside | quarantined_effect_signature | 1 |")),
    assertion(sub_string(Recovered,_,_,_,"| unsupported | perform | outside | quarantined_effect_signature | 1 |")),
    assertion(sub_string(Recovered,_,_,_,"| unsupported | perform | facts | operation_signature | 1 |")),
    assertion(sub_string(Recovered,_,_,_,"3/6 expressions checked (50.00%)")).

test(operation_gap_requires_selection_failure_at_exact_node) :-
    Input = [signature(1,example,[],unit,[],true),
        node(1,2,perform(['Unavailable'],get),[],none,none,[]),
        node(1,3,perform(['Unavailable'],get),[],none,none,[]),
        signature(5,good,[],int,[],false),root(5,expr,6),node(5,6,int,[],int,int,[]),
        signature(7,bad,[],int,[],true),root(7,expr,8),node(7,8,bool,[],int,bool,[])],
    certificate(Input,Without),
    assertion(sub_string(Without,_,_,_,"| unsupported | perform | facts | operation_signature | 2 |")),
    forall(member(Reason-Detail,[unknown_effect-unknown_effect_target,
                                unknown_operation-unknown_effect_operation,
                                private_companion_target-private_effect_target]),
        ( certificate([operation_selection_failure(2,Reason)|Input],Summary),
          format(string(Row),'| unsupported | perform | selection | ~w | 1 |',[Detail]),
          assertion(sub_string(Summary,_,_,_,Row)),
          assertion(sub_string(Summary,_,_,_,"| unsupported | perform | facts | operation_signature | 1 |")),
          assertion(sub_string(Summary,_,_,_,"2/4 expressions checked (50.00%)")) )).

test(operation_gap_does_not_replace_a_selected_operation) :-
    certificate([signature(1,example,[],int,['Sample'],true),
        node(1,2,perform(['Sample'],get),[3],none,int,['Sample']),
        node(1,3,missing,[],none,none,[]),
        performed(2,'Sample',get,[int],int,false),
        operation_selection_failure(2,unknown_operation),
        operation_signature_gap(2,quarantined),
        signature(5,good,[],int,[],false),root(5,expr,6),node(5,6,int,[],int,int,[]),
        signature(7,bad,[],int,[],true),root(7,expr,8),node(7,8,bool,[],int,bool,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"| unsupported | perform | rules | operation_argument_domain | 1 |")),
    assertion(\+ sub_string(Summary,_,_,_,"| unsupported | perform | selection |")).

test(schema_gap_reports_observed_selection_without_excluding_it) :-
    schema_operation_facts(Facts),
    selectchk(schema_selection_failure(N,unresolved),Facts,Without),
    certificate(Without,Summary),
    assertion(sub_string(Summary,_,_,_,"| unsupported | decode | facts | schema_declaration | 1 |")),
    forall(member(Reason-Class-Detail,[
        unresolved-selection-unresolved_schema_target,
        ambiguous-selection-ambiguous_schema_target,
        wrong_kind-selection-wrong_schema_target_kind,
        private-selection-private_schema_target,
        selected_without_helper-rules-schema_helper_eligibility]),
        ( certificate([schema_selection_failure(N,Reason)|Without],Out),
          format(string(Row),'| unsupported | decode | ~w | ~w | 1 |',[Class,Detail]),
          assertion(sub_string(Out,_,_,_,Row)),
          assertion(\+ sub_string(Out,_,_,_,"| unsupported | decode | facts | schema_declaration |")),
          assertion(\+ sub_string(Out,_,_,_,"| unsupported | decode | outside |")),
          assertion(sub_string(Out,_,_,_,"admitted decode: 1")),
          assertion(sub_string(Out,_,_,_,"refused decode: 1")) )).

test(schema_gap_does_not_replace_selected_signature) :-
    certificate([signature(1,example,[],unit,[],true),
        node(1,2,decode,[3,4],none,none,[]),
        node(1,3,missing,[],none,none,[]),node(1,4,missing,[],none,none,[]),
        schema_operation(2,'Wire',binary_decode(record([tag-int])),false),
        schema_selection_failure(2,unresolved),
        signature(5,good,[],int,[],false),root(5,expr,6),node(5,6,int,[],int,int,[]),
        signature(7,bad,[],int,[],true),root(7,expr,8),node(7,8,bool,[],int,bool,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"| unsupported | decode | rules | schema_operand_domain | 1 |")),
    assertion(\+ sub_string(Summary,_,_,_,"| unsupported | decode | selection |")).

test(blocked_selection_at_the_resolver_subject) :-
    module_facts("type Left\n Same(Int)\nend\ntype Right\n Same(Int)\nend\nfn keep(value: Int) -> Int\n value\nend\nfn check() -> Int\n let lost = missing\n let call = unknown<Int>(1)\n let pipe = 1 |> vanished()\n let unclear = Same(1)\n let refused = keep(false)\n Same\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,check,[],int,[],true),Facts),
    memberchk(node(F,Missing,name([missing]),[],_,_,_),Facts),
    memberchk(node(F,Apply,apply(['Int']),[_],_,_,_),Facts),
    memberchk(node(F,Vanished,name([vanished]),[],_,_,_),Facts),
    memberchk(node(F,SameCall,name(['Same']),[],none,none,[]),Facts),
    memberchk(node(F,SameValue,name(['Same']),[],int,none,[]),Facts),
    findall(Id-Namespace-Reason,member(blocked_selection(Id,Namespace,Reason),Facts),Blocked),
    assertion(Blocked == [Missing-value-unresolved,Apply-call_target-unresolved,
                          Vanished-call_target-unresolved,SameCall-call_target-ambiguous,
                          SameValue-value-ambiguous]),
    certificate(Facts,Summary),
    forall(member(Row,["| unsupported | call | outside | unresolved_selection | 2 |",
                       "| unsupported | apply | outside | unresolved_selection | 1 |",
                       "| unsupported | binary | outside | unresolved_selection | 1 |",
                       "| unsupported | call | outside | ambiguous_selection | 1 |",
                       "| unsupported | name | outside | ambiguous_selection | 2 |",
                       "| unsupported | name | outside | unresolved_selection | 3 |",
                       "refused call: 1"]),assertion(sub_string(Summary,_,_,_,Row))).

test(missing_propagation_requires_exact_blocked_operand) :-
    module_facts("type Left\n Same(Int)\nend\ntype Right\n Same(Int)\nend\nfn ready() -> Result<Int, String>\n Ok(1)\nend\nfn check() -> Result<Int, String>\n let a = absent<Int>()?\n let b = Same(1)?\n let c = ready(absent)?\n Ok(2)\nend\nfn live() -> Result<Int, String>\n Ok(ready()?)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(node(_,Call,call,[Apply],none,none,[]),Facts),
    memberchk(node(_,Apply,apply(['Int']),[_],none,none,[]),Facts),
    selectchk(blocked_selection(Apply,call_target,unresolved),Facts,Without),
    certificate(Facts,Summary),
    forall(member(Row,["| missing | try | outside | unresolved_selection | 1 |",
                       "| missing | try | outside | ambiguous_selection | 1 |",
                       "synthesized try: 2"]),assertion(sub_string(Summary,_,_,_,Row))),
    certificate(Without,Missing),
    assertion(sub_string(Missing,_,_,_,"| missing | try | facts | synthesized_type | 1 |")),
    assertion(\+ sub_string(Missing,_,_,_,"| missing | try | outside | unresolved_selection |")),
    memberchk(signature(Ready,ready,[],_,[],false),Facts),
    certificate([decision(Call,ready,some(Ready),true,false,[])|Facts],Selected),
    assertion(sub_string(Selected,_,_,_,"| missing | try | facts | synthesized_type | 1 |")),
    assertion(\+ sub_string(Selected,_,_,_,"| missing | try | outside | unresolved_selection |")).

runtime_constructor_facts(Facts) :-
    module_facts("fn direct(detail: RuntimeDiagnosticDetail) -> RuntimeDiagnostic\n RuntimeDiagnostic(\"sample\", \"message\", detail)\nend\nfn rejected(detail: RuntimeDiagnosticDetail) -> RuntimeDiagnostic\n RuntimeDiagnostic(false, \"message\", detail)\nend\nfn no_context(detail: RuntimeDiagnosticDetail) -> ()\n let result = RuntimeDiagnostic(\"sample\", \"message\", detail)\n ()\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

handled_nominal_call_facts(Facts,Use) :-
    module_facts("effect Ask\n read() -> Int\nend\neffect Other\n read() -> Int\nend\nhandler supplied(value: Int) for Ask\n read() => value\nend\nfn read() -> Int effects [Ask, Other]\n perform Ask::read()\nend\nfn inside() -> Int effects [Other]\n handle begin\n  let retained: Int = read()\n  retained\n end with supplied(1)\nend\nfn construction() -> Int effects [Ask, Other]\n handle 0 with supplied(read())\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,inside,[],int,['Other'],false),Facts),
    memberchk(node(F,Use,call,_,int,int,['Other']),Facts).

test(handled_invocation_residual_is_at_the_call) :-
    handled_nominal_call_facts(Facts,_),
    memberchk(signature(G,construction,[],int,['Ask','Other'],false),Facts),
    assertion(memberchk(node(G,_,call,_,int,int,['Ask','Other']),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 1")).

test(corrupt_retained_call_effect,
     [forall(member(Effects,[[],['Ask','Other']])),
      throws(error(invalid_certificate(test,_,direct_effects(['Other'],Effects)),_))]) :-
    handled_nominal_call_facts(Facts,N),
    selectchk(node(F,N,call,Cs,H,A,['Other']),Facts,node(F,N,call,Cs,H,A,Effects),Changed),
    certificate(Changed,_).

committed_nominal_call_facts(Facts,F,N) :-
    module_facts("effect Ask\n read() -> Int\nend\nhandler supplied() for Ask\n read() => 2\nend\nfn read() -> Int effects [Ask]\n perform Ask::read()\nend\nfn keep(value: Int, flag: Bool) -> Int\n value\nend\nfn committed() -> Int effects [Ask]\n keep(begin\n  1\n  read()\n end, true)\nend\nfn refused() -> Int effects [Ask]\n keep(read(), 1)\nend\nfn handled() -> Int\n handle keep(read(), true) with supplied()\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,committed,[],int,['Ask'],false),Facts),
    memberchk(node(F,N,call,[_],int,int,['Ask']),Facts).

test(nominal_call_row_in_a_committed_argument) :-
    committed_nominal_call_facts(Facts,_,_),
    memberchk(signature(F,refused,[],int,['Ask'],true),Facts),
    memberchk(signature(G,handled,[],int,[],false),Facts),
    forall(member(Body-Status,[F-false,G-true]),
        ( memberchk(node(Body,Outer,call,[_,Inner,_],_,_,_),Facts),
          assertion(memberchk(decision(Outer,keep,some(_),true,Status,_),Facts)),
          assertion(memberchk(decision(Inner,read,some(_),true,true,[]),Facts)) )),
    certificate(Facts,Summary),
    forall(member(Row,["admitted call: 3", "refused call: 1", "unsupported call: 2",
                       "| unsupported | call | rules | effectful_call | 2 |"]),
        assertion(sub_string(Summary,_,_,_,Row))).

test(corrupt_nominal_call_row_in_a_committed_argument,
     [throws(error(invalid_certificate(test,_,direct_effects(['Ask'],[])),_))]) :-
    committed_nominal_call_facts(Facts,F,N),
    selectchk(node(F,N,call,Cs,H,A,['Ask']),Facts,node(F,N,call,Cs,H,A,[]),Changed),
    certificate(Changed,_).

test(runtime_constructor_payloads_at_selected_use) :-
    runtime_constructor_facts(Facts),
    Payloads = [string,string,adt(resolved('RuntimeDiagnosticDetail'),'RuntimeDiagnosticDetail',[])],
    findall(Name-E-P,
        ( member(signature(F,Name,_,_,_,_),Facts),
          member(node(F,N,call,_,E,_,_),Facts),
          memberchk(runtime_constructor(N,P),Facts),
          memberchk(selected_constructor(N,resolved('RuntimeDiagnostic'),'RuntimeDiagnostic','RuntimeDiagnostic'),Facts) ),
        Selections),
    Base = adt(resolved('RuntimeDiagnostic'),'RuntimeDiagnostic',[]),
    assertion(Selections == [direct-Base-Payloads,rejected-Base-Payloads,no_context-none-Payloads]),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 2")).

test(runtime_payloads_never_come_from_the_local_namesake) :-
    module_facts("type RuntimeDiagnostic\n Local(Int)\nend\nfn sample() -> RuntimeDiagnostic\n Local(1)\nend\n",Facts),
    assertion(memberchk(source_adt('RuntimeDiagnostic',[],[variant('Local',[int])]),Facts)),
    memberchk(selected_constructor(N,resolved('RuntimeDiagnostic'),'RuntimeDiagnostic','Local'),Facts),
    assertion(\+ memberchk(runtime_constructor(N,_),Facts)).

test(corrupt_runtime_payload,
     [throws(error(invalid_certificate(test,_,payloads('RuntimeDiagnostic',[string,int,_],_)),_))]) :-
    runtime_constructor_facts(Facts),
    selectchk(runtime_constructor(N,[string,string,D]),Facts,
              runtime_constructor(N,[string,int,D]),Changed),
    certificate(Changed,_).

prelude_constructor_alias_facts(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/prelude-constructor-alias',['app.veln'],[Facts]).

test(selected_constructor_alias_payload) :-
    prelude_constructor_alias_facts(Facts),
    findall(Failed-Terminal,
        ( member(signature(F,_,_,_,_,Failed),Facts), memberchk(root(F,expr,N),Facts),
          memberchk(selected_constructor_alias(N,Terminal),Facts) ),Selections),
    assertion(Selections == [false-'std::bytes::ByteCount',true-'std::bytes::ByteCount']),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 2")).

contextual_runtime_template_facts(Facts) :-
    module_facts("fn decoded(value: Int, count: ByteCount) -> DecodeStep<Int>
  DecodeStep::Decoded(value, count)
end

fn refused(count: ByteCount) -> DecodeStep<Int>
  DecodeStep::Decoded(false, count)
end

fn ready() -> DecodeStep<String>
  DecodeStep::NeedMore(NeedEnd)
end

fn anchor() -> Int
  1
end

fn bad_result() -> Int
  false
end
",Facts).

test(contextual_runtime_template_checks_order_and_unused_type_argument) :-
    contextual_runtime_template_facts(Facts), certificate(Facts,Summary),
    forall(member(Row,["contextual call: 2","incompatible_payload call: 1","target name: 2"]),
        assertion(sub_string(Summary,_,_,_,Row))).

test(corrupt_contextual_runtime_constructor,
     [forall(member(Mutation,[result_type,payload_hint,row])),
      throws(error(invalid_certificate(test,_,constructor(_,_,_)),_))]) :-
    contextual_runtime_template_facts(Facts),
    memberchk(signature(F,decoded,_,_,_,false),Facts), memberchk(root(F,expr,N),Facts),
    memberchk(node(F,N,call,[C,X,Y],Hint,Actual,[]),Facts),
    Wrong = singleton(adt(resolved('DecodeStep'),'DecodeStep',[string]),'Decoded'),
    ( Mutation == result_type ->
        selectchk(node(F,N,call,[C,X,Y],Hint,Actual,[]),Facts,
            node(F,N,call,[C,X,Y],Hint,Wrong,[]),Changed)
    ; Mutation == row ->
        selectchk(node(F,N,call,[C,X,Y],Hint,Actual,[]),Facts,
            node(F,N,call,[C,X,Y],Hint,Actual,[net]),Changed)
    ; memberchk(node(F,X,K,[],int,int,[]),Facts),
      selectchk(node(F,X,K,[],int,int,[]),Facts,node(F,X,K,[],bool,int,[]),Changed) ),
    certificate(Changed,_).

test(runtime_template_without_context_does_not_read_the_result) :-
    contextual_runtime_template_facts(Facts),
    memberchk(signature(F,ready,_,_,_,false),Facts), memberchk(root(F,expr,N),Facts),
    selectchk(node(F,N,call,Cs,Hint,A,[]),Facts,node(F,N,call,Cs,none,A,[]),Changed),
    assertion(Hint \== none), certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"| unsupported | call | rules | constructor_instance_domain | 1 |")).

test(corrupt_constructor_alias_terminal,
     [throws(error(invalid_certificate(test,_,payloads('ByteCount',[string],[int])),_))]) :-
    prelude_constructor_alias_facts(Facts),
    memberchk(selected_constructor(_,resolved(Decoy),'Wrapper','ByteCount'),Facts),
    selectchk(selected_constructor_alias(N,'std::bytes::ByteCount'),Facts,
              selected_constructor_alias(N,Decoy),Changed),
    certificate(Changed,_).

exposed_constructor_facts(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/exposed-constructor',['app.veln'],[Facts]).

test(exposed_constructor_closed_nominal_payload) :-
    exposed_constructor_facts(Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 2")).

test(corrupt_exposed_constructor_payload,
     [throws(error(invalid_certificate(test,_,payloads('ByteChunk',_,_)),_))]) :-
    exposed_constructor_facts(Facts),
    memberchk(signature(F,chunk,_,_,_,false),Facts), memberchk(root(F,expr,N),Facts),
    selectchk(exposed_constructor_payloads(N,[adt(builtin,'Vec',[adt(resolved('Byte'),'Byte',[])])]),Facts,
              exposed_constructor_payloads(N,[adt(builtin,'Vec',[adt(resolved('ByteCount'),'ByteCount',[])])]),Changed),
    certificate(Changed,_).

test(selection_boundary_does_not_transfer_to_other_uses) :-
    certificate([signature(1,f,[],int,[],true),
        node(1,2,call,[3,4],none,none,[]), node(1,3,name([same]),[],none,none,[]),
        blocked_selection(3,value,unresolved),
        node(1,4,name([same]),[],none,none,[]), blocked_selection(4,value,unresolved),
        node(1,5,call,[6],none,none,[]), node(1,6,name([same]),[],none,none,[]),
        node(1,7,apply(['Int']),[8],none,none,[]), node(1,8,name([same]),[],none,none,[]),
        node(1,9,call,[10],none,none,[]), decision(9,same,some(20),true,false,[]),
        node(1,10,name([same]),[],none,none,[]), blocked_selection(10,call_target,ambiguous),
        root(1,expr,11), node(1,11,bool,[],int,bool,[]),
        signature(12,good,[],int,[],false), root(12,expr,13), node(12,13,int,[],int,int,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"| unsupported | name | outside | unresolved_selection | 1 |")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | call | facts | call_decision | 2 |")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | call | facts | callable_signature | 1 |")),
    assertion(\+ sub_string(Summary,_,_,_,"| ambiguous_selection |")),
    assertion(\+ sub_string(Summary,_,_,_,"| call | outside |")),
    assertion(\+ sub_string(Summary,_,_,_,"| apply | outside |")).

test(corrupt, [forall(member(Failed-Node-Error,[
    true-node(1,2,int,[],int,bool,[])-synthesis(int,bool),
    false-node(1,2,int,[],int,int,[log])-invalid_leaf(int,[],[log]),
    false-node(1,2,int,[4],int,int,[])-invalid_leaf(int,[4],[]),
    false-node(1,2,string,[],int,string,[])-root(string,int,rejected,failed(false)),
    false-node(1,3,int,[],int,int,[])-missing_root_node])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    certificate([signature(1,f,[],int,[],Failed),root(1,expr,2),Node],_).

test(operator_result_from_source) :-
    module_facts("fn score(x: Float, y: Float) -> Float\n  -x + y\nend\nfn good() -> Int\n  1\nend\nfn fail() -> Bool\n  1\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized prefix: 1")).

test(equality_admission_from_source) :-
    module_facts("type State\n Ready\n Closed\nend\ntype Box<T>\n Box(T)\nend\ntype Marker<T>\n Marked\nend\ntype Consumer<T>\n Consume(fn(T) -> ())\nend\nfn compatible(narrow: Box<State::Ready>, wide: Box<State>) -> Bool\n narrow == wide\nend\nfn incompatible() -> Bool\n 1 == false\nend\nfn irrelevant(a: Marker<Int>, b: Marker<Bool>) -> Bool\n a == b\nend\nfn contravariant(a: Consumer<State>, b: Consumer<State::Ready>) -> Bool\n a == b\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n", Facts),
    memberchk(signature(F,compatible,_,bool,[],false),Facts),
    memberchk(node(F,_,binary('Equal'),[_,_],_,bool,_),Facts),
    forall(member(Name,[incompatible,irrelevant,contravariant]),
        ( memberchk(signature(G,Name,_,bool,[],true),Facts),
          memberchk(node(G,_,binary('Equal'),[_,R],_,_,_),Facts),
          assertion(memberchk(refused_operator_operand(R),Facts)) )),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 3")),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 1")).

numeric_operand_context_facts(Facts, Call, D, Arg) :-
    module_facts("fn id<T>(x: T) -> T\n x\nend\nfn refused() -> Bool\n -1.0 < id(1)\nend\nfn accepted() -> Bool\n -1.0 < id(1.0)\nend\nfn explicit_int() -> Int\n id<Int>(1) + 2\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,refused,_,bool,[],true),Facts),
    memberchk(node(F,_,binary('Less'),[_,Call],_,_,_),Facts),
    memberchk(decision(Call,id,some(D),true,false,[evidence(Arg,rejected)]),Facts).

test(numeric_operand_context_from_source) :-
    numeric_operand_context_facts(Facts,_,_,_), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 2")).

test(corrupt_numeric_operand_context,
     [forall(member(Kind,[admission,expectation,instance])),
      throws(error(invalid_certificate(test,_,contextual_operand_refusal(_,_,float,_)),_))]) :-
    numeric_operand_context_facts(Facts,Call,D,Arg),
    corrupt_numeric_operand_context(Kind,Facts,Call,D,Arg,Changed),
    certificate(Changed,_).

corrupt_numeric_operand_context(admission,Facts,Call,D,Arg,Changed) :-
    select(decision(Call,id,some(D),true,false,[evidence(Arg,rejected)]),Facts,
           decision(Call,id,some(D),true,true,[evidence(Arg,accepted)]),Changed).
corrupt_numeric_operand_context(expectation,Facts,Call,_,Arg,Changed) :-
    select(node(F,Call,call,[C,Arg],float,none,[]),Facts,node(F,Call,call,[C,Arg],int,none,[]),Changed).
corrupt_numeric_operand_context(instance,Facts,Call,_,Arg,[instance(C,[float],[],float)|Facts]) :-
    memberchk(node(_,Call,call,[C,Arg],_,_,_),Facts).

fixed_numeric_peer_facts(Facts, F, Call, Arg, PeerCall) :-
    module_facts("fn id<T>(x: T) -> T\n x\nend\nfn fixed(x: Float) -> Float\n x\nend\nfn measured() -> Int\n 1\nend\nfn refused() -> Bool\n id(measured()) < (begin\n  if true\n   fixed(1.0) + -1.0\n  else\n   fixed()\n  end\n end)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,refused,_,bool,[],true),Facts),
    memberchk(node(F,_,binary('Less'),[Call,_],_,_,_),Facts),
    memberchk(decision(Call,id,some(_),true,false,[evidence(Arg,rejected)]),Facts),
    memberchk(decision(PeerCall,fixed,some(_),false,false,[]),Facts).

test(fixed_numeric_peer_with_refused_invocation) :-
    fixed_numeric_peer_facts(Facts,_,_,_,_), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 1")).

test(fixed_numeric_peer_ignores_recovered_peer_type,
     [throws(error(invalid_certificate(test,_,contextual_operand_refusal(_,_,float,_)),_))]) :-
    fixed_numeric_peer_facts(Facts,F,Call,Arg,PeerCall),
    select(node(F,PeerCall,call,PeerArgs,_,_,[]),Facts,
           node(F,PeerCall,call,PeerArgs,none,none,[]),Rest),
    select(node(F,Call,call,CallArgs,float,none,[]),Rest,
           node(F,Call,call,CallArgs,int,none,[]),Changed),
    assertion(memberchk(Arg,CallArgs)), certificate(Changed,_).

operator_refusal_facts(Facts) :-
    module_facts("fn wrong_number() -> Int\n  1 + false\nend\nfn wrong_not() -> Bool\n  not 1\nend\nfn unrelated() -> Bool\n  1 + 2\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(operator_refusal_from_source) :-
    operator_refusal_facts(Facts),
    findall(Id,member(refused_operator_operand(Id),Facts),Refused),
    memberchk(signature(F,wrong_number,_,int,[],true),Facts),
    memberchk(node(F,_,binary('Add'),[_,A],_,_,_),Facts),
    memberchk(signature(G,wrong_not,_,bool,[],true),Facts),
    memberchk(node(G,_,prefix('Not'),[B],_,_,_),Facts),
    assertion(Refused == [A,B]),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    assertion(sub_string(Summary,_,_,_,"refused prefix: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 1")).

test(no_specific_refusal_not_checked) :-
    operator_refusal_facts(Facts), exclude(is_operand_refusal,Facts,Edited),
    certificate(Edited,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported binary: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported prefix: 1")).

is_operand_refusal(refused_operator_operand(_)).

test(corrupt_operator_refusal,
     [throws(error(invalid_certificate(test,_,operator_refusal(binary('Add'),[int,int])),_))]) :-
    operator_refusal_facts(Facts),
    memberchk(signature(F,unrelated,_,bool,[],true),Facts),
    memberchk(node(F,_,binary('Add'),[A,_],_,_,_),Facts),
    certificate([refused_operator_operand(A)|Facts],_).

operator_value_facts(Facts) :-
    module_facts("fn small() -> Int\n  2 << 0\nend\nfn large() -> Int\n  2 >>> 64\nend\nfn negative() -> Int\n  2 >> -1\nend\nfn zero() -> Int\n  2 % -0\nend\nfn computed() -> Int\n  2 / (1 - 1)\nend\nfn nested() -> Int\n  2 / (1 % (1 - 1))\nend\nfn other_error() -> Bool\n  2 % -1\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(operator_value_admission_from_source) :-
    operator_value_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 5")),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 5")).

% Bound proof work independently of the compiler process or runner speed.
% Right nesting exercises value evaluation; left nesting exercises type inputs.
test(nested_divisor_certificate_work,
     [forall(member(row(Open,Close,Status),[
         row("1 / (",")",synthesized), row("(",") / 0",refused)
     ]))]) :-
    Depth = 256,
    length(Opens,Depth), maplist(=(Open),Opens),
    length(Closes,Depth), maplist(=(Close),Closes),
    append([["pub fn nested() -> Int\n  "],Opens,["1"],Closes,
            ["\nend\npub fn good() -> Int\n  1\nend\npub fn bad() -> Int\n  false\nend\n"]],Parts),
    atomics_to_string(Parts,Source), module_facts(Source,Facts),
    call_with_inference_limit(certificate(Facts,Summary),500000,Result),
    assertion(Result \== inference_limit_exceeded),
    format(string(Count), '~w binary: ~d', [Status,Depth]),
    assertion(sub_string(Summary,_,_,_,Count)).

% Count the new proof stage, including its lazy declaration index, without
% imposing a wall-clock budget on parsing or other corpus checks.
test(wide_declared_divisor_fields_certificate_work) :-
    Width = 128, numlist(1,Width,Fields),
    maplist(wide_divisor_field,Fields,Types,Pattern,Operations),
    atomics_to_string(Types,", ",Type), atomics_to_string(Pattern,", ",Bindings),
    atomics_to_string(Operations,Body),
    format(string(Source), 'fn f(x: {~s}) -> ()~n  let {~s} = x~n~s  ()~nend~n', [Type,Bindings,Body]),
    module_facts(Source,Facts),
    findall(Right,member(refused_divisor(Right,'Divide'),Facts),Refusals),
    assertion(length(Refusals,Width)),
    rules(Raw), index_rules(Raw,Rules), Budget is 400 * Width,
    setup_call_cleanup(trie_new(I),
        ( direct_calls:index_calls(I,test,Facts),
          call_with_inference_limit(operator_certificates:check_divisor_observations(Rules,I,test,Facts),
                                    Budget,Result),
          assertion(Result \== inference_limit_exceeded) ),
        trie_destroy(I)).

wide_divisor_field(N,Type,Binding,Operation) :-
    format(string(Type), 'f~d: Int', [N]),
    format(string(Binding), 'f~d: v~d', [N,N]),
    format(string(Operation), '  let _ = v~d / 0~n', [N]).

test(wide_constructor_divisor_payloads_are_certified) :-
    Width = 128, numlist(1,Width,Ordinals),
    length(Types,Width), maplist(=('Int'),Types),
    maplist(wide_divisor_payload,Ordinals,Names,Operations),
    atomics_to_string(Types,", ",Payloads), atomics_to_string(Names,", ",Pattern),
    atomics_to_string(Operations,Body),
    format(string(Source), 'type Wide~n  Packed(~s)~nend~nfn run(w: Wide) -> ()~n  let Packed(~s) = w~n~s  ()~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',
           [Payloads,Pattern,Body]),
    module_facts(Source,Facts),
    aggregate_all(count,member(refused_divisor(_,'Divide'),Facts),Count),
    assertion(Count == Width),
    certificate(Facts,Summary),
    format(string(Refused),'- refused binary: ~d~n',[Width]),
    assertion(sub_string(Summary,_,_,_,Refused)).

% Both the number of generic parameters and selected value arguments grow
% with Width. Require actual proofs, not simply an absence of mismatches.
test(wide_generic_constructor_divisor_payloads_share_substitution) :-
    Width = 128, numlist(1,Width,Ordinals),
    maplist(wide_generic_divisor_parameter,Ordinals,Parameters),
    maplist(wide_divisor_payload,Ordinals,Names,Operations),
    length(Values,Width), maplist(=('1'),Values),
    atomics_to_string(Parameters,", ",Types), atomics_to_string(Names,", ",Pattern),
    atomics_to_string(Values,", ",Arguments),
    atomics_to_string(Operations,Body),
    format(string(Source), 'type Wide<~s>~n  Packed(~s)~nend~nfn run() -> ()~n  let Packed(~s) = Packed(~s)~n~s  ()~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',
           [Types,Types,Pattern,Arguments,Body]),
    module_facts(Source,Facts),
    rules(Raw), index_rules(Raw,Rules), Budget is 900 * Width,
    current_prolog_flag(occurs_check,Previous),
    setup_call_cleanup(set_prolog_flag(occurs_check,true),
        setup_call_cleanup(trie_new(I),
            ( direct_calls:index_calls(I,test,Facts),
              call_with_inference_limit(operator_certificates:check_divisor_observations(Rules,I,test,Facts),
                                        Budget,Result),
              assertion(Result \== inference_limit_exceeded) ),
            trie_destroy(I)),
        set_prolog_flag(occurs_check,Previous)),
    certificate(Facts,Summary),
    format(string(Refused),'- refused binary: ~d~n',[Width]),
    assertion(sub_string(Summary,_,_,_,Refused)),
    once(selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic)),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

wide_generic_divisor_parameter(N,Name) :- format(string(Name),'T~d',[N]).

wide_divisor_payload(N,Name,Operation) :-
    format(string(Name),'v~d',[N]),
    format(string(Operation),'  let _ = ~s / 0~n',[Name]).

test(constructor_divisor_selects_record_branch,
     [forall(member(row(Pattern,Input,Outcome),[
         row("{a: Box(n, y), b: missing}","{a: Box(1, {flag: true})}",refused),
         row("{a: Box(n, y), b: overlap}","{a: Box(1, {flag: true}), b: true}",refused),
         row("{a: Box(n, y), a: _}","{a: Box(1, {flag: true})}",refused),
         row("{a: _, a: Box(n, y)}","{a: Box(1, {flag: true})}",blocked),
         row("{a: Box(n, {missing: y})}","{a: Box(1, {flag: true})}",blocked),
         row("{a: Box(n, overlap), b: missing}","{a: Box(1, {flag: true})}",blocked)
     ]))]) :-
    format(string(Source), 'type Box~n  Box(Int, {flag: Bool})~nend~nfn run(overlap: Bool) -> Int~n  let ~s = ~s~n  n / 0~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',
           [Pattern,Input]),
    module_facts(Source,Facts),
    memberchk(node(_,_,binary('Divide'),[_,Right],_,_,_),Facts),
    memberchk(decompose(Site,_,_),Facts),
    certificate(Facts,Summary),
    check_constructor_record_divisor(Outcome,Site,Right,Facts,Summary).

check_constructor_record_divisor(refused,_,Right,Facts,Summary) :-
    assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))),
    % A recovered type or the diagnostic alone cannot identify a constructor.
    selectchk(selected_constructor(_,resolved('Box'),'Box','Box'),Facts,WithoutSelection),
    certificate(WithoutSelection,Partial),
    assertion(sub_string(Partial,_,_,_,"- unsupported binary: 1\n")).
check_constructor_record_divisor(blocked,Site,Right,Facts,Summary) :-
    Refusal = refused_divisor(Right,'Divide'),
    assertion(\+ memberchk(Refusal,Facts)),
    assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
    catch(certificate([Refusal|Facts],_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_pattern('Divide',Site)).

% The width and number of uses increase together. Bound both stages so
% rebuilding the same type eagerly in the first pass does not pass either.
test(wide_selected_result_divisor_certificate_work,
     [forall(member(Form,[pipeline,perform]))]) :-
    Width = 256, numlist(1,Width,Fields),
    selected_divisor_source(Form,Call,_,_),
    maplist(wide_selected_divisor_field(Call),Fields,Types,Operations),
    atomics_to_string(Types,", ",Type), atomics_to_string(Operations,Body),
    selected_divisor_facts(Form,Type,Body,Facts),
    aggregate_all(count,member(refused_divisor(_,'Divide'),Facts),Refusals),
    assertion(Refusals == Width),
    rules(Raw), index_rules(Raw,Rules), IndexBudget is 900 * Width, ProofBudget is 500 * Width,
    setup_call_cleanup(trie_new(I),
        ( call_with_inference_limit(direct_calls:index_calls(I,test,Facts),IndexBudget,IndexResult),
          assertion(IndexResult \== inference_limit_exceeded),
          call_with_inference_limit(operator_certificates:check_divisor_observations(Rules,I,test,Facts),
                                    ProofBudget,ProofResult),
          assertion(ProofResult \== inference_limit_exceeded) ),
        trie_destroy(I)).

wide_selected_divisor_field(Call,N,Type,Operation) :-
    format(string(Type), 'f~d: Int', [N]),
    format(string(Operation), '  let _ = (~s).f~d / 0~n', [Call,N]).

selected_divisor_source(pipeline,"1 |> read()",'fn read(input: Int) -> {~s}~n  missing~nend~n',"").
selected_divisor_source(perform,"perform Supply::read()",'effect Supply~n  read() -> {~s}~nend~n'," effects [Supply]").

selected_divisor_facts(Form,Type,Body,Facts) :-
    selected_divisor_source(Form,_,Declaration,Row),
    format(string(Decl),Declaration,[Type]),
    format(string(Source), '~sfn run() -> ()~s~n~s  ()~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',
           [Decl,Row,Body]),
    module_facts(Source,Facts).

test(selected_result_divisor_observation_mutations,
     [forall((member(Form,[pipeline,perform]), member(row(Type,Divisor,Mutation),[
         row('Int',0,remove), row('Int',1,nonzero), row('Bool',0,non_int)
     ])))]) :-
    selected_divisor_source(Form,Call,_,_),
    format(string(Return),'n: ~w',[Type]),
    format(string(Body),'  let _ = (~s).n / ~d~n',[Call,Divisor]),
    selected_divisor_facts(Form,Return,Body,Facts),
    once(selected_divisor_site(Facts,F,Left,Base,Right)),
    certificate(Facts,_),
    selected_divisor_mutation(Mutation,F,Left,Base,Right,Facts,Edited,Detail),
    catch(certificate(Edited,_),error(invalid_certificate(test,Id,Reason),_),true),
    assertion(Id-Reason == Right-Detail).

selected_divisor_site(Facts,F,Left,Base,Right) :-
    member(node(F,_,binary('Divide'),[Left,Right],_,_,_),Facts),
    memberchk(node(F,Left,field(n),[Base],_,_,_),Facts).

selected_divisor_mutation(remove,_,_,_,Right,Facts,Edited,missing_divisor_refusal('Divide',value(0))) :-
    selectchk(refused_divisor(Right,'Divide'),Facts,Edited).
selected_divisor_mutation(nonzero,_,_,_,Right,Facts,[refused_divisor(Right,'Divide')|Facts],
                          divisor_refusal('Divide',value(1),'Divide')) :-
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)).
selected_divisor_mutation(non_int,F,Left,Base,Right,Facts,[refused_divisor(Right,'Divide')|Edited],
                          non_int_type_evidence('Divide',Base)) :-
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    % Leave only the declaration as evidence against the forged diagnosis.
    selectchk(refused_operator_operand(Left),Facts,Rest),
    selectchk(node(F,Left,field(n),[Base],_,bool,Effects),Rest,
              node(F,Left,field(n),[Base],none,none,Effects),Edited).

test(inferred_pipeline_type_does_not_certify_divisor) :-
    module_facts("fn read(input: Int)\n  {n: input}\nend\nfn run() -> Int\n  (1 |> read()).n / 0\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    once(selected_divisor_site(Facts,_,_,_,Right)),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    forall(member(Observation,[Facts,WithoutDiagnostic]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
             assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')) )).

test(selected_result_requires_its_own_selection,
     [forall(member(Form,[pipeline,perform]))]) :-
    selected_divisor_source(Form,Call,_,_),
    format(string(Body),'  let _ = (~s).n / 0~n  let _ = (~s).n / 0~n',[Call,Call]),
    selected_divisor_facts(Form,"n: Int",Body,Facts),
    findall(Base-Right,selected_divisor_site(Facts,_,_,Base,Right),[_,Base-Right]),
    remove_divisor_site_selection(Form,Base,Facts,Unselected),
    selectchk(refused_divisor(Right,'Divide'),Unselected,WithoutDiagnostic),
    % The unresolved pipeline is itself an unsupported binary as well.
    ( Form == pipeline -> Unsupported = 2 ; Unsupported = 1 ),
    format(string(Count), '- unsupported binary: ~d~n', [Unsupported]),
    forall(member(Observation,[Unselected,WithoutDiagnostic]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
             assertion(sub_string(Summary,_,_,_,Count)) )).

remove_divisor_site_selection(pipeline,Pipe,Facts,Edited) :-
    memberchk(node(_,Pipe,binary('PipeGreater'),[_,Rhs],_,_,_),Facts),
    selectchk(pipeline_decision(Rhs,_,some(_),_,_,_),Facts,Edited).
remove_divisor_site_selection(perform,Perform,Facts,Edited) :-
    selectchk(performed(Perform,_,_,_,_,_),Facts,Edited).

operation_owner_divisor_facts(Facts) :-
    module_facts("effect Supply\n  read(input: Int) -> {n: Int}\nend\neffect Other\n  read() -> {n: Bool}\nend\nfn run() -> () effects [Supply, Other]\n  let _ = (perform Supply::read(false)).n / 0\n  let _ = (perform Supply::read(1)).n / 0\n  let _ = (perform Other::read()).n / 0\n  ()\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(divisor_operation_return_is_shared_by_owner_not_name_or_admission) :-
    operation_owner_divisor_facts(Facts), certificate(Facts,_),
    memberchk(performed(Refused,'Supply',read,[int],record([n-int]),false),Facts),
    once(selected_divisor_site(Facts,_,_,Refused,RefusedRight)),
    selectchk(refused_divisor(RefusedRight,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Reason),_),true),
    assertion(Id-Reason == RefusedRight-missing_divisor_refusal('Divide',value(0))),
    memberchk(performed(Other,'Other',read,[],record([n-bool]),true),Facts),
    once(selected_divisor_site(Facts,F,Left,Other,Right)),
    selected_divisor_mutation(non_int,F,Left,Other,Right,Facts,Forged,Detail),
    catch(certificate(Forged,_),error(invalid_certificate(test,ForgedId,ForgedReason),_),true),
    assertion(ForgedId-ForgedReason == Right-Detail).

test(conflicting_signatures_for_one_selected_operation,
     [forall(member(Params-Return,[[bool]-record([n-int]),[int]-record([n-bool])]))]) :-
    operation_owner_divisor_facts(Facts),
    selectchk(performed(N,'Supply',read,[int],record([n-int]),true),Facts,
              performed(N,'Supply',read,Params,Return,true),Edited),
    catch(certificate(Edited,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == N-conflicting_operation_signature('Supply',read)).

test(no_literal_refusal_without_matching_event) :-
    operator_value_facts(Facts),
    exclude(is_literal_refusal,Facts,Edited), certificate(Edited,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported binary: 2")).

is_literal_refusal(refused_literal_operand(_,_)).

test(literal_shift_rejects_forged_count,
     [throws(error(invalid_certificate(test,_,literal_operator_refusal('ShiftRightLogical',integer(63),shift_out_of_range)),_))]) :-
    operator_value_facts(Facts),
    select(operator_integer_token(R,64),Facts,Rest),
    certificate([operator_integer_token(R,63)|Rest],_).

test(zero_divisor_rejects_wrong_operator,
     [throws(error(invalid_certificate(test,_,divisor_operator_mismatch('Divide','Remainder')),_))]) :-
    operator_value_facts(Facts), select(refused_divisor(R,'Divide'),Facts,Rest),
    certificate([refused_divisor(R,'Remainder')|Rest],_).

test(remainder_rejects_forged_zero_diagnostic,
     [throws(error(invalid_certificate(test,_,divisor_refusal('Remainder',value(-1),'Remainder')),_))]) :-
    operator_value_facts(Facts),
    memberchk(signature(F,other_error,_,bool,[],true),Facts),
    memberchk(node(F,_,binary('Remainder'),[_,R],_,_,_),Facts),
    certificate([refused_divisor(R,'Remainder')|Facts],_).

non_integer_divisor_facts(Body,Facts) :-
    format(string(Source), 'pub fn wrong_type() -> Int~n  ~s~nend~npub fn float_division() -> Float~n  2.0 / 0.0~nend~nfn good_root() -> Int~n  1~nend~nfn bad_root() -> Int~n  false~nend~n', [Body]),
    module_facts(Source,Facts).

test(non_integer_divisor_has_only_the_operand_type_check) :-
    non_integer_divisor_facts("2 % 0.0",Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 1")).

test(remainder_operand_type_refusal_does_not_certify_a_zero_divisor,
     [throws(error(invalid_certificate(test,Right,non_integer_divisor_refusal('Remainder',[int,float],'Remainder')),_))]) :-
    non_integer_divisor_facts("2 % 0.0",Facts),
    memberchk(node(_,_,binary('Remainder'),[_,Right],_,_,_),Facts),
    assertion(memberchk(refused_operator_operand(Right),Facts)),
    certificate([refused_divisor(Right,'Remainder')|Facts],_).

test(divisor_observation_conflicts_with_own_operand_refusal) :-
    non_integer_divisor_facts("2.0 % 0",Facts),
    memberchk(signature(F,wrong_type,_,int,[],true),Facts),
    memberchk(node(F,_,binary('Remainder'),[Left,Right],_,_,_),Facts),
    assertion(memberchk(refused_operator_operand(Left),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    selectchk(node(F,Left,float,[],int,float,[]),Facts,
              node(F,Left,float,[],int,none,[]),MissingType),
    certificate(MissingType,Partial), assertion(sub_string(Partial,_,_,_,"unsupported binary: 1")),
    catch(certificate([refused_divisor(Right,'Remainder')|MissingType],_),
          error(invalid_certificate(test,Id,Detail),_), true),
    assertion(Id-Detail == Right-conflicting_divisor_operand_refusal('Remainder')).

test(divisor_observation_allows_another_operator_refusal_in_same_body) :-
    non_integer_divisor_facts("2.0 % 0\n  2 / 0",Facts),
    memberchk(signature(F,wrong_type,_,int,[],true),Facts),
    memberchk(node(F,_,binary('Remainder'),[Left,_],_,_,_),Facts),
    memberchk(node(F,_,binary('Divide'),[_,Right],_,_,_),Facts),
    assertion(memberchk(refused_operator_operand(Left),Facts)),
    assertion(memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"refused binary: 2")).

test(divisor_observation_conflicts_with_own_operand_resolution_failure) :-
    module_facts("fn f() -> Int\n  missing / 0\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    memberchk(signature(F,f,[],int,[],true),Facts),
    memberchk(node(F,_,binary('Divide'),[Left,Right],_,_,_),Facts),
    assertion(memberchk(blocked_selection(Left,value,unresolved),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"unsupported binary: 1")),
    catch(certificate([refused_divisor(Right,'Divide')|Facts],_),
          error(invalid_certificate(test,Id,Detail),_), true),
    assertion(Id-Detail == Right-conflicting_divisor_operand_selection('Divide',Left,unresolved_selection)).

test(divisor_observation_rejects_composed_recovery_type,
     [forall(member(row(Expr,Op,Witness,Refused,Unsupported),[
         row("(missing + 1) / 0",'Divide',selection(missing,value),0,2),
         row("(true + 1) % (1 - 1)",'Remainder',operand_refusal,1,1),
         row("let n = missing\n n / 0",'Divide',selection(missing,value),0,1),
         row("let rec = {value: true + 1}\n rec.value / 0",'Divide',operand_refusal,1,1),
         row("({inner: {n: true + 1}}).inner.n / 0",'Divide',operand_refusal,1,1),
         row("-(-(missing + 1)) / 0",'Divide',selection(missing,value),0,2),
         row("(absent(1) + 1) / 0",'Divide',selection(absent,call_target),0,2),
         row("(begin\n let _ = x\n true + 1\n end) % (1 - 1)",'Remainder',operand_refusal,1,1),
         row("(if x > 0\n missing + 1\n else\n true + 1\n end) / 0",'Divide',selection(missing,value),1,2),
         row("(match x\n 0 => missing + 1\n _ => true + 1\n end) / 0",'Divide',selection(missing,value),1,2)
     ]))]) :-
    composed_divisor_facts(Expr,Facts,F,Root),
    memberchk(node(F,Root,binary(Op),[_,Right],_,_,_),Facts),
    composed_divisor_witness(Witness,Facts,F,Op,Detail),
    assertion(\+ memberchk(refused_divisor(Right,Op),Facts)),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,Refused),
    assert_binary_classification(Summary,unsupported,Unsupported),
    catch(certificate([refused_divisor(Right,Op)|Facts],_),
          error(invalid_certificate(test,Id,Actual),_), true),
    assertion(Id-Actual == Right-Detail).

% Zero-count classifications are omitted from the certificate summary.
assert_binary_classification(Summary,Status,Count) :-
    ( Count == 0 ->
        format(string(Label),'- ~w binary:',[Status]),
        assertion(\+ sub_string(Summary,_,_,_,Label))
    ; format(string(Line),'- ~w binary: ~d~n',[Status,Count]),
      assertion(sub_string(Summary,_,_,_,Line)) ).

composed_divisor_facts(Expr,Facts,F,Root) :-
    format(string(Source), 'fn fixed(y: Int) -> Int~n y~nend~npub fn f(x: Int) -> Int~n ~s~nend~nfn bad() -> Int~n false~nend~n', [Expr]),
    module_facts(Source,Facts), memberchk(signature(F,f,_,int,[],true),Facts),
    memberchk(root(F,expr,Root),Facts).

composed_divisor_witness(selection(Name,Namespace),Facts,F,Op,
                         conflicting_divisor_operand_selection(Op,Id,unresolved_selection)) :-
    memberchk(node(F,Id,name([Name]),_,_,_,_),Facts),
    assertion(memberchk(blocked_selection(Id,Namespace,unresolved),Facts)).
composed_divisor_witness(operand_refusal,Facts,F,Op,conflicting_divisor_operand_type(Op,Id)) :-
    memberchk(node(F,Id,bool,[],int,bool,_),Facts),
    assertion(memberchk(refused_operator_operand(Id),Facts)).

test(divisor_observation_accepts_independent_operand_type,
     [forall(member(row(Expr,Count,RefusedBinaries),[
         row("(x + 1) / 0",1,1),
         row("(begin\n let _ = missing\n x + 1\n end) / 0",1,1),
         row("(fixed(true + 1) + 1) / 0",1,2),
         row("let n: Int = true + 1\n n / 0",1,2),
         row("({bad: true + 1, value: x}).value / 0",1,2),
         row("({inner: {bad: true + 1, n: x}}).inner.n / 0",1,2),
         row("(if x > 0\n missing + 1\n else\n x + 1\n end) / 0",1,1),
         row("(match x\n 0 => missing + 1\n _ => x + 1\n end) / 0",1,1),
         row("(1 % 0) / 0",2,2)
     ]))]) :-
    composed_divisor_facts(Expr,Facts,F,Root),
    memberchk(node(F,Root,binary('Divide'),[_,Right],int,int,_),Facts),
    assertion(memberchk(refused_divisor(Right,'Divide'),Facts)),
    findall(Id,member(refused_divisor(Id,_),Facts),Refused),
    assertion(length(Refused,Count)),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,RefusedBinaries),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

% Use the CLI case's source, but check the exact facts rather than its
% rendered diagnostics. Insert or remove only the event under test.
test(selected_divisor_paths_and_mutations) :-
    read_file_to_string('examples/specification/check/integer-zero-divisor-operand-paths/main.veln',Source,[]),
    module_facts(Source,Facts),
    module_facts("fn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Witness),
    certificate_sources([test-Facts,witness-Witness],_),
    rules(SourceRules), index_rules(SourceRules,Rules),
    setup_call_cleanup(trie_new(I),
        ( direct_calls:index_calls(I,test,Facts),
          maplist(check_divisor_path_pair(Rules,I,Facts,Witness),[
              destructured-[operator_operand(_),established],
              match_scalar_recovery-[operator_operand(_)],
              match_fields-[operator_operand(_),established],
              nested_aliases-[operator_operand(_),established],
              all_recovered-[operator_operand(_)],
              independent_arm-[established],
              different_arm-[non_int(_)],
              different_scalar_arm-[non_int(_)],
              contextual_field_type-[established],
              unresolved_field-[selection(_,unresolved_selection)],
              unresolved_match_binding-[selection(_,unresolved_selection)],
              match_bad_payload-[established],
              match_missing_payload-[established],
              let_bad_payload-[established],
              let_missing_payload-[established],
              matched_constructor-[established],
              annotated_constructor-[established],
              unresolved_generic_payload-[selection(_,unresolved_selection)],
              fixed_payload_of_unresolved_generic-[established],
              duplicate_int_fields-[established],
              duplicate_int_first-[established],
              duplicate_bool_first-[non_int(_)],
              duplicate_recovery_last-[established],
              duplicate_recovery_first-[selection(_,unresolved_selection)],
              annotated_callable-[established],
              inferred_generic_payload-[established]
          ]) ),
        trie_destroy(I)).

check_divisor_path_pair(Rules,I,Facts,Witness,Name-Expected) :-
    memberchk(signature(F,Name,_,int,[],true),Facts),
    findall(site(Op,Left,Right),
        ( member(node(F,_,binary(Op),[Left,Right],_,_,_),Facts),
          memberchk(Op,['Divide','Remainder']) ), Sites),
    maplist(check_divisor_path_mutation(Rules,I,Facts,Witness,F),Sites,Expected).

check_divisor_path_mutation(Rules,I,Facts,Witness,F,site(Op,Left,Right),Expected) :-
    operator_certificates:divisor_operand_types(Rules,I,test,F,Left,Right,Evidence),
    ( Expected == established ->
        assertion(Evidence == established),
        selectchk(refused_divisor(Right,Op),Facts,Changed),
        Detail = missing_divisor_refusal(Op,value(0))
    ; assertion(Evidence = blocked(Expected)), Evidence = blocked(Blocker),
      assertion(\+ memberchk(refused_divisor(Right,Op),Facts)),
      Changed = [refused_divisor(Right,Op)|Facts],
      independent_divisor_conflict(I,F,Left,Op,Blocker,Detail) ),
    catch(certificate_sources([test-Changed,witness-Witness],_),
          error(invalid_certificate(test,Id,Reason),_),true),
    assertion(Id-Reason == Right-Detail).

% An independently known non-Int path can also have a non-Int observation.
% The proof above must refute Int on that path without using the observation.
independent_divisor_conflict(I,F,Left,Op,Blocker,Detail) :-
    ( trie_lookup(I,node(Left),value(F,_,_,Wire)), observed_types:observed_type(Wire,T), T \== int ->
        Detail = non_integer_divisor_refusal(Op,[T,int],Op)
    ; Blocker = operator_operand(Id) -> Detail = conflicting_divisor_operand_type(Op,Id)
    ; Blocker = selection(Id,Reason) -> Detail = conflicting_divisor_operand_selection(Op,Id,Reason)
    ; Blocker = non_int(Id), Detail = non_int_type_evidence(Op,Id) ).

test(nested_written_field_divisor_observation_mutations,
     [forall(member(row(Type,Divisor,Mutation),[
         row('Int',0,remove), row('Int',1,nonzero), row('Bool',0,non_int)
     ]))]) :-
    format(string(Source), 'fn f(x: {inner: {n: ~w, spare: Int}, flag: Bool}) -> Int~n  let {inner: y} = x~n  y.n / ~d~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n', [Type,Divisor]),
    module_facts(Source,Facts), certificate(Facts,_),
    memberchk(node(F,_,binary('Divide'),[Left,Right],_,_,_),Facts),
    nested_written_field_mutation(Mutation,F,Left,Right,Facts,Edited,Detail),
    catch(certificate(Edited,_),error(invalid_certificate(test,Id,Reason),_),true),
    assertion(Id-Reason == Right-Detail).

nested_written_field_mutation(remove,_,_,Right,Facts,Edited,missing_divisor_refusal('Divide',value(0))) :-
    selectchk(refused_divisor(Right,'Divide'),Facts,Edited).
nested_written_field_mutation(nonzero,_,_,Right,Facts,[refused_divisor(Right,'Divide')|Facts],
                              divisor_refusal('Divide',value(1),'Divide')).
nested_written_field_mutation(non_int,F,Left,Right,Facts,[refused_divisor(Right,'Divide')|Edited],
                              non_int_type_evidence('Divide',Origin)) :-
    memberchk(node(F,Origin,local(_,x),_,_,_,_),Facts),
    % Hide the two reported contradictions. Only the declaration can refute Int.
    selectchk(refused_operator_operand(Left),Facts,Rest),
    selectchk(node(F,Left,field(n),Ids,Hint,bool,Effects),Rest,
              node(F,Left,field(n),Ids,Hint,int,Effects),Edited).

test(divisor_observation_allows_unrelated_resolution_failure_in_same_body) :-
    module_facts("fn f() -> Int\n  let _ = missing\n  1 / 0\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    memberchk(signature(F,f,[],int,[],true),Facts),
    memberchk(node(F,Missing,name([missing]),_,_,_,_),Facts),
    assertion(memberchk(blocked_selection(Missing,value,unresolved),Facts)),
    memberchk(node(F,_,binary('Divide'),[_,Right],_,_,_),Facts),
    assertion(memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"refused binary: 1")).

test(divisor_observation_requires_matching_position_operator_and_value,
     [forall(member(row(Expr,Child,Op,Reason),[
         row("missing / 1",right,'Divide',divisor_refusal('Divide',value(1),'Divide')),
         row("2 / 1",left,'Divide',divisor_not_right_operand('Divide')),
         row("2 + 1",right,'Divide',divisor_not_right_operand('Divide')),
         row("missing / 0",right,'Remainder',divisor_operator_mismatch('Divide','Remainder'))
     ]))]) :-
    format(string(Source), 'pub fn f() -> Int~n  ~s~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n', [Expr]),
    module_facts(Source,Facts), certificate(Facts,_),
    memberchk(signature(F,f,_,_,_,_),Facts),
    memberchk(node(F,_,binary(_),[Left,Right],_,_,_),Facts),
    ( Child == left -> Target = Left ; Target = Right ),
    catch(certificate([refused_divisor(Target,Op)|Facts],_),
          error(invalid_certificate(test,Id,Detail),_), true),
    assertion(Id-Detail == Target-Reason).

divisor_body_facts(Kind,Facts,F,Failed,Checked) :-
    module_facts("effect Sample\n  value() -> Int\nend\nhandler sample() for Sample\n  value() => 1 % 0\nend\nfn f() -> Int\n  1 / 0\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Observed),
    ( Kind == handler_clause ->
        Failed = handler_clause(F,'Sample',value,[],int,true),
        Checked = handler_clause(F,'Sample',value,[],int,false),
        memberchk(Failed,Observed), Facts = Observed
    ; Failed = signature(F,f,[],int,[],true),
      Checked = signature(F,f,[],int,[],false),
      memberchk(Failed,Observed), Facts = Observed ).

test(divisor_observation_requires_failed_owning_body,
     [forall(member(Kind,[function,handler_clause]))]) :-
    divisor_body_facts(Kind,Facts,F,Failed,Checked),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"refused binary: 2")),
    memberchk(node(F,_,binary(Op),[Left,Right],int,int,[]),Facts),
    assertion(memberchk(refused_divisor(Right,Op),Facts)),
    selectchk(node(F,Left,int,[],int,int,[]),Facts,node(F,Left,int,[],int,none,[]),MissingType),
    % Missing synthesis alone is not a contradiction, but makes the operator
    % result check inapplicable. Keep the other failed body as a distractor.
    certificate(MissingType,Partial), assertion(sub_string(Partial,_,_,_,"unsupported binary: 1")),
    selectchk(Failed,MissingType,Checked,Inconsistent),
    catch(certificate(Inconsistent,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-divisor_refusal_in_checked_body(Op)).

test(executable_divisor_refusal_cannot_belong_to_a_module_initializer) :-
    divisor_body_facts(function,Facts,F,Failed,_),
    memberchk(node(F,_,binary('Divide'),[_,Right],_,_,_),Facts),
    selectchk(Failed,Facts,module_initializer(F,int,true),WrongOwner),
    catch(certificate(WrongOwner,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-divisor_refusal_in_module_initializer('Divide')).

fixed_divisor_argument_facts(Expr,Facts,Call,Arg) :-
    format(string(Source), 'fn keep(value: Int) -> Int~n  value~nend~npub fn f(x: Int) -> Int~n  keep(~s)~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n', [Expr]),
    module_facts(Source,Facts), memberchk(signature(F,f,_,_,_,_),Facts),
    memberchk(node(F,Call,call,[_,Arg],_,_,_),Facts).

test(fixed_call_cannot_admit_statically_refused_divisor_argument,
     [forall(member(Expr,["2 / (1 - 1)","x % (1 - 1)"]))]) :-
    fixed_divisor_argument_facts(Expr,Facts,Call,Arg),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"refused call: 1")),
    once(select(decision(Call,keep,D,true,false,[evidence(Arg,rejected)]),Facts,
                decision(Call,keep,D,true,true,[evidence(Arg,accepted)]),Edited)),
    assert_fixed_divisor_argument_mismatch(Edited,Call,Arg),
    % The call check can disprove the decision even without the diagnostic
    % observation. It must not leave this to the child operator's certificate.
    memberchk(node(_,Arg,binary(Op),[_,Right],_,_,_),Facts),
    selectchk(refused_divisor(Right,Op),Edited,WithoutDiagnostic),
    assert_fixed_divisor_argument_mismatch(WithoutDiagnostic,Call,Arg).

assert_fixed_divisor_argument_mismatch(Facts,Call,Arg) :-
    catch(certificate(Facts,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Call-divisor_argument_refusal(Arg,accepted,true)).

test(fixed_call_accepts_nonzero_or_dynamic_divisor_argument,
     [forall(member(Expr,["2 / (2 - 1)","2 / x"]))]) :-
    fixed_divisor_argument_facts(Expr,Facts,_,_), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted call: 1")).

fixed_pipeline_divisor_argument_facts(Divisor,Facts,Pipe,Arg,Right,Site) :-
    format(string(Source), 'fn take(n: Int) -> Int effects [time]~n  n~nend~npub fn subject() -> Int effects [time]~n  (1 / (~s)) |> take()~nend~nfn mismatch() -> Int~n  true~nend~n', [Divisor]),
    module_facts(Source,Facts), memberchk(signature(F,subject,_,_,_,_),Facts),
    memberchk(root(F,expr,Pipe),Facts),
    memberchk(node(F,Pipe,binary('PipeGreater'),[Arg,Right],_,_,[]),Facts),
    Site = node(F,Right,call,[_],none,none,_), memberchk(Site,Facts).

test(fixed_pipeline_refuses_injected_zero_divisor_argument) :-
    fixed_pipeline_divisor_argument_facts("1 - 1",Facts,_,Arg,Right,Site),
    assertion(memberchk(pipeline_decision(Right,take,some(_),true,false,[evidence(Arg,rejected)]),Facts)),
    Site = node(_,Right,call,[Callee],none,none,Effects),
    assertion(Effects == []),
    assertion(\+ memberchk(instance(Callee,_,_,_),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- refused binary: 2\n")),
    assertion(sub_string(Summary,_,_,_,"- target call: 1\n")).

test(fixed_pipeline_cannot_admit_injected_zero_divisor_argument,
     [forall(member(Observation,[with_diagnostic,without_diagnostic]))]) :-
    fixed_pipeline_divisor_argument_facts("1 - 1",Facts,Pipe,Arg,Right,Site),
    Recorded = pipeline_decision(Right,take,Decl,true,false,[evidence(Arg,rejected)]),
    Forged = pipeline_decision(Right,take,Decl,true,true,[evidence(Arg,accepted)]),
    selectchk(Recorded,Facts,Forged,EditedDecision),
    Site = node(F,Right,call,[Callee],none,none,[]),
    selectchk(Site,EditedDecision,node(F,Right,call,[Callee],none,none,[time]),Edited),
    memberchk(node(F,Arg,binary('Divide'),[_,Divisor],_,_,_),Facts),
    selectchk(refused_divisor(Divisor,'Divide'),Edited,WithoutDiagnostic),
    ( Observation == with_diagnostic -> Input = Edited ; Input = WithoutDiagnostic ),
    % Disprove the forged parent decision even without a diagnostic to check.
    assert_fixed_divisor_argument_mismatch(Input,Pipe,Arg).

test(fixed_pipeline_accepts_injected_nonzero_divisor_argument) :-
    fixed_pipeline_divisor_argument_facts("2 - 1",Facts,Pipe,Arg,Right,Site),
    assertion(memberchk(pipeline_decision(Right,take,some(_),true,true,[evidence(Arg,accepted)]),Facts)),
    Site = node(F,Right,call,[Callee],none,none,Effects),
    assertion(Effects == [time]),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- admitted binary: 1\n")),
    assertion(sub_string(Summary,_,_,_,"- target call: 1\n")),
    selectchk(Site,Facts,node(F,Right,call,[Callee],none,none,[]),WithoutEffect),
    catch(certificate(WithoutEffect,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Pipe-direct_effects([time],[])).

annotated_dividend_facts(Type,Value,Argument,Divisor,Facts,Inner,Outer,Divide,Right) :-
    format(string(Source), 'fn id(n: Int) -> Int~n  n~nend~nfn source(n: Int) -> ~s~n  ~s~nend~npub fn f(x: Int) -> Int~n  let fun: fn(Int) -> ~s = source~n  id(fun(~s) / ~s)~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',
           [Type,Value,Type,Argument,Divisor]),
    module_facts(Source,Facts), memberchk(signature(F,f,_,int,[],_),Facts),
    memberchk(root(F,expr,Outer),Facts),
    memberchk(node(F,Outer,call,[_,Divide],_,_,_),Facts),
    memberchk(node(F,Divide,binary('Divide'),[Inner,Right],_,_,_),Facts).

test(annotated_call_result_requires_divisor_and_argument_refusal,
     [forall(member(Argument-InnerAdmitted-RefusedCalls,["1"-true-1,"true"-false-2]))]) :-
    annotated_dividend_facts("Int","n",Argument,"0",Facts,Inner,Outer,Divide,Right),
    assertion(memberchk(decision(Inner,fun,none,true,InnerAdmitted,_),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    format(string(Calls),'refused call: ~d',[RefusedCalls]),
    assertion(sub_string(Summary,_,_,_,Calls)),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))),
    Original = decision(Outer,id,D,true,false,[evidence(Divide,rejected)]),
    Corrupted = decision(Outer,id,D,true,true,[evidence(Divide,accepted)]),
    forall(member(Input,[Facts,WithoutDiagnostic]),
           ( selectchk(Original,Input,Corrupted,Edited),
             assert_fixed_divisor_argument_mismatch(Edited,Outer,Divide) )).

test(annotated_call_result_allows_nonzero_or_dynamic_divisor,
     [forall(member(Divisor,["(2 - 1)","x"]))]) :-
    annotated_dividend_facts("Int","n","1",Divisor,Facts,_,Outer,Divide,Right),
    assertion(memberchk(decision(Outer,id,some(_),true,true,[evidence(Divide,accepted)]),Facts)),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"admitted call: 2")).

test(annotated_non_integer_call_result_cannot_supply_int) :-
    annotated_dividend_facts("Bool","true","1","0",Facts,Inner,Outer,Divide,Right),
    assertion(memberchk(decision(Outer,id,some(_),true,false,[evidence(Divide,rejected)]),Facts)),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,_),
    % Clear the observed operand refusal and change its reported type.
    % The written return type still contradicts a forged divisor observation.
    memberchk(node(F,Inner,call,Children,Hint,bool,Effects),Facts),
    selectchk(node(F,Inner,call,Children,Hint,bool,Effects),Facts,
              node(F,Inner,call,Children,Hint,int,Effects),WrongType),
    selectchk(refused_operator_operand(Inner),WrongType,WithoutTypeRefusal),
    catch(certificate([refused_divisor(Right,'Divide')|WithoutTypeRefusal],_),
          error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-non_int_type_evidence('Divide',Inner)).

% Written callable selection and constructor payload typing do not establish
% that the selected initializer or any invocation was admitted.
written_callable_binding(alias,Type,"","",Lines,g) :-
    format(string(Lines),'  let f: fn(Int) -> ~s = source~n  let g = f~n',[Type]).
written_callable_binding(pattern,Type,"","",Lines,f) :-
    format(string(Lines),'  let {fun: f}: {fun: fn(Int) -> ~s} = {fun: source}~n',[Type]).
written_callable_binding(payload_alias,Type,Prefix,"",Lines,g) :-
    format(string(Prefix),'type Wrap~n  Wrap(value: {fun: fn(Int) -> ~s})~nend~n',[Type]),
    Lines = "  let Wrap(record): Wrap = Wrap({fun: source})\n  let {fun: f} = record\n  let g = f\n".
written_callable_binding(field_alias,Type,"",Parameters,"  let f = r.f\n",f) :-
    format(string(Parameters),'r: {f: fn(Int) -> ~s}, x: Int',[Type]).

fixed_dividend_source(pipeline,Type,Value,Divisor,Source) :- !,
    format(string(Source),'fn id(n: Int) -> Int~n  n~nend~nfn plus(n: Int, y: Int) -> ~s~n  ~s~nend~npub fn f(x: Int) -> Int~n  id((1 |> plus(2)) / ~s)~nend~n',
           [Type,Value,Divisor]).
fixed_dividend_source(Form,Type,Value,Divisor,Source) :-
    written_callable_binding(Form,Type,Prefix,Parameters,Lines,Local),
    format(string(Source),'~sfn id(n: Int) -> Int~n  n~nend~nfn source(n: Int) -> ~s~n  ~s~nend~npub fn f(~s) -> Int~n~s  id(~w(1) / ~s)~nend~n',
           [Prefix,Type,Value,Parameters,Lines,Local,Divisor]).

fixed_dividend_facts(Form,Type,Value,Divisor,Facts,Inner,Outer,Divide,Right) :-
    fixed_dividend_source(Form,Type,Value,Divisor,Main),
    format(string(Source),'~sfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',[Main]),
    module_facts(Source,Facts), memberchk(signature(F,f,_,int,[],_),Facts),
    memberchk(root(F,expr,Outer),Facts),
    memberchk(node(F,Outer,call,[_,Divide],_,_,_),Facts),
    memberchk(node(F,Divide,binary('Divide'),[Inner,Right],_,_,_),Facts).

test(fixed_dividend_path_requires_divisor_and_argument_refusals,
     [forall(member(Form,[alias,pattern,payload_alias,field_alias,pipeline]))]) :-
    fixed_dividend_facts(Form,"Int","n","0",Facts,_,Outer,Divide,Right),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
    assertion(sub_string(Summary,_,_,_,"- refused call: 1\n")),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))),
    Original = decision(Outer,id,D,true,false,[evidence(Divide,rejected)]),
    Corrupted = decision(Outer,id,D,true,true,[evidence(Divide,accepted)]),
    forall(member(Input,[Facts,WithoutDiagnostic]),
           ( selectchk(Original,Input,Corrupted,Edited),
             assert_fixed_divisor_argument_mismatch(Edited,Outer,Divide) )).

test(fixed_bool_dividend_path_rejects_forged_divisor,
     [forall(member(Form-Forged,[alias-int,pattern-int,payload_alias-int,field_alias-int,pipeline-int,pipeline-none]))]) :-
    fixed_dividend_facts(Form,"Bool","true","0",Facts,Inner,_,_,Right),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,_),
    % A forged Int cannot override the written result. Dropping the reported
    % result cannot hide a forged refusal either, even though the ordinary
    % pipeline result comparison alone cannot reject that case.
    memberchk(node(F,Inner,Kind,Children,Hint,bool,Effects),Facts),
    selectchk(node(F,Inner,Kind,Children,Hint,bool,Effects),Facts,
              node(F,Inner,Kind,Children,Hint,Forged,Effects),WrongType),
    selectchk(refused_operator_operand(Inner),WrongType,WithoutTypeRefusal),
    catch(certificate([refused_divisor(Right,'Divide')|WithoutTypeRefusal],_),
          error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-non_int_type_evidence('Divide',Inner)).

test(fixed_dividend_path_allows_nonzero_or_dynamic_divisor,
     [forall((member(Form,[field_alias,pipeline]),member(Divisor-Binaries,["(2 - 1)"-2,"x"-1])))]) :-
    fixed_dividend_facts(Form,"Int","n",Divisor,Facts,_,Outer,Divide,Right),
    assertion(memberchk(decision(Outer,id,some(_),true,true,[evidence(Divide,accepted)]),Facts)),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- admitted call: 1\n")),
    format(string(Synthesized),'- synthesized binary: ~d~n',[Binaries]),
    assertion(sub_string(Summary,_,_,_,Synthesized)).

constructor_dividend_facts(Parameters-Payload,Args,Divisor,Facts,Ctor,Left,Right) :-
    format(string(Source),'type Box~s~n  Box(value: ~s)~nend~npub fn f() -> Int~n  let Box(v) = Box(~s)~n  v / ~d~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',
           [Parameters,Payload,Args,Divisor]),
    module_facts(Source,Facts), memberchk(signature(F,f,_,int,[],_),Facts),
    memberchk(decompose(Ctor,false,variant(['Box'],[binding(Key,v)])),Facts),
    memberchk(selected_constructor(Ctor,resolved('Box'),'Box','Box'),Facts),
    memberchk(root(F,expr,Divide),Facts),
    memberchk(node(F,Divide,binary('Divide'),[Left,Right],_,_,_),Facts),
    memberchk(node(F,Left,local(Key,v),[],_,_,_),Facts).

test(fixed_constructor_payload_requires_divisor_refusal,
     [forall(member(Args-CallStatus,[""-unsupported,"1"-contextual,"true"-incompatible_payload]))]) :-
    constructor_dividend_facts(""-"Int",Args,0,Facts,_,_,Right),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
    format(string(Call),'- ~w call: 1~n',[CallStatus]),
    assertion(sub_string(Summary,_,_,_,Call)),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

test(fixed_constructor_payload_requires_matching_pattern,
     [forall(member(Mutation,[wrong_tag,wrong_arity]))]) :-
    constructor_dividend_facts(""-"Int","",0,Facts,Ctor,_,Right),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    Pattern = variant(['Box'],[Binding]),
    ( Mutation == wrong_tag -> Wrong = variant(['Wrong'],[Binding])
    ; Wrong = variant(['Box'],[Binding,wildcard]) ),
    selectchk(decompose(Ctor,false,Pattern),WithoutDiagnostic,decompose(Ctor,false,Wrong),Edited),
    certificate(Edited,Summary),
    assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")).

constructor_match_dividend(Subpattern,Facts,Match,Arm,Right) :-
    format(string(Source), 'type Pair\n  Pair(Int, {n: Int})\nend\npub fn f(value: Pair) -> Int\n  match value\n    Pair(n, {~s}) => n / 0\n    _ => 1\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n', [Subpattern]),
    module_facts(Source,Facts),
    memberchk(signature(F,f,_,int,[],_),Facts),
    memberchk(arm(Match,Arm,variant(['Pair'],_)),Facts),
    memberchk(node(F,Arm,binary('Divide'),[_,Right],_,_,_),Facts).

test(constructor_match_requires_the_whole_pattern_for_divisor_evidence,
     [forall(member(Bad,["n: n","n: true","missing: _"]))]) :-
    constructor_match_dividend(Bad,Facts,_Match,Arm,Right),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,_),
    catch(certificate([refused_divisor(Right,'Divide')|Facts],_),
          error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_pattern('Divide',Arm)).

test(valid_sibling_pattern_keeps_divisor_evidence) :-
    constructor_match_dividend("n: 1",Facts,_Match,_Arm,Right),
    once(selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic)),
    certificate(Facts,_),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

test(duplicate_record_pattern_field_cannot_supply_divisor_evidence,
     [forall(member(Field-Binders,[first-"n, a: _",later-"_, a: n"]))]) :-
    format(string(Source), 'fn f() -> Int~n  let {a: ~s} = {a: 1}~n  n / 0~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n', [Binders]),
    module_facts(Source,Facts),
    memberchk(node(_,_,binary('Divide'),[_,Right],_,_,_),Facts),
    Refusal = refused_divisor(Right,'Divide'),
    certificate(Facts,Summary),
    ( Field == first ->
        assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
        selectchk(Refusal,Facts,WithoutDiagnostic),
        catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
        assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0)))
    ; assertion(\+ memberchk(Refusal,Facts)),
      catch(certificate([Refusal|Facts],_),error(invalid_certificate(test,Id,Detail),_),true),
      assertion(Id == Right), assertion(Detail = conflicting_divisor_pattern('Divide',_)) ).

qualified_same_tag_divisor(Owner,Facts,Arm,Right) :-
    format(string(Source), 'type A\n  Same(Int)\nend\ntype B\n  Same(Int)\nend\nfn f(x: A) -> Int\n  match x\n    ~w::Same(n) => n / 0\n    _ => 1\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n', [Owner]),
    module_facts(Source,Facts),
    memberchk(arm(_,Arm,variant([Owner,'Same'],_)),Facts),
    memberchk(node(_,Arm,binary('Divide'),[_,Right],_,_,_),Facts).

distinct_owner_same_tag_divisor(source,Facts,Arm,Right) :-
    qualified_same_tag_divisor('B',Facts,Arm,Right).
distinct_owner_same_tag_divisor(builtin,Facts,Arm,Right) :-
    module_facts("type B\n  Some(Int)\nend\nfn f(x: Option<Int>) -> Int\n  match x\n    B::Some(n) => n / 0\n    _ => 1\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    memberchk(arm(_,Arm,variant(['B','Some'],_)),Facts),
    memberchk(node(_,Arm,binary('Divide'),[_,Right],_,_,_),Facts).

distinct_owner_same_tag_divisor(builtin_namesake,Facts,Arm,Right) :-
    nested_builtin_divisor(namesake,['Option','Some'],Facts,Arm,Right).

nested_builtin_divisor(Namespace,Names,Facts,Arm,Right) :-
    ( Namespace == namesake -> Declaration = "type Option\n  Some(Int)\nend\n"
    ; Declaration = "" ),
    atomic_list_concat(Names,'::',Head),
    format(string(Source), '~stype Pair\n  Pair(Option<Int>, Int)\nend\nfn f(x: Pair) -> Int\n  match x\n    Pair(~w(_), n) => n / 0\n    _ => 1\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n', [Declaration,Head]),
    module_facts(Source,Facts),
    memberchk(arm(_,Arm,variant(['Pair'],[variant(Names,[wildcard]),binding(_,n)])),Facts),
    memberchk(node(_,Arm,binary('Divide'),[_,Right],_,_,_),Facts).

test(qualified_divisor_pattern_rejects_distinct_owner_with_same_tag,
     [forall(member(From,[source,builtin,builtin_namesake]))]) :-
    distinct_owner_same_tag_divisor(From,Facts,Arm,Right),
    Refusal = refused_divisor(Right,'Divide'),
    assertion(\+ memberchk(Refusal,Facts)),
    certificate(Facts,_),
    catch(certificate([Refusal|Facts],_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_pattern('Divide',Arm)).

matching_owner_divisor(source,Facts,Right) :-
    qualified_same_tag_divisor('A',Facts,_,Right).
matching_owner_divisor(unqualified_builtin,Facts,Right) :-
    nested_builtin_divisor(namesake,['Some'],Facts,_,Right).
matching_owner_divisor(qualified_builtin,Facts,Right) :-
    nested_builtin_divisor(no_namesake,['Option','Some'],Facts,_,Right).

test(divisor_pattern_requires_refusal_for_matching_owner,
     [forall(member(From,[source,unqualified_builtin,qualified_builtin]))]) :-
    matching_owner_divisor(From,Facts,Right),
    once(selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic)),
    certificate(Facts,_),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

test(qualified_divisor_pattern_cannot_guess_owner_from_spelling) :-
    qualified_same_tag_divisor('B',Facts,_,Right),
    once(selectchk(source_adt('B',_,_),Facts,WithoutDeclaration)),
    forall(member(Observation,[WithoutDeclaration,[refused_divisor(Right,'Divide')|WithoutDeclaration]]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
             assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')) )).

test(qualified_divisor_pattern_leaves_project_alias_unresolved) :-
    Root = 'docs/specification/typing/typing-fixtures/projects/divisor-pattern-owner',
    project_sources(Root,['std/consumer.veln'],[Facts]),
    % The prelude declaration has the same qualifier and tag, but the
    % project uses a local alias to the subject's actual owner instead.
    assertion(memberchk(source_adt('StreamReadOutcome',_,_),Facts)),
    once(selectchk(refused_divisor(_,'Divide'),Facts,WithoutDiagnostic)),
    forall(member(Observation,[Facts,WithoutDiagnostic]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
             assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')) )).

test(scoped_divisor_pattern_does_not_select_owner_by_spelling) :-
    Root = 'docs/specification/typing/typing-fixtures/projects/divisor-pattern-owner',
    project_sources(Root,['std/alias_shadow.veln'],[Facts]),
    memberchk(arm(_,Bad,variant(['Wrap'],[variant(['StreamInput','Chunk'],_),_])),Facts),
    memberchk(arm(_,Unqualified,variant(['Wrap'],[variant(['Chunk'],_),_])),Facts),
    memberchk(arm(_,Qualified,variant(['Wrap'],[variant([library,'Exposed','Chunk'],_),_])),Facts),
    maplist(divisor_arm_refusal(Facts),[Bad,Unqualified,Qualified],[Forged,Required,Unsupported]),
    assertion(\+ memberchk(Forged,Facts)),
    assertion(memberchk(Unsupported,Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
    assertion(sub_string(Summary,_,_,_,"- unsupported binary: 2\n")),
    certificate([Forged|Facts],WithForged),
    assertion(WithForged == Summary),
    selectchk(Required,Facts,WithoutDiagnostic), Required = refused_divisor(Right,'Divide'),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

divisor_arm_refusal(Facts,Arm,refused_divisor(Right,'Divide')) :-
    memberchk(node(_,Arm,binary('Divide'),[_,Right],_,_,_),Facts).

whole_pattern_divisor_facts(Form,Field,Facts,PatternSite,Right) :-
    ( Form == partial_match -> Generics = "<T>", Payload = "T"
    ; Generics = "", Payload = "{valid: Int}" ),
    ( memberchk(Form,[literal_let,literal_match]) -> Pattern = "Pair(n, {valid: 1})"
    ; format(string(Pattern), 'Pair(n, {~w: x})', [Field]) ),
    whole_pattern_divisor_body(Form,Pattern,Body),
    ( Form == partial_match ->
        Helper = "fn make<T>(seed: T) -> {valid: Int}\n  {valid: 2}\nend\n", Params = ""
    ; Helper = "fn make<T>(seed: T) -> Pair\n  Pair(1, {valid: 2})\nend\n", Params = "p: Pair" ),
    format(string(Source), 'type Pair~s~n  Pair(n: Int, m: ~s)~nend~n~spub fn f(~s) -> Int~n~s~nend~nfn good(x: Int) -> Int~n  x~nend~nfn bad(x: Bool) -> Int~n  x~nend~n', [Generics,Payload,Helper,Params,Body]),
    module_facts(Source,Facts),
    memberchk(signature(F,f,_,int,[],true),Facts),
    memberchk(node(F,_,binary('Divide'),[_,Right],_,_,_),Facts),
    ( memberchk(arm(_,PatternSite,variant(['Pair'],_)),Facts) -> true
    ; memberchk(decompose(PatternSite,_,_),Facts) ).

whole_pattern_divisor_body(Form,Pattern,Body) :-
    memberchk(Form,[let,literal_let]), !,
    format(string(Body), '  let ~s = p~n  n / 0', [Pattern]).
whole_pattern_divisor_body(annotated_let,Pattern,Body) :- !,
    format(string(Body), '  let ~s: Pair = make(true)~n  n / 0', [Pattern]).
whole_pattern_divisor_body(nested_let,Pattern,Body) :- !,
    format(string(Body), '  let {pair: ~s} = {pair: p}~n  n / 0', [Pattern]).
whole_pattern_divisor_body(alias_match,Pattern,Body) :- !,
    format(string(Body), '  let pair = Pair()~n  match pair~n    ~s => n / 0~n    _ => 1~n  end', [Pattern]).
whole_pattern_divisor_body(Form,Pattern,Body) :-
    whole_pattern_divisor_input(Form,Input),
    format(string(Body), '  match ~s~n    ~s => n / 0~n    _ => 1~n  end', [Input,Pattern]).

whole_pattern_divisor_input(match,"Pair(1, {valid: 2})").
whole_pattern_divisor_input(literal_match,"Pair(1, {valid: 2})").
whole_pattern_divisor_input(match_missing_args,"Pair()").
whole_pattern_divisor_input(unsupported_match,"make(true)").
whole_pattern_divisor_input(partial_match,"Pair(1, make(true))").

test(invalid_constructor_pattern_rejects_forged_divisor,
     [forall(member(Form,[let,literal_let,annotated_let,nested_let,match,match_missing_args]))]) :-
    whole_pattern_divisor_facts(Form,invalid,Facts,Site,Right),
    Refusal = refused_divisor(Right,'Divide'),
    assertion(\+ memberchk(Refusal,Facts)),
    certificate(Facts,Summary),
    assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')),
    catch(certificate([Refusal|Facts],_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_pattern('Divide',Site)).

test(valid_constructor_pattern_requires_observed_divisor,
     [forall(member(Form,[let,annotated_let,nested_let,match,literal_match,match_missing_args]))]) :-
    whole_pattern_divisor_facts(Form,valid,Facts,_,Right),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

constructor_scope_facts(Form,Facts,Site,Right) :-
    constructor_scope_body(Form,Params,Body),
    format(string(Source), 'type Box~n  Box(Int, Bool)~nend~nfn f(~s) -> Int~n~s~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n', [Params,Body]),
    module_facts(Source,Facts),
    memberchk(signature(F,f,_,int,[],true),Facts),
    memberchk(node(F,_,binary('Divide'),[_,Right],_,_,_),Facts),
    ( memberchk(arm(_,Site,variant(['Box'],_)),Facts) -> true
    ; memberchk(decompose(Site,_,variant(['Box'],_)),Facts) ).

constructor_scope_body(parameter_let(Name),"overlap: Bool",Body) :-
    format(string(Body), '  let Box(n, ~w) = Box(1, true)~n  n / 0', [Name]).
constructor_scope_body(match_after_capture(Name),"overlap: Bool",Body) :-
    format(string(Body), '  defer begin~n    let _ = overlap~n    ()~n  end~n  match Box(1, true)~n    Box(n, ~w) => n / 0~n    _ => 1~n  end', [Name]).
constructor_scope_body(capture_before,"overlap: Bool",
    "  defer begin\n    let _ = overlap\n    ()\n  end\n  let Box(n, overlap) = Box(1, true)\n  n / 0").
constructor_scope_body(capture_after,"overlap: Bool",
    "  let Box(n, overlap) = Box(1, true)\n  defer begin\n    let _ = overlap\n    ()\n  end\n  n / 0").
constructor_scope_body(capture_replaced,"overlap: Bool",
    "  defer begin\n    let _ = overlap\n    ()\n  end\n  let overlap = true\n  let Box(n, overlap) = Box(1, true)\n  n / 0").
constructor_scope_body(nested_local,"",
    "  let overlap = true\n  begin\n    let Box(n, overlap) = Box(1, true)\n    n / 0\n  end").
constructor_scope_body(ended_local,"",
    "  begin\n    let overlap = true\n    ()\n  end\n  let Box(n, overlap) = Box(1, true)\n  n / 0").
constructor_scope_body(defer_scope(Container,Layout),"",Body) :-
    defer_scope_lines(Layout,Lines),
    ( Container == function -> format(string(Body), '~s~n  1', [Lines])
    ; split_string(Lines,"\n","",Statements),
      atomics_to_string(Statements,"\n  ",Indented),
      format(string(Body), '  begin~n  ~s~n    1~n  end', [Indented]) ).

defer_scope_lines(nested,
    "  defer\n    let overlap = true\n    defer\n      let Box(n, overlap) = Box(1, true)\n      let _ = n / 0\n      ()\n    end\n    ()\n  end").
defer_scope_lines(multiline_collision,
    "  defer\n    let overlap = true\n    let Box(n, overlap) = Box(1, true)\n    let _ = n / 0\n  end").
defer_scope_lines(multiline,
    "  defer\n    let box = Box(1, true)\n    let Box(n, overlap) = box\n    let _ = n / 0\n  end").
defer_scope_lines(siblings,
    "  defer\n    let overlap = true\n    ()\n  end\n  defer\n    let Box(n, overlap) = Box(1, true)\n    let _ = n / 0\n  end").
defer_scope_lines(captured_replacement,
    "  let overlap = true\n  defer\n    let _ = overlap\n    let Box(n, overlap) = Box(1, true)\n    let _ = n / 0\n  end").

defer_scope_form(Layouts,defer_scope(Container,Layout)) :-
    member(Container,[function,block]), member(Layout,Layouts).

conflicting_constructor_scope(Form) :-
    member(Form,[parameter_let(overlap),match_after_capture(overlap),capture_after,
                 capture_replaced,nested_local]).
conflicting_constructor_scope(Form) :- defer_scope_form([multiline_collision,nested],Form).

legal_constructor_scope(Form) :-
    member(Form,[parameter_let(fresh),match_after_capture(fresh),capture_before,ended_local]).
legal_constructor_scope(Form) :- defer_scope_form([multiline,siblings,captured_replacement],Form).

test(constructor_pattern_rejects_forged_divisor_for_visible_name,
     [forall(conflicting_constructor_scope(Form))]) :-
    constructor_scope_facts(Form,Facts,Site,Right), Refusal = refused_divisor(Right,'Divide'),
    assertion(\+ memberchk(Refusal,Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
    assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')),
    catch(certificate([Refusal|Facts],_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_pattern('Divide',Site)).

test(constructor_pattern_requires_divisor_with_legal_visibility,
     [forall(legal_constructor_scope(Form))]) :-
    constructor_scope_facts(Form,Facts,_,Right),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- refused binary: 1\n")),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

test(constructor_pattern_with_unproven_defer_layout_is_unsupported,
     [forall((member(Placement,[function,block]),member(Mutation,[absent,inconsistent])))]) :-
    constructor_scope_facts(defer_scope(Placement,siblings),Facts,Site,Right),
    selectchk(defer_layout(_,[defer([line(First)|_])|_]),Facts,Remaining),
    ( Mutation == absent -> Edited = Remaining
    ; selectchk(deferred(First),Facts,Edited) ),
    selectchk(refused_divisor(Right,'Divide'),Edited,WithoutDiagnostic),
    assertion(memberchk(deferred(Site),WithoutDiagnostic)),
    forall(member(Observation,[Edited,WithoutDiagnostic]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
             assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')) )).

capture_scope_form(capture_before).
capture_scope_form(Form) :- defer_scope_form([captured_replacement],Form).

test(constructor_pattern_with_unobserved_capture_is_unsupported,
     [forall(capture_scope_form(Form))]) :-
    constructor_scope_facts(Form,Facts,_,Right),
    selectchk(node(F,N,local(_,overlap),[],Expected,Actual,Effects),Facts,
              node(F,N,name([overlap]),[],Expected,Actual,Effects),WithoutCapture),
    selectchk(refused_divisor(Right,'Divide'),WithoutCapture,WithoutDiagnostic),
    forall(member(Observation,[WithoutCapture,WithoutDiagnostic]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
             assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')) )).

test(unreconstructed_constructor_pattern_cannot_certify_divisor,
     [forall(member(Form,[unsupported_match,partial_match]))]) :-
    whole_pattern_divisor_facts(Form,valid,Facts,_,Right),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    forall(member(Observation,[Facts,WithoutDiagnostic]),
           ( certificate(Observation,Summary),
             assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
             assertion(\+ sub_string(Summary,_,_,_,'- refused binary:')) )).

test(nonzero_does_not_certify_wrong_constructor_arity) :-
    constructor_dividend_facts(""-"Int","",1,Facts,Ctor,_,Right),
    assertion(memberchk(node(_,Ctor,call,[_Callee],_,_,_),Facts)),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- unsupported call: 1\n")),
    assertion(sub_string(Summary,_,_,_,"- synthesized binary: 1\n")).

test(unresolved_constructor_parameter_rejects_forged_divisor) :-
    constructor_dividend_facts("<T>"-"T","missing",0,Facts,Ctor,_,Right),
    memberchk(node(_,Ctor,call,[_,Missing],_,_,_),Facts),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- unsupported binary: 1\n")),
    catch(certificate([refused_divisor(Right,'Divide')|Facts],_),
          error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_operand_selection('Divide',Missing,unresolved_selection)).

local_callable_divisor_facts(Divisor,Facts,Initializer,Call,Handle,Key) :-
    format(string(Source), 'effect Ask~n  value() -> Int~nend~nhandler answer(n: Int) for Ask~n  value() => begin~n    stdio::println("handler")~n    n~n  end~nend~nfn id(x: Int) -> Int~n  x~nend~nfn maker(x: Int) -> fn(Int) -> Int~n  id~nend~nfn caller(x: Int) -> Int~n  let fun: fn(Int) -> Int = maker(x / ~d)~n  handle perform Ask::value() with answer(fun(x))~nend~nfn good() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n', [Divisor]),
    module_facts(Source,Facts),
    memberchk(root(F,let(binding(Key,fun),some(_)),Initializer),Facts),
    memberchk(node(F,Handle,handle(1),[_,Call],_,_,_),Facts).

test(local_callable_requires_evaluated_initializer,
     [forall(member(Divisor-Admitted-Status,[0-false-"refused call: 2",1-true-"admitted call: 3"]))]) :-
    local_callable_divisor_facts(Divisor,Facts,_,Call,Handle,_),
    assertion(memberchk(decision(Call,fun,none,true,Admitted,_),Facts)),
    assertion(memberchk(handler_entry(Handle,0,_,_,[int],[stdio],[Call],Admitted),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,Status)).

test(refused_local_callable_rejects_corrupted_observations,
     [forall(member(Edit,[admission,effects,handler]))]) :-
    local_callable_divisor_facts(0,Facts,Initializer,Call,Handle,Key),
    ( Edit == admission ->
        selectchk(decision(Call,fun,none,true,false,Evidence),Facts,
                  decision(Call,fun,none,true,true,Evidence),Changed),
        Site = Call, Detail = local_callable_refusal(Key,Initializer,true,[])
    ; Edit == effects ->
        selectchk(node(F,Call,call,Args,Hint,Type,[]),Facts,
                  node(F,Call,call,Args,Hint,Type,[stdio]),Changed),
        Site = Call, Detail = local_callable_refusal(Key,Initializer,false,[stdio])
    ; selectchk(handler_entry(Handle,0,H,E,Ps,Row,[Call],false),Facts,
                handler_entry(Handle,0,H,E,Ps,Row,[Call],true),Changed),
      Site = Handle, Detail = handler_admission(entry(0),false,true) ),
    catch(certificate(Changed,_),error(invalid_certificate(test,N,Problem),_),true),
    assertion(N-Problem == Site-Detail).

test(zero_divisor_requires_its_own_diagnostic,
     [throws(error(invalid_certificate(test,_,missing_divisor_refusal('Divide',value(0))),_))]) :-
    operator_value_facts(Facts), select(refused_divisor(_,'Divide'),Facts,Rest), certificate(Rest,_).

% Both arms have a written result, but neither call is admitted.
divisor_join_facts(Binder,SeedType,Symbol,Divisor,Facts,Op,Join,Right) :-
    format(string(Source), 'fn fixed~s(seed: ~s, x: Int) -> Int~n  x~nend~npub fn f(flag: Bool) -> Int~n  (if flag~n    fixed(true, true)~n  else~n    fixed(false, false)~n  end) ~s ~d~nend~nfn bad() -> Int~n  false~nend~n',
           [Binder,SeedType,Symbol,Divisor]),
    module_facts(Source,Facts),
    memberchk(signature(F,f,_,int,[],true),Facts),
    memberchk(node(F,_,binary(Op),[Join,Right],_,_,_),Facts).

test(untyped_divisor_join_requires_its_own_diagnostic,
     [forall(member(Symbol-Op,["/"-'Divide',"%"-'Remainder']))]) :-
    divisor_join_facts("","Bool",Symbol,0,Observed,Op,Join,Right),
    % Divide already lacks the join type. Remainder can report a recovery
    % type from its Int operand context; omit it to exercise the same gap.
    ( Op == 'Remainder',
      selectchk(node(F,Join,if,Cs,E,int,Effects),Observed,
                node(F,Join,if,Cs,E,none,Effects),Edited) -> Facts = Edited
    ; Facts = Observed ),
    assertion(memberchk(node(_,Join,if,_,_,none,_),Facts)),
    selectchk(refused_divisor(Right,Op),Facts,WithoutDiagnostic),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,unsupported,1),
    assertion(sub_string(Summary,_,_,_,"- missing if: 1\n")),
    catch(certificate(WithoutDiagnostic,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal(Op,value(0))).

test(untyped_divisor_join_with_nonzero_value_does_not_require_refusal) :-
    divisor_join_facts("","Bool","/",1,Facts,'Divide',Join,Right),
    assertion(memberchk(node(_,Join,if,_,_,none,_),Facts)),
    assertion(\+ memberchk(refused_divisor(Right,_),Facts)),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,unsupported,1).

test(untyped_divisor_join_without_independent_type_proof_stays_unsupported) :-
    divisor_join_facts("<T>","T","/",0,Facts,'Divide',Join,Right),
    assertion(memberchk(node(_,Join,if,_,_,none,_),Facts)),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,unsupported,1),
    certificate(WithoutDiagnostic,Summary).

test(untyped_divisor_join_does_not_override_operator_operand_checks) :-
    divisor_join_facts("","Bool","/",0,Facts,'Divide',Join,Right),
    assertion(memberchk(node(_,Join,if,_,_,none,_),Facts)),
    selectchk(refused_divisor(Right,'Divide'),Facts,WithoutDiagnostic),
    selectchk(node(F,Right,int,[],E,int,[]),WithoutDiagnostic,
              node(F,Right,int,[],E,float,[]),Contradiction),
    catch(certificate(Contradiction,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-synthesis(int,float)),
    certificate([refused_operator_operand(Join)|WithoutDiagnostic],Summary),
    assert_binary_classification(Summary,unsupported,1).

record_divisor_join_facts(Form,First,Second,Facts,Join,Right) :-
    observed_record_divisor_join_facts(Form,First,Second,Observed,Join,Right),
    mask_record_divisor_join_operands(Observed,Right,Masked),
    exclude(=(refused_divisor(Right,'Divide')),Masked,Facts).

observed_record_divisor_join_facts(Form,First,Second,Observed,Join,Right) :-
    record_divisor_join_body(Form,First,Second,Body),
    format(string(Source), 'fn int_record(x: Int) -> {n: Int, other: Int}\n  {n: x, other: 1}\nend\nfn bool_record(x: Int) -> {n: Bool, other: Int}\n  {n: true, other: x}\nend\nfn sibling_record(x: Int) -> {n: Int, other: Bool}\n  {n: x, other: true}\nend\nfn unknown_record<T>(x: Int, seed: T) -> {n: Int, other: Int}\n  {n: x, other: 1}\nend\npub fn probe(flag: Bool, x: Int) -> Int\n~s\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n',
           [Body]),
    module_facts(Source,Observed),
    memberchk(signature(F,probe,_,int,[],true),Observed),
    memberchk(root(F,let(binding(_,r),none),Join),Observed),
    memberchk(root(F,expr,Divide),Observed),
    memberchk(node(F,Divide,binary('Divide'),[_,Right],_,_,_),Observed).

mask_record_divisor_join_operands(Observed,Right,Masked) :-
    memberchk(node(F,_,binary('Divide'),[Left,Right],_,_,_),Observed),
    % Neither operand's reported type or expectation is a type premise.
    selectchk(node(F,Left,Kind,Children,_,_,LEffects),Observed,
              node(F,Left,Kind,Children,none,none,LEffects),WithoutLeft),
    selectchk(node(F,Right,int,[],_,_,REffects),WithoutLeft,
              node(F,Right,int,[],none,none,REffects),Masked).

record_divisor_join_body(if,First,Second,Body) :-
    format(string(Body), '  let r = if flag\n    ~s\n  else\n    ~s\n  end\n  r.n / 0', [First,Second]).
record_divisor_join_body(nested,First,Second,Body) :-
    format(string(Body), '  let r = if flag\n    ~s\n  else\n    ~s\n  end\n  let saved = if flag\n    {n: x, other: 1}\n  else\n    r\n  end\n  let {n: n} = saved\n  n / 0', [First,Second]).
record_divisor_join_body(match,First,Second,Body) :-
    format(string(Body), '  let r = match flag\n    true => ~s\n    false => ~s\n  end\n  r.n / 0', [First,Second]).

test(conflicting_written_record_divisor_join_rejects_forged_refusal,
     [forall((member(Form,[if,nested,match]),
              member(First-Second,["int_record(x / 0)"-"bool_record(x / 0)",
                                   "bool_record(x / 0)"-"int_record(x / 0)"])))]) :-
    record_divisor_join_facts(Form,First,Second,Facts,Join,Right),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,2),
    assert_binary_classification(Summary,unsupported,1),
    catch(certificate([refused_divisor(Right,'Divide')|Facts],_),
          error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_join('Divide',Join)).

test(written_record_divisor_join_requires_refusal_at_agreeing_path,
     [forall(member(Second-Inner,["int_record(x / 0)"-2,"sibling_record(x / 0)"-2,
                                  "{n: missing, other: 1}"-1]))]) :-
    record_divisor_join_facts(if,"int_record(x / 0)",Second,Facts,_,Right),
    certificate([refused_divisor(Right,'Divide')|Facts],Summary),
    assert_binary_classification(Summary,refused,Inner),
    assert_binary_classification(Summary,unsupported,1),
    catch(certificate(Facts,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

test(written_record_divisor_join_with_unmodeled_generic_stays_unsupported,
     [forall(member(Form,[if,nested]))]) :-
    record_divisor_join_facts(Form,"int_record(x / 0)","unknown_record(x / 0, true)",Facts,_,Right),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,2),
    assert_binary_classification(Summary,unsupported,1),
    certificate([refused_divisor(Right,'Divide')|Facts],Summary).

% The arm already failed in its prefix, but that failure supplies no
% evidence about the type of the selected field in its tail.
computed_record_divisor_arm(Expr,Arm) :-
    format(string(Arm), 'missing~n    {n: ~s, other: 1}', [Expr]).

test(computed_non_int_record_divisor_join_rejects_forged_refusal,
     [forall(member(Expr,["x == 1","1.0 + 2.0","x < 1","-(1.0 + 2.0)","not true","true and false"]))]) :-
    computed_record_divisor_arm(Expr,Arm),
    observed_record_divisor_join_facts(if,"int_record(x / 0)",Arm,Facts,Join,Right),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,1),
    assert_binary_classification(Summary,unsupported,1),
    mask_record_divisor_join_operands(Facts,Right,Masked),
    catch(certificate([refused_divisor(Right,'Divide')|Masked],_),
          error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-conflicting_divisor_join('Divide',Join)).

test(computed_record_divisor_join_requires_refusal_at_agreeing_path,
     [forall(member(Expr-Refused,["x + 1"-2,"true + 1"-3,"true == 1"-3]))]) :-
    computed_record_divisor_arm(Expr,Arm),
    observed_record_divisor_join_facts(if,"int_record(x / 0)",Arm,Facts,_,Right),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,Refused),
    mask_record_divisor_join_operands(Facts,Right,Masked),
    selectchk(refused_divisor(Right,'Divide'),Masked,WithoutDiagnostic),
    % In the invalid computation control, incompatible inputs prove that
    % there is no competing result even without the recorded operand error.
    exclude(=(refused_operator_operand(_)),WithoutDiagnostic,WithoutRefusals),
    catch(certificate(WithoutRefusals,_),error(invalid_certificate(test,Id,Detail),_),true),
    assertion(Id-Detail == Right-missing_divisor_refusal('Divide',value(0))).

test(unmodeled_operator_result_leaves_record_divisor_join_unsupported) :-
    computed_record_divisor_arm("{item: x} == {item: 1}",Arm),
    observed_record_divisor_join_facts(if,"int_record(x / 0)",Arm,Facts,_,Right),
    assertion(\+ memberchk(refused_divisor(Right,'Divide'),Facts)),
    certificate(Facts,Summary),
    assert_binary_classification(Summary,refused,1),
    assert_binary_classification(Summary,unsupported,1),
    % A present observation cannot turn the unmodeled arm into either a
    % confirmed conflict or a certified divisor refusal. Leave it unsupported.
    certificate([refused_divisor(Right,'Divide')|Facts],Summary).

test(missing_divisor_token_is_not_a_value_or_dynamic_evidence) :-
    operator_value_facts(Facts),
    memberchk(signature(F,computed,_,int,[],true),Facts),
    memberchk(node(F,_,binary('Subtract'),[_,R],_,_,_),Facts),
    selectchk(operator_integer_token(R,1),Facts,Rest), certificate(Rest,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported binary: 1")),
    assertion(sub_string(Summary,_,_,_,"refused binary: 4")),
    assertion(sub_string(Summary,_,_,_,"synthesized binary: 5")).

test(corrupt_literal_in_clean_body,
     [throws(error(invalid_certificate(test,_,literal_operator_admission(binary('ShiftLeft'),64)),_))]) :-
    operator_value_facts(Facts),
    memberchk(signature(F,small,_,int,[],false),Facts),
    memberchk(node(F,_,binary('ShiftLeft'),[_,R],_,_,_),Facts),
    select(operator_integer_token(R,0),Facts,Rest),
    certificate([operator_integer_token(R,64)|Rest],_).

perform_inputs(Facts) :-
    module_facts("effect Supply\n  sample(x: Int) -> Int\nend\nfn good() -> Int\n  perform Supply::sample(1)\nend\nfn wrong_type() -> Int\n  perform Supply::sample(true)\nend\nfn wrong_arity() -> Int\n  perform Supply::sample()\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Bool\n  1\nend\n",Facts).

test(perform_from_source) :-
    perform_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 1")),
    assertion(sub_string(Summary,_,_,_,"refused perform: 2")).

argument_perform_inputs(Facts) :-
    module_facts("effect Supply\n sample() -> Int\nend\nfn keep(x: Int) -> Int\n x\nend\nfn nested(flag: Bool) -> Int effects [Supply]\n keep(keep(if flag\n  perform Supply::sample()\n else\n  0\n end))\nend\nfn bad() -> Int effects [Supply]\n keep(perform Supply::sample(), 0)\nend\nfn anchor() -> Int\n 0\nend\nfn rejected() -> Int\n false\nend\n",Facts).

test(perform_in_admitted_call_argument) :-
    argument_perform_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported perform: 1")).

test(corrupt_perform_in_admitted_argument,
    [throws(error(invalid_certificate(test,_,operation_effects(['Supply'],[])),_))]) :-
    argument_perform_inputs(Facts), memberchk(signature(F,nested,_,int,_,false),Facts),
    K = perform(['Supply'],sample),
    selectchk(node(F,N,K,[],E,int,['Supply']),Facts,node(F,N,K,[],E,int,[]),Changed),
    certificate(Changed,_).

deferred_argument_perform_facts(Facts) :-
    module_facts("effect Supply\n sample(x: Int) -> Int\nend\nhandler supply() for Supply\n sample(x) => x\nend\nfn sink(x: Int) -> ()\n ()\nend\nfn short() -> () effects [Supply]\n defer sink(perform Supply::sample(1))\n ()\nend\nfn block() -> () effects [Supply]\n defer\n  sink(perform Supply::sample(2))\n end\n ()\nend\nfn bad() -> () effects [Supply]\n defer sink(perform Supply::sample(3), 0)\n ()\nend\nfn masked() -> ()\n handle begin\n  defer sink(perform Supply::sample(4))\n  ()\n end with supply()\nend\nfn anchor() -> Int\n 0\nend\nfn rejected() -> Int\n false\nend\n",Facts).

test(perform_in_deferred_call_argument) :-
    deferred_argument_perform_facts(Facts),
    memberchk(signature(_,short,[],unit,['Supply'],false),Facts),
    memberchk(signature(_,block,[],unit,['Supply'],false),Facts),
    memberchk(signature(_,masked,[],unit,[],false),Facts),
    memberchk(signature(F,bad,[],unit,['Supply'],_),Facts),
    memberchk(node(F,Call,call,_,_,_,_),Facts),
    memberchk(decision(Call,sink,some(_),false,false,_),Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported perform: 2")).

test(corrupt_perform_in_deferred_call_argument,
    [forall(member(Body,[short,block])),
     throws(error(invalid_certificate(test,_,operation_effects(['Supply'],[])),_))]) :-
    deferred_argument_perform_facts(Facts),
    memberchk(signature(F,Body,[],unit,['Supply'],false),Facts),
    K = perform(['Supply'],sample),
    selectchk(node(F,N,K,Args,E,int,['Supply']),Facts,node(F,N,K,Args,E,int,[]),Changed),
    certificate(Changed,_).

test(corrupt_perform, [forall(member(Corruption,[result,effect,admission])),
    throws(error(invalid_certificate(test,_,_),_))]) :-
    perform_inputs(Facts),
    once((member(OldDecision,Facts), OldDecision = performed(N,'Supply',sample,[int],int,true),
          member(OldNode,Facts), OldNode = node(F,N,Kind,Args,E,int,['Supply']))),
    ( Corruption == admission -> Old = OldDecision, New = performed(N,'Supply',sample,[int],int,false)
    ; Old = OldNode,
      ( Corruption == effect -> New = node(F,N,Kind,Args,E,int,['Other'])
      ; New = node(F,N,Kind,Args,E,bool,['Supply']) ) ),
    append(Prefix,[Old|Suffix],Facts), !,
    append(Prefix,[New|Suffix],Changed), certificate(Changed,_).

match_operation_facts(Facts) :-
    module_facts("effect Ask\n\tgate() -> Bool\n\tvalue(x: Int) -> Int\nend\n\neffect Log\n\tvalue() -> Int\nend\n\nhandler answer() for Ask\n\tgate() => true\n\tvalue(x) => x\nend\n\nfn sample() -> Int effects [Log]\n\thandle\n\t\tmatch perform Ask::gate()\n\t\t\ttrue => perform Ask::value(1)\n\t\t\tfalse => perform Log::value()\n\t\tend\n\twith\n\t\tanswer()\n\tend\nend\n\nfn keep(x: Int) -> Int\n\tx\nend\n\nfn failed(flag: Bool) -> Int\n\thandle\n\t\tmatch flag\n\t\t\ttrue => perform Ask::value(false)\n\t\t\tfalse => 0\n\t\tend\n\twith\n\t\tanswer()\n\tend\nend\n\nfn transaction(flag: Bool) -> Int\n\thandle\n\t\tmatch flag\n\t\t\ttrue => keep(perform Ask::value(1))\n\t\t\tfalse => 0\n\t\tend\n\twith\n\t\tanswer()\n\tend\nend\n\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(perform_inside_handled_match) :-
    match_operation_facts(Facts),
    memberchk(signature(_,sample,[],int,['Log'],false),Facts),
    memberchk(signature(F,failed,_,int,[],true),Facts),
    memberchk(node(F,Use,perform(['Ask'],value),_,_,_,_),Facts),
    memberchk(performed(Use,'Ask',value,[int],int,false),Facts),
    memberchk(signature(_,transaction,_,int,[],false),Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 3")),
    assertion(sub_string(Summary,_,_,_,"unsupported perform: 2")).

test(corrupt_operation_inside_handled_match,
    [forall(member(Effect-Name-T-Row-Wrong,['Ask'-gate-bool-[]-['Ask'],
        'Ask'-value-int-[]-['Ask'],'Log'-value-int-['Log']-[]])),
     throws(error(invalid_certificate(test,_,operation_effects(Row,Wrong)),_))]) :-
    match_operation_facts(Facts), memberchk(signature(F,sample,[],int,['Log'],false),Facts),
    selectchk(node(F,N,perform([Effect],Name),Args,E,T,Row),Facts,
              node(F,N,perform([Effect],Name),Args,E,T,Wrong),Changed),
    certificate(Changed,_).

handled_operation_facts(Facts,F) :-
    module_facts("effect Ask\n read(x: Int) -> Int\nend\neffect Other\n read(x: Int) -> Int\nend\nhandler answer(seed: Int) for Ask effects [Other]\n read(x) => perform Other::read(seed)\nend\nfn inside() -> Int effects [Other]\n handle begin\n  let first: Int = perform Ask::read(7)\n  perform Other::read(first)\n end with answer(3)\nend\nfn wrong() -> Int effects [Other]\n handle perform Ask::read(false) with answer(3)\nend\nfn construction() -> Int effects [Ask, Other]\n handle 0 with answer(perform Ask::read(5))\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,inside,[],int,['Other'],false),Facts).

test(handled_operation_rows_and_scope) :-
    handled_operation_facts(Facts,F),
    assertion(memberchk(node(F,_,perform(['Ask'],read),[_],int,int,[]),Facts)),
    assertion(memberchk(node(F,_,perform(['Other'],read),[_],int,int,['Other']),Facts)),
    memberchk(signature(G,wrong,[],int,_,true),Facts),
    assertion((memberchk(node(G,N,perform(['Ask'],read),[_],_,_,_),Facts),
               memberchk(performed(N,'Ask',read,[int],int,false),Facts))),
    memberchk(signature(H,construction,[],int,_,false),Facts),
    assertion(memberchk(node(H,_,perform(['Ask'],read),[_],int,int,['Ask']),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 4")),
    assertion(sub_string(Summary,_,_,_,"unsupported perform: 1")).

test(corrupt_handled_operation_row,
    [forall(member(Effect-Retained-Altered,['Ask'-[]-['Ask'],'Other'-['Other']-[]])),
     throws(error(invalid_certificate(test,_,operation_effects(Retained,Altered)),_))]) :-
    handled_operation_facts(Facts,F),
    selectchk(node(F,N,perform([Effect],read),Args,E,int,Retained),Facts,
              node(F,N,perform([Effect],read),Args,E,int,Altered),Changed),
    certificate(Changed,_).

construction_operation_facts(Facts) :-
    module_facts("effect Ask\n read() -> Int\nend\neffect Other\n read() -> Int\nend\nhandler answer(seed: Int) for Ask\n read() => seed\nend\nhandler other(seed: Int) for Other\n read() => seed\nend\nfn keep(value: Int) -> Int\n value\nend\nfn flat() -> Int effects [Ask]\n handle\n  let held: Int = 0\n  held\n with\n  answer(perform Ask::read()),\n  other(perform Ask::read())\n end\nend\nfn reversed() -> Int effects [Ask]\n handle\n  let held: Int = 0\n  held\n with\n  other(perform Ask::read()),\n  answer(0)\n end\nend\nfn nested() -> Int\n handle handle begin\n  let held: Int = 0\n  held\n end with other(perform Ask::read()) with answer(0)\nend\npub fn failed() -> Int\n handle 0 with\n  other(perform Ask::read()),\n  answer(0)\n end\nend\nfn transaction() -> Int effects [Ask]\n handle 0 with other(keep(perform Ask::read()))\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(construction_operations_only_remove_preceding_labels) :-
    construction_operation_facts(Facts),
    memberchk(signature(F,flat,[],int,['Ask'],false),Facts),
    memberchk(node(F,H,handle(2),[_,Own,Inner],_,int,_),Facts),
    assertion(memberchk(handler_entry(H,0,answer,'Ask',[int],[],[Own],true),Facts)),
    assertion(memberchk(handler_entry(H,1,other,'Other',[int],[],[Inner],true),Facts)),
    assertion(memberchk(node(F,Own,perform(['Ask'],read),[],int,int,['Ask']),Facts)),
    assertion(memberchk(node(F,Inner,perform(['Ask'],read),[],int,int,[]),Facts)),
    memberchk(signature(R,reversed,[],int,['Ask'],false),Facts),
    assertion(memberchk(node(R,_,perform(['Ask'],read),[],int,int,['Ask']),Facts)),
    memberchk(signature(N,nested,[],int,[],false),Facts),
    assertion(memberchk(node(N,_,perform(['Ask'],read),[],int,int,[]),Facts)),
    assertion(memberchk(signature(_,failed,[],int,['Ask'],true),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 4")),
    assertion(sub_string(Summary,_,_,_,"unsupported perform: 2")).

test(corrupt_construction_operation_row,
    [forall(member(Body-Retained-Altered,[flat-[]-['Ask'],flat-['Ask']-[],reversed-['Ask']-[],nested-[]-['Ask']])),
     throws(error(invalid_certificate(test,_,operation_effects(Retained,Altered)),_))]) :-
    construction_operation_facts(Facts), memberchk(signature(F,Body,[],int,_,false),Facts),
    selectchk(node(F,N,perform(['Ask'],read),[],E,int,Retained),Facts,
              node(F,N,perform(['Ask'],read),[],E,int,Altered),Changed),
    certificate(Changed,_).

test(construction_operation_needs_all_selected_entries) :-
    construction_operation_facts(Facts), memberchk(signature(F,flat,[],int,_,false),Facts),
    memberchk(node(F,H,handle(2),_,_,int,_),Facts),
    selectchk(handler_entry(H,0,answer,'Ask',[int],[],[_],true),Facts,Changed),
    certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted perform: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported perform: 4")).

arm_root_inputs(Facts) :-
    module_facts("type State\n  Ready\n  Closed\nend\nfn pick(subject: State, other: State) -> State\n  let alias = subject\n  match alias\n    Ready => other\n    Closed => subject\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Bool\n  1\nend\n",Facts).

test(distinct_root_inside_arm) :-
    arm_root_inputs(Facts), certificate(Facts,Summary),
    % The subject narrows through the matched alias; the unrelated parameter
    % with the identical declared type does not.
    assertion(sub_string(Summary,_,_,_,"synthesized local: 4")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported local:")).

test(corrupt_alias_constructor_arm,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,subject),_)),_))]) :-
    arm_root_inputs(Facts), memberchk(signature(F,pick,_,_,_,false),Facts),
    B = adt(resolved('State'),'State',[]),
    selectchk(node(F,N,local(Key,subject),[],E,singleton(B,'Closed'),[]),Facts,
              node(F,N,local(Key,subject),[],E,singleton(B,'Ready'),[]),Corrupt),
    certificate(Corrupt,_).

test(corrupt_distinct_arm_read, [throws(error(invalid_certificate(test,_,synthesis(local(_,other),int)),_))]) :-
    arm_root_inputs(Facts),
    append(Prefix,[node(F,N,local(Key,other),[],Expected,_,[])|Suffix],Facts), !,
    append(Prefix,[node(F,N,local(Key,other),[],Expected,int,[])|Suffix],Changed),
    certificate(Changed,_).

arm_constructor_inputs(Facts) :-
    module_facts("type State\n  Ready\n  Closed\nend\nfn use_ready(subject: State::Ready) -> State\n  subject\nend\nfn pick(subject: State) -> State\n  match subject\n    Ready => use_ready(subject)\n    Closed => subject\n  end\nend\nfn impossible(subject: State::Ready) -> State\n  match subject\n    Closed => subject\n    Ready => subject\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(constructor_root_read) :-
    arm_constructor_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 4")),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 2")).

test(corrupt_constructor_root_read,[throws(error(invalid_certificate(test,_,synthesis(local(_,subject),_)),_))]) :-
    arm_constructor_inputs(Facts), memberchk(signature(F,pick,_,_,_,false),Facts),
    B = adt(resolved('State'),'State',[]),
    selectchk(node(F,N,local(Key,subject),[],E,singleton(B,'Closed'),[]),Facts,
              node(F,N,local(Key,subject),[],E,singleton(B,'Ready'),[]),Corrupt),
    certificate(Corrupt,_).

residual_arm_inputs(Facts) :-
    module_facts("type Signal\n  Amber(Int)\n  Green\n  Red\nend\nfn read(input: Signal) -> Signal\n  let alias = input\n  match alias\n    Amber(_) => Green\n    _ => input\n  end\nend\nfn select(holder: {signal: Signal}) -> Signal\n  match holder.signal\n    Amber(_) => Green\n    Red => Green\n    catch => holder.signal\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(residual_match_arms) :-
    residual_arm_inputs(Facts), certificate(Facts,Summary),
    forall(member(Expected,["synthesized local: 5","synthesized field: 2","incompatible bool: 1"]),
           assertion(sub_string(Summary,_,_,_,Expected))).

test(corrupt_residual_local,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,input),_)),_))]) :-
    residual_arm_inputs(Facts), memberchk(signature(F,read,_,_,_,false),Facts),
    B = adt(resolved('Signal'),'Signal',[]),
    selectchk(node(F,N,local(K,input),[],E,finite_set(B,['Green','Red']),[]),Facts,
              node(F,N,local(K,input),[],E,singleton(B,'Green'),[]),Changed),
    certificate(Changed,_).

test(corrupt_residual_field,
     [throws(error(invalid_certificate(test,_,field(signal,_,_,[])),_))]) :-
    residual_arm_inputs(Facts), memberchk(signature(F,select,_,_,_,false),Facts),
    B = adt(resolved('Signal'),'Signal',[]),
    selectchk(node(F,N,field(signal),Cs,E,singleton(B,'Green'),[]),Facts,
              node(F,N,field(signal),Cs,E,singleton(B,'Red'),[]),Changed),
    certificate(Changed,_).

residual_binder_inputs(Facts) :-
    module_facts("type Signal\n  Amber(Int)\n  Green\n  Red\nend\nfn read(input: Signal) -> Signal\n  let alias = input\n  match alias\n    Amber(_) => Green\n    remaining => remaining\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(residual_match_binding) :-
    residual_binder_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 3")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported local:")).

test(corrupt_residual_binding,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,remaining),_)),_))]) :-
    residual_binder_inputs(Facts),
    B = adt(resolved('Signal'),'Signal',[]),
    memberchk(arm(_,N,binding(K,remaining)),Facts),
    selectchk(node(F,N,local(K,remaining),[],E,finite_set(B,['Green','Red']),[]),Facts,
              node(F,N,local(K,remaining),[],E,B,[]),Changed),
    certificate(Changed,_).

test(nested_arm_root_comparison) :-
    rules(Rules), index_rules(Rules,Index),
    assertion(derive(Index,arm_unchanged([distinct,distinct]),_)),
    assertion(\+ derive(Index,arm_unchanged([distinct,same]),_)),
    assertion(\+ derive(Index,arm_unchanged([same,distinct]),_)).

nested_arm_reads(Facts) :-
    module_facts("type Signal\n  Red\n  Yellow\n  Green\nend\nfn join(a: Signal, b: Signal) -> Signal\n  a\nend\nfn pick(first: Signal, second: Signal) -> Signal\n  match first\n    Red => match second\n      Red => join(first, second)\n      _ => first\n    end\n    _ => match second\n      Red => first\n      _ => second\n    end\n  end\nend\nfn same(first: Signal) -> Signal\n  match first\n    Red => begin\n      let alias = first\n      match alias\n        Red => first\n      end\n    end\n    _ => first\n  end\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(outer_arm_reads_under_distinct_match) :-
    nested_arm_reads(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 1")).

test(corrupt_outer_arm_read_under_distinct_match,
    [forall(member(Refined,[singleton(adt(resolved('Signal'),'Signal',[]),'Red'),
                            finite_set(adt(resolved('Signal'),'Signal',[]),['Yellow','Green'])])),
     throws(error(invalid_certificate(test,_,synthesis(local(_,first),_)),_))]) :-
    nested_arm_reads(Facts), memberchk(signature(F,pick,_,_,_,false),Facts),
    memberchk(node(F,Outer,match,[_,Ctor,Catch],_,_,_),Facts),
    ( Refined = singleton(_,_) -> Arm = Ctor ; Arm = Catch ),
    memberchk(arm(Outer,Arm,_),Facts),
    memberchk(node(F,Arm,match,[_,Inner|_],_,_,_),Facts),
    ( Refined = singleton(_,_) -> memberchk(node(F,Inner,call,[_,N,_],_,_,_),Facts)
    ; N = Inner ),
    selectchk(node(F,N,local(Key,first),[],E,Refined,[]),Facts,
              node(F,N,local(Key,first),[],E,int,[]),Changed),
    certificate(Changed,_).

hole_inputs(Facts) :-
    module_facts("fn check() -> Bool\n  _\n  let annotated: Int = _\n  _\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Bool\n  1\nend\n",Facts).

test(hole_context_from_source) :-
    hole_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual hole: 3")).

test(corrupt_hole_context, [forall(member(Type,[none,int,bool])),
    throws(error(invalid_certificate(test,_,hole_type(Type,_,_,_)),_))]) :-
    hole_inputs(Facts),
    append(Prefix,[node(F,N,hole,Children,Type,Type,[])|Suffix],Facts), !,
    append(Prefix,[node(F,N,hole,Children,string,string,[])|Suffix],Changed),
    certificate(Changed,_).

child_hole_inputs(Facts) :-
    module_facts("fn take(x: Bool, y: Int) -> Bool\n  x\nend\nfn argument() -> Bool\n  take(true, _)\nend\nfn field() -> {flag: Bool, value: Int}\n  {value: _, flag: _}\nend\nfn discarded() -> Int\n  {value: _}\n  0\nend\nfn bad() -> Bool\n  1\nend\n",Facts).

test(child_hole_context_from_source) :-
    child_hole_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual hole: 3")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | hole | rules | hole_context | 1 |" )).

test(corrupt_child_hole_context, [forall(member(Site,[argument,field])),
    throws(error(invalid_certificate(test,_,hole_type(int,int,int,[fs])),_))]) :-
    child_hole_inputs(Facts), memberchk(signature(F,Site,_,_,_,_),Facts),
    append(Prefix,[node(F,N,hole,[],int,int,[])|Suffix],Facts), !,
    append(Prefix,[node(F,N,hole,[],int,int,[fs])|Suffix],Changed),
    certificate(Changed,_).

conditional_hole_inputs(Facts) :-
    module_facts("fn choice(state: Option<Bool>) -> Option<{value: String}>\n match state\n  Some(_) => Some({value: _field})\n  None => if _condition\n   None\n  else\n   _branch\n  end\n end\nend\nfn unit_branch(flag: Bool) -> Int\n if flag\n  _unit\n end\n 1\nend\nfn before_tail(flag: Bool) -> Int\n if flag\n  _earlier\n  1\n else\n  2\n end\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(conditional_hole_context_from_source) :-
    conditional_hole_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual hole: 5")).

test(corrupt_conditional_hole_context,
    [forall(member(T,[bool,unit,string,adt(builtin,'Option',[record([value-string])])])),
     throws(error(invalid_certificate(test,_,hole_type(T,_,_,_)),_))]) :-
    conditional_hole_inputs(Facts),
    selectchk(node(F,N,hole,[],T,T,[]),Facts,node(F,N,hole,[],T,T,[fs]),Changed),
    certificate(Changed,_).

unconstrained_hole_inputs(Facts) :-
    module_facts("fn if_unused(flag: Bool) -> Int\n let ignored = if flag\n  _\n else\n  1\n end\n 2\nend\nfn match_discarded(flag: Bool) -> Int\n match flag\n  true => 1\n  false => _\n end\n 2\nend\nfn read_later(flag: Bool) -> Int\n let used = if flag\n  1\n else\n  _\n end\n let result: Int = used\n result\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(hole_uses_only_the_independently_available_result_context) :-
    unconstrained_hole_inputs(Facts),
    forall(member(Name-T,[if_unused-none,match_discarded-int]),
        ( memberchk(signature(F,Name,_,int,[],false),Facts),
          assertion(memberchk(node(F,_,hole,[],T,T,[]),Facts)) )),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual hole: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported hole: 1")).

test(corrupt_independent_hole_result_context,
    [forall(member(Name-T,[if_unused-none,match_discarded-int])),
     throws(error(invalid_certificate(test,_,hole_type(T,bool,T,[])),_))]) :-
    unconstrained_hole_inputs(Facts), memberchk(signature(F,Name,_,int,[],false),Facts),
    selectchk(node(F,N,hole,[],T,T,[]),Facts,node(F,N,hole,[],bool,T,[]),Changed),
    certificate(Changed,_).

test(recovery_placeholder_not_checked) :-
    certificate([signature(1,f,[],int,[],false),root(1,expr,2),node(1,2,int,[],int,int,[]),
                 signature(3,bad,[],bool,[],true),root(3,expr,4),node(3,4,int,[],bool,int,[]),
                 node(3,5,missing,[],int,none,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"2/3 expressions checked")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | missing | outside | recovery_result | 1 |" )).

published_value_inputs(Facts) :-
    module_facts("let count: Int = 7\nlet state: {flag: Bool} = {flag: true}\nlet absent: String = false\nfn good() -> Int\n  count\nend\nfn reads_record() -> {flag: Bool}\n  state\nend\nfn withheld() -> String\n  absent\nend\nfn incompatible() -> Bool\n  1\nend\n",Facts).

test(published_module_value_references) :-
    published_value_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 2")),
    once((member(node(_,A,name([absent]),[],_,none,[]),Facts),
          \+ memberchk(module_value_reference(A,_),Facts))),
    assertion(\+ member(published_module_value(ref(_,absent),_),Facts)).

test(corrupt_published_module_value_read, [forall(member(Change,[result,alias,owner,effects])),
    throws(error(invalid_certificate(test,_,_),_))]) :-
    published_value_inputs(Facts),
    once((member(OLD,Facts), OLD = node(F,N,name([count]),[],C,int,[]),
          memberchk(module_value_reference(N,Key),Facts))),
    ( Change == result -> Old = OLD, New = node(F,N,name([count]),[],C,bool,[])
    ; Change == effects -> Old = OLD, New = node(F,N,name([count]),[],C,int,[time])
    ; Old = module_value_reference(N,Key),
      ( Change == alias -> memberchk(published_module_value(Other,record(_)),Facts)
      ; Other = ref(owner(other,other),count) ),
      New = module_value_reference(N,Other) ),
    selectchk(Old,Facts,New,Mutated), certificate(Mutated,_).

pipeline_inputs(Facts) :-
    module_facts("fn choose(x: Int, y: Bool) -> Int\n  x\nend\nfn good() -> Int\n  1 |> choose(false)\nend\nfn bad() -> Int\n  false |> choose(true)\nend\nfn wrong_root() -> Bool\n  1\nend\n",Facts).

test(pipeline_call_from_source) :-
    pipeline_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"admitted binary: 1")),
    assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    assertion(sub_string(Summary,_,_,_,"target call: 2")).

test(corrupt_pipeline, [forall(member(Corruption,[result,evidence,admission])),
    throws(error(invalid_certificate(test,_,_),_))]) :-
    pipeline_inputs(Facts),
    once((member(Node,Facts), Node = node(F,N,binary('PipeGreater'),[L,R],E,int,[]),
          member(Decision,Facts),
          Decision = pipeline_decision(R,H,Origin,true,true,[evidence(L,accepted),evidence(A,accepted)]))),
    ( Corruption == result -> Old = Node, New = node(F,N,binary('PipeGreater'),[L,R],E,bool,[])
    ; Old = Decision,
      ( Corruption == admission -> New = pipeline_decision(R,H,Origin,true,false,[evidence(L,accepted),evidence(A,accepted)])
      ; New = pipeline_decision(R,H,Origin,true,true,[evidence(A,accepted),evidence(L,accepted)]) ) ),
    append(Prefix,[Old|Suffix],Facts), !,
    append(Prefix,[New|Suffix],Mutated), certificate(Mutated,_).

test(corrupt_operator_result, [forall(member(Kind-Operands-Expected-Result,[
    binary('Add')-[float,float]-none-float,
    binary('Less')-[int,int]-float-bool,
    prefix('Not')-[bool]-none-bool])),
    throws(error(invalid_certificate(test,2,operator_result(Kind,Operands,Result,string)),_))]) :-
    findall(node(1,Id,T,[],none,T,[]),(nth1(J,Operands,T),Id is J+2),Children),
    findall(Id,member(node(_,Id,_,_,_,_,_),Children),Ids),
    append([signature(1,f,[],int,[],false),node(1,2,Kind,Ids,Expected,string,[])],Children,Facts),
    certificate(Facts,_).

pipeline_target_inputs(Facts) :-
    module_facts("fn make(value: Int, callback: fn(Int) -> Int) -> fn(Int) -> Int\n  callback\nend\nfn non_call() -> Int\n  1 |> 2\nend\nfn non_name(callback: fn(Int) -> Int) -> Int\n  1 |> make(0, callback)(2)\nend\nfn ordinary(callback: fn(Int) -> Int) -> Int\n  1 |> make(callback)\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Bool\n  1\nend\n",Facts).

test(pipeline_target_refusal_from_source) :-
    pipeline_target_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused binary: 2")),
    findall(R,member(refused_pipeline_target(R),Facts),Targets),
    assertion(length(Targets,2)),
    exclude(is_pipeline_target_refusal,Facts,Unobserved), certificate(Unobserved,Unproved),
    assertion(\+ sub_string(Unproved,_,_,_,"refused binary:")).

is_pipeline_target_refusal(refused_pipeline_target(_)).

test(corrupt_pipeline_target, [forall(member(Corruption,[named_call,result])),
    throws(error(invalid_certificate(test,_,pipeline_target_refusal(_,_,_)),_))]) :-
    pipeline_target_inputs(Facts),
    ( Corruption == named_call ->
        once((member(Old,Facts), Old = node(F,N,binary('PipeGreater'),[L,R],E,_,[]),
              memberchk(pipeline_decision(R,make,some(_),true,true,_),Facts))),
        New = node(F,N,binary('PipeGreater'),[L,R],E,none,[]),
        Extra = [refused_pipeline_target(R)]
    ; once((member(Old,Facts), Old = node(F,N,binary('PipeGreater'),[L,R],E,none,[]),
            memberchk(refused_pipeline_target(R),Facts))),
      New = node(F,N,binary('PipeGreater'),[L,R],E,int,[]), Extra = [] ),
    append(Prefix,[Old|Suffix],Facts), !,
    append(Prefix,[New|Suffix],Mutated), append(Mutated,Extra,Input), certificate(Input,_).

test(selection_from_source) :-
    module_facts("fn choose(r: {a: String, b: Int}) -> Int\n  r.b\nend\nfn fail(r: {a: Int}) -> Int\n  r.b\nend\nfn ok() -> Int\n  0\nend\nfn bad() -> Bool\n  1\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized field: 1")),
    assertion(sub_string(Summary,_,_,_,"absent_field field: 1")).

field_arm_inputs(Facts) :-
    module_facts("type State\n  Ready\n  Closed\nend\nfn pick(holder: {session: {state: State}}, other: {state: State}) -> State\n  let alias = holder\n  match holder.session.state\n    Ready => alias.session.state\n    Closed => other.state\n  end\nend\nfn good() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(field_selection_in_constructor_arms) :-
    field_arm_inputs(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized field: 5")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported field:")).

test(corrupt_field_refinement,
     [throws(error(invalid_certificate(test,_,field(state,_,adt(resolved('State'),'State',[]),[])),_))]) :-
    field_arm_inputs(Facts), memberchk(arm(_,Id,variant(['Ready'],[])),Facts),
    selectchk(node(F,Id,field(state),Children,Hint,singleton(Base,'Ready'),[]),Facts,
              node(F,Id,field(state),Children,Hint,Base,[]),Changed),
    certificate(Changed,_).

temporary_field_inputs(Facts) :-
    module_facts("type State\n  Ready\n  Closed\nend\nfn keep(r: { state : State }) -> { state : State }\n  r\nend\nfn accept(value: State::Ready) -> State\n  value\nend\nfn read(r: { state : State }) -> State\n  match keep(r).state\n    Ready => keep(r).state\n    Closed => r.state\n  end\nend\nfn rejected(r: { state : State }) -> State\n  match { state: r.state }.state\n    Ready => accept({ state: r.state }.state)\n    Closed => r.state\n  end\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(temporary_field_reads) :-
    temporary_field_inputs(Facts), certificate(Facts,Summary),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported field:")),
    assertion(sub_string(Summary,_,_,_,"synthesized field: 8")),
    memberchk(signature(F,rejected,_,_,[],true),Facts),
    memberchk(node(F,N,field(state),[Base],singleton(_,'Ready'),adt(_,_,[]),[]),Facts),
    memberchk(node(F,Base,record([state]),_,_,_,[]),Facts),
    memberchk(node(F,_,call,[_,N],_,_,_),Facts).

test(temporary_field_rejects_forged_narrowing,
     [throws(error(invalid_certificate(test,_,field(state,_,singleton(_,'Ready'),[])),_))]) :-
    temporary_field_inputs(Facts),
    memberchk(signature(F,read,_,_,[],false),Facts),
    memberchk(arm(_,N,variant(['Ready'],[])),Facts),
    selectchk(node(F,N,field(state),Ids,E,Base,[]),Facts,
              node(F,N,field(state),Ids,E,singleton(Base,'Ready'),[]),Edited),
    certificate(Edited,_).

disjoint_field_inputs(Facts) :-
    module_facts("type State\n  Ready\n  Closed\nend\nfn pick(r: { entry : { left : State, right : State }, flag : Bool }) -> State\n  let alias = r\n  match r.flag\n    true => match r.entry.left\n      Ready => alias.entry.right\n      Closed => alias.entry.right\n    end\n    false => r.entry.right\n  end\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(disjoint_field_path_preserves_siblings_in_nested_arms) :-
    disjoint_field_inputs(Facts), certificate(Facts,Summary),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported field:")),
    assertion(sub_string(Summary,_,_,_,"synthesized field: 9")).

test(disjoint_field_path_rejects_refinement_from_sibling,
     [throws(error(invalid_certificate(test,_,field(right,_,singleton(_,'Ready'),[])),_))]) :-
    disjoint_field_inputs(Facts), memberchk(arm(_,N,variant(['Ready'],[])),Facts),
    selectchk(node(F,N,field(right),Ids,E,Base,[]),Facts,
              node(F,N,field(right),Ids,E,singleton(Base,'Ready'),[]),Edited),
    certificate(Edited,_).

nested_field_residual_inputs(Facts) :-
    module_facts("type State\n  Ready\n  Closed\n  Failed\nend\nfn pick(r: { entry : { state : State } }) -> State\n  let holder = r\n  match r.entry.state\n    Ready => Ready\n    remaining => begin\n      let alias = remaining\n      match alias\n        Closed => holder.entry.state\n        Failed => r.entry.state\n      end\n    end\n  end\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(nested_field_refinement_from_residual_alias) :-
    nested_field_residual_inputs(Facts), certificate(Facts,Summary),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported field:")),
    assertion(sub_string(Summary,_,_,_,"synthesized field: 6")).

test(nested_field_rejects_tag_from_outer_arm,
     [throws(error(invalid_certificate(test,_,field(state,_,singleton(_,'Ready'),[])),_))]) :-
    nested_field_residual_inputs(Facts), memberchk(arm(_,N,variant(['Closed'],[])),Facts),
    selectchk(node(F,N,field(state),Ids,E,singleton(Base,'Closed'),[]),Facts,
              node(F,N,field(state),Ids,E,singleton(Base,'Ready'),[]),Edited),
    certificate(Edited,_).

test(corrupt_selection, [forall(member(case(Name,Children,T,Effects),[
    case(x,[3],string,[]), case(y,[3],none,[]), case(x,[3],int,[fs]),
    case(x,[4],int,[]), case(y,[3],int,[])])),
    throws(error(invalid_certificate(test,2,_),_))]) :-
    certificate([signature(1,f,[],int,[],false),node(1,2,field(Name),Children,int,T,Effects),
                 node(1,3,name([r]),[],none,record([x-int]),[])],_).

color_inputs(Facts) :-
    module_facts("type Color\n  Red\n  Green\n  Blue\nend\nfn colors(b: Bool) -> ()\n  let a = [Red, Red]\n  let d = {1: Red, 2: Blue}\n  let k = {(Red): 1, (Blue): 2}\n  let z = if b\n    Red\n  else\n    Green\n  end\n  let m = match b\n    true => Blue\n    false => Green\n  end\n  let c = [z, m]\n  ()\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(source_tag_joins) :-
    color_inputs(Facts), certificate(Facts,Summary),
    forall(member(K-N,[vec-2,dict-2,if-1,match-1]),
        ( format(string(Line),'synthesized ~w: ~d',[K,N]), assertion(sub_string(Summary,_,_,_,Line)) )),
    selectchk(source_adt('Color',[],_),Facts,Missing), certificate(Missing,Unknown),
    forall(member(K-N,[vec-2,dict-2,if-1,match-1]),
        ( format(string(Line),'unsupported ~w: ~d',[K,N]), assertion(sub_string(Unknown,_,_,_,Line)) )).

test(source_tag_order) :-
    rules(Rules), index_rules(Rules,Index), Base = adt(owner(resolved,color),color,[]),
    forall(permutation([[yes,no,no],[no,yes,no],[yes,yes,no]],Order),
        ( findall(T,derive(Index,source_join(Base,[blue,green,red],Order,T),_),Out),
          assertion(Out == [finite_set(Base,[blue,green])]) )).

test(corrupt_source_join,[forall(member(Name,[a,d,k,z,m,c])),
    throws(error(invalid_certificate(test,_,_),_))]) :-
    color_inputs(Facts), Base = adt(resolved('Color'),'Color',[]),
    memberchk(root(F,let(binding(_,Name),none),N),Facts),
    ( Name == a -> Wrong = adt(builtin,'Vec',[Base])
    ; Name == c -> Wrong = adt(builtin,'Vec',[finite_set(Base,['Red','Green'])])
    ; Name == d -> Wrong = adt(builtin,'Dict',[int,Base])
    ; Name == k -> Wrong = adt(builtin,'Dict',[Base,int])
    ; Wrong = Base ),
    selectchk(node(F,N,K,C,none,_,[]),Facts,node(F,N,K,C,none,Wrong,[]),Changed),
    certificate(Changed,_).

join_inputs(Facts) :-
    module_facts("fn choose(b: Bool, x: Option<Int>) -> ()\n  let v = [Some(1), None]\n  let d = {\"a\": Some(1), \"b\": None}\n  let z = if b\n    Some(1)\n  else\n    None\n  end\n  let m = match x\n    Some(n) => Some(n)\n    None => None\n  end\n  ()\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(inferred_tag_joins) :-
    join_inputs(Facts), certificate(Facts,Summary),
    forall(member(K,[vec,dict,if,match]),
        ( format(string(Line),'synthesized ~w: 1',[K]), assertion(sub_string(Summary,_,_,_,Line)) )).

test(inferred_tag_order) :-
    rules(Rules), index_rules(Rules,Index), Base = adt(builtin,'Option',[int]),
    Some = singleton(Base,'Some'), None = singleton(Base,'None'),
    forall((member(Ts,[[Some,None,Some],[Base,None,Some],[Some,Base,Some]]),permutation(Ts,Order)),
        ( findall(T,derive(Index,synth([],arms(Order),T,row([],[])),_),Out),
          assertion(Out == [Base]) )).

test(corrupt_tag_join,[forall(member(K,[vec,dict,if,match])),
    throws(error(invalid_certificate(test,_,_),_))]) :-
    join_inputs(Facts), B = adt(builtin,'Option',[int]), Narrow = singleton(B,'Some'),
    ( K == vec -> T = adt(builtin,'Vec',[Narrow])
    ; K == dict -> T = adt(builtin,'Dict',[string,Narrow])
    ; T = Narrow ),
    selectchk(node(F,N,K,C,none,_,[]),Facts,node(F,N,K,C,none,T,[]),Changed),
    certificate(Changed,_).

test(vector_from_source) :-
    module_facts("fn ok() -> Vec<Int>\n [1, 2]\nend\nfn bad() -> Vec<Int>\n [true]\nend\nfn inferred() -> Int\n let xs = [0, 2]\n 1\nend\nfn empty() -> Vec<Int>\n []\nend\nfn mixed() -> Bool\n let xs = [0, false]\n 0\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual vec: 2")),
    assertion(sub_string(Summary,_,_,_,"synthesized vec: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_collection vec: 2")).

delayed_vector_facts(Facts) :-
    module_facts("fn sample() -> ()\n let values = []\n let fixed: Vec<Int> = values\n ()\nend\nfn tail() -> Vec<String>\n let values = []\n values\nend\nfn prior() -> ()\n let values = []\n vec_len(values)\n let fixed: Vec<String> = values\n ()\nend\nfn incomplete() -> ()\n let values = []\n ()\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_empty_vector_at_first_written_root) :-
    delayed_vector_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 2")).

delayed_vector_peer_facts(Facts) :-
    module_facts("fn vector_tail()\n let values = []\n [[1, 2], values]\nend\nfn dictionary_local() -> ()\n let values = []\n let table = {1: [\"first\"], 2: values}\n ()\nend\nfn reverse()\n let values = []\n [values, [1]]\nend\nfn prior() -> ()\n let values = []\n vec_len(values)\n let group = [[1], values]\n ()\nend\nfn conflict()\n let values = []\n {1: [1], \"two\": values}\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_vector_from_an_independent_earlier_collection_contribution) :-
    delayed_vector_peer_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 3")),
    memberchk(signature(_,conflict,_,_,[],true),Facts).

test(corrupt_delayed_vector_peer_or_collection,
    [forall(member(Mutation,[peer,root])),
     throws(error(invalid_certificate(test,_,delayed_vector_collection(adt(builtin,'Vec',[adt(builtin,'Vec',[int])]))),_))]) :-
    delayed_vector_peer_facts(Facts),
    memberchk(signature(F,vector_tail,_,_,[],false),Facts),
    memberchk(root(F,expr,Root),Facts), memberchk(node(F,Root,vec,[Peer,_],_,_,[]),Facts),
    ( Mutation == peer -> N = Peer ; N = Root ),
    selectchk(node(F,N,vec,Ids,Hint,_,[]),Facts,node(F,N,vec,Ids,Hint,adt(builtin,'Vec',[bool]),[]),Changed),
    certificate(Changed,_).

test(corrupt_delayed_vector_from_collection_peer,
    [throws(error(invalid_certificate(test,_,delayed_vector_context(_,_,adt(builtin,'Vec',[string]))),_))]) :-
    delayed_vector_peer_facts(Facts),
    memberchk(signature(F,dictionary_local,_,unit,[],false),Facts),
    selectchk(completed_local(F,Key,adt(builtin,'Vec',[string])),Facts,
              completed_local(F,Key,adt(builtin,'Vec',[int])),Changed),
    certificate(Changed,_).

test(missing_vector_context_reports_refused_first_reads_and_completion_separately) :-
    module_facts("fn keep<T>(xs: Vec<T>) -> Vec<T>\n xs\nend\nfn consume(n: Int) -> ()\n ()\nend\nfn refused() -> ()\n let xs = []\n consume(begin\n  let bad = 1 % 0\n  keep<Int>(xs)\n  0\n end)\n keep<String>(xs)\n ()\nend\nfn adjacent() -> ()\n let xs = []\n consume(false)\n let kept: Vec<Int> = xs\n ()\nend\nfn absent() -> ()\n let xs = []\n ()\nend\nfn anchor() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"missing vec: 3")),
    forall(member(Gap,["rules | vector_read_in_refused_argument",
                       "rules | vector_completion_context",
                       "facts | vector_completion_observation"]),
        ( format(string(Row),'| missing | vec | ~s | 1 |',[Gap]),
          assertion(sub_string(Summary,_,_,_,Row)) )).

rollback_vector_facts(Facts) :-
    module_facts("fn consume<T, effect E>(input: T) -> () effects [net]
  ()
end

fn keep<T, effect E>(values: Vec<T>) -> Vec<T> effects [db]
  values
end

pub fn kept = keep

fn annotation() -> () effects [db]
  let values = []
  consume<Int>(begin
    let bad = 1 % 0
    kept<Int>(values)
    0
  end)
  let fixed: Vec<String> = values
  ()
end

fn argument() -> () effects [db]
  let values = []
  consume<Int>(begin
    let bad = 1 % 0
    kept<Int>(values)
    0
  end)
  kept<String>(values)
  ()
end

fn intervening() -> () effects [db]
  let values = []
  consume<Int>(begin
    let bad = 1 % 0
    kept<Int>(values)
    0
  end)
  vec_len(values)
  let fixed: Vec<String> = values
  ()
end

fn anchor() -> Int
  1
end

fn bad_result() -> Int
  false
end
",Facts).

test(delayed_vector_completion_after_certified_argument_rollback) :-
    rollback_vector_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 1")),
    assertion(sub_string(Summary,_,_,_,"| missing | vec | rules | vector_read_in_refused_argument | 1 |")),
    memberchk(signature(F,annotation,_,unit,_,true),Facts),
    memberchk(root(F,let(binding(Key,values),none),_),Facts),
    I = adt(builtin,'Vec',[int]), S = adt(builtin,'Vec',[string]),
    assertion(memberchk(node(F,_,local(Key,values),[],I,I,[]),Facts)),
    assertion(memberchk(completed_local(F,Key,S),Facts)).

test(corrupt_vector_completion_after_rollback,
    [forall(member(Mutation,[completion,absent,initializer,read_hint])),
     throws(error(invalid_certificate(test,_,delayed_vector_rollback(_,_,adt(builtin,'Vec',[string]))),_))]) :-
    rollback_vector_facts(Facts),
    memberchk(signature(F,annotation,_,unit,_,true),Facts),
    memberchk(root(F,let(binding(Key,values),none),Init),Facts),
    T = adt(builtin,'Vec',[string]), Other = adt(builtin,'Vec',[int]),
    corrupt_vector_context(Mutation,F,Key,Init,T,Other,Facts,Changed),
    certificate(Changed,_).

test(corrupt_delayed_empty_vector,
    [forall(member(Mutation,[completion,absent,initializer,read_hint])),
     throws(error(invalid_certificate(test,_,delayed_vector_context(_,_,adt(builtin,'Vec',[int]))),_))]) :-
    delayed_vector_facts(Facts),
    memberchk(signature(F,sample,[],unit,[],false),Facts),
    memberchk(root(F,let(binding(Key,values),none),Init),Facts),
    T = adt(builtin,'Vec',[int]), Other = adt(builtin,'Vec',[bool]),
    corrupt_vector_context(Mutation,F,Key,Init,T,Other,Facts,Changed),
    certificate(Changed,_).

corrupt_vector_context(completion,F,Key,_,T,Other,Facts,Changed) :-
    selectchk(completed_local(F,Key,T),Facts,completed_local(F,Key,Other),Changed).
corrupt_vector_context(absent,F,Key,_,T,_,Facts,Changed) :-
    selectchk(completed_local(F,Key,T),Facts,Changed).
corrupt_vector_context(initializer,F,_,Init,_,Other,Facts,Changed) :-
    selectchk(node(F,Init,vec,[],none,none,[]),Facts,node(F,Init,vec,[],none,Other,[]),Changed).
corrupt_vector_context(read_hint,F,Key,_,T,Other,Facts,Changed) :-
    selectchk(node(F,Read,local(Key,values),[],T,T,[]),Facts,
              node(F,Read,local(Key,values),[],Other,T,[]),Changed).

schema_record_completion_facts(Facts) :-
    module_facts("schema Packet\n tags: Vec<Int>\n meta: { flags : Vec<Bool> }\nend\nschema Wrong\n tags: Vec<Int>\n meta: { flags : Int }\nend\nfn accepted() -> ()\n let packet = {tags: [], meta: {flags: []}}\n let wrapped = encode Packet from packet\n ()\nend\nfn bad_field() -> ()\n let packet = {tags: [], meta: {flags: []}}\n let wrapped = encode Wrong from packet\n ()\nend\nfn prior_read() -> ()\n let packet = {tags: [], meta: {flags: []}}\n let fixed: { tags : Vec<Int>, meta : { flags : Vec<Bool> } } = packet\n let wrapped = encode Packet from packet\n ()\nend\nfn independent_refusal() -> Int\n false\nend\n",Facts).

test(schema_encode_completes_first_read_of_record) :-
    schema_record_completion_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context record: 2")),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 4")),
    memberchk(signature(F,bad_field,[],unit,[],true),Facts),
    memberchk(root(F,let(binding(Key,packet),none),_),Facts),
    memberchk(root(F,let(binding(_,wrapped),none),Encode),Facts),
    memberchk(schema_operation(Encode,'Wrong',neutral_encode(_),false),Facts),
    assertion(\+ memberchk(completed_local(F,Key,_),Facts)).

test(corrupt_schema_record_completion,
    [forall(member(Mutation,[completion,read,field,admission])),
     throws(error(invalid_certificate(test,_,_),_))]) :-
    schema_record_completion_facts(Facts),
    memberchk(signature(F,accepted,[],unit,[],false),Facts),
    memberchk(root(F,let(binding(Key,packet),none),Init),Facts),
    memberchk(root(F,let(binding(_,wrapped),none),Encode),Facts),
    corrupt_schema_record(Mutation,F,Key,Init,Encode,Facts,Changed), certificate(Changed,_).

corrupt_schema_record(completion,F,Key,_,_,Facts,Changed) :-
    selectchk(completed_local(F,Key,_),Facts,Changed).
corrupt_schema_record(read,F,Key,_,_,Facts,Changed) :-
    selectchk(node(F,Read,local(Key,packet),[],Hint,Actual,[]),Facts,
              node(F,Read,local(Key,packet),[],none,Actual,[]),Changed), Hint \== none.
corrupt_schema_record(field,F,_,Init,_,Facts,Changed) :-
    memberchk(node(F,Init,record([tags,meta]),[Vec,_],none,none,[]),Facts),
    selectchk(node(F,Vec,vec,[],none,none,[]),Facts,
              node(F,Vec,vec,[],none,adt(builtin,'Vec',[bool]),[]),Changed).
corrupt_schema_record(admission,_,_,_,Encode,Facts,Changed) :-
    selectchk(schema_operation(Encode,'Packet',Shape,true),Facts,
              schema_operation(Encode,'Packet',Shape,false),Changed).

delayed_vector_call_facts(Facts) :-
    module_facts("fn fixed(values: Vec<Int>, tag: Bool) -> Vec<Int>\n values\nend\nfn keeping<T>(values: Vec<T>, tag: Bool) -> Vec<T>\n values\nend\nfn fixed_use() -> ()\n let values = []\n fixed(values, true)\n ()\nend\nfn explicit_use() -> ()\n let values = []\n let kept = keeping<String>(values, false)\n ()\nend\nfn refused_use() -> ()\n let values = []\n keeping<Int>(values, 1)\n let completed: Vec<String> = values\n ()\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_empty_vector_at_checked_call) :-
    delayed_vector_call_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 1")),
    memberchk(signature(F,refused_use,[],unit,[],true),Facts),
    memberchk(completed_local(F,_,adt(builtin,'Vec',[string])),Facts).

test(corrupt_delayed_vector_at_explicit_call,
    [throws(error(invalid_certificate(test,_,delayed_vector_context(_,_,adt(builtin,'Vec',[string]))),_))]) :-
    delayed_vector_call_facts(Facts),
    memberchk(signature(F,explicit_use,[],unit,[],false),Facts),
    selectchk(completed_local(F,Key,adt(builtin,'Vec',[string])),Facts,
              completed_local(F,Key,adt(builtin,'Vec',[int])),Changed),
    certificate(Changed,_).

delayed_vector_branch_facts(Facts) :-
    module_facts("fn tail(flag: Bool) -> Vec<Int>\n let values = []\n if flag\n  values\n else\n  [1]\n end\nend\nfn annotated(flag: Bool) -> ()\n let values = []\n let fixed: Vec<String> = if flag\n  [\"tag\"]\n else\n  values\n end\n let later = values\n ()\nend\nfn incompatible(flag: Bool) -> Vec<Int>\n let values = []\n if flag\n  values\n else\n  [false]\n end\nend\nfn discarded(flag: Bool) -> ()\n let values = []\n if flag\n  values\n else\n  [1]\n end\n let fixed: Vec<Int> = values\n ()\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_empty_vector_at_branch_tail) :-
    delayed_vector_branch_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 2")),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 7")),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 1")),
    memberchk(signature(_,incompatible,_,_,[],true),Facts).

test(corrupt_completed_vector_after_branch,
    [forall(member(Occurrence,[first,later])),
     throws(error(invalid_certificate(test,_,_),_))]) :-
    delayed_vector_branch_facts(Facts),
    memberchk(signature(F,annotated,_,unit,[],false),Facts),
    memberchk(root(F,let(binding(Key,values),none),_),Facts),
    ( Occurrence == later -> memberchk(root(F,let(binding(_,later),none),N),Facts) ; Hint = T ),
    T = adt(builtin,'Vec',[string]), Wrong = adt(builtin,'Vec',[int]),
    selectchk(node(F,N,local(Key,values),[],Hint,T,[]),Facts,
              node(F,N,local(Key,values),[],Hint,Wrong,[]),Changed),
    certificate(Changed,_).

test(corrupt_delayed_vector_conditional_context,
    [throws(error(invalid_certificate(test,_,delayed_vector_branch_context(adt(builtin,'Vec',[int]))),_))]) :-
    delayed_vector_branch_facts(Facts),
    memberchk(signature(F,tail,_,T,[],false),Facts),
    selectchk(node(F,N,if,Ids,T,T,[]),Facts,node(F,N,if,Ids,none,T,[]),Changed),
    certificate(Changed,_).

delayed_vector_match_facts(Facts) :-
    module_facts("fn tail(flag: Option<Bool>) -> Vec<Option<Int>>\n let values = []\n match flag\n  Some(_) => values\n  None => [Some(1)]\n end\nend\nfn early_read(flag: Option<Bool>) -> ()\n let values = []\n match flag\n  Some(_) => values\n  None => [Some(1)]\n end\n let fixed: Vec<Option<Int>> = values\n ()\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_empty_vector_at_match_arm) :-
    delayed_vector_match_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 1")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 1")),
    assertion(sub_string(Summary,_,_,_,"missing local: 1")).

test(corrupt_delayed_vector_match_arm,
    [throws(error(invalid_certificate(test,_,delayed_vector_context(_,_,adt(builtin,'Vec',[adt(builtin,'Option',[int])]))),_))]) :-
    delayed_vector_match_facts(Facts),
    memberchk(signature(F,tail,_,T,[],false),Facts),
    memberchk(node(F,_,match,[_,Arm,_],T,T,[]),Facts),
    % This refinement still assigns to the arm context, but is not the
    % completed type of the empty initializer.
    Narrow = adt(builtin,'Vec',[singleton(adt(builtin,'Option',[int]),'Some')]),
    selectchk(node(F,Arm,local(Key,values),[],T,T,[]),Facts,
              node(F,Arm,local(Key,values),[],T,Narrow,[]),Changed),
    certificate(Changed,_).

delayed_vector_nested_facts(Facts) :-
    module_facts("fn tail(state: Option<Bool>, flag: Bool) -> Vec<Int>\n let values = []\n match state\n  Some(_) => if flag\n   values\n  else\n   [1]\n  end\n  None => [2]\n end\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_empty_vector_through_conditional_results) :-
    delayed_vector_nested_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual if: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual match: 1")).

test(corrupt_delayed_vector_conditional_path,
    [forall(member(Kind,[if,match])),
     throws(error(invalid_certificate(test,_,delayed_vector_branch_context(adt(builtin,'Vec',[int]))),_))]) :-
    delayed_vector_nested_facts(Facts),
    memberchk(signature(F,tail,_,T,[],false),Facts),
    selectchk(node(F,N,Kind,Ids,T,T,[]),Facts,node(F,N,Kind,Ids,none,T,[]),Changed),
    certificate(Changed,_).

delayed_vector_argument_facts(Facts) :-
    module_facts("fn take(values: Vec<Int>) -> Int\n 1\nend\nfn tail(flag: Bool) -> Int\n let values = []\n take(if flag\n  values\n else\n  [1]\n end)\nend\nfn annotated() -> ()\n let values = []\n let n: Int = take(values)\n ()\nend\nfn wrong_result() -> String\n let values = []\n take(values)\nend\nfn rejected_argument() -> Int\n let values = []\n take([values])\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(delayed_vector_in_written_argument_context) :-
    delayed_vector_argument_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 2")),
    memberchk(signature(_,wrong_result,_,string,[],true),Facts),
    memberchk(signature(_,rejected_argument,_,int,[],true),Facts).

delayed_vector_ordinary_alias_facts(Facts) :-
    module_facts("fn accept<T>(items: Vec<Int>, flag: Bool, value: T) -> T\n value\nend\npub fn published = accept\nfn local_alias() -> ()\n let pick = accept\n let items = []\n let selected = pick(items, true, \"yes\")\n ()\nend\nfn public_alias() -> String\n let items = []\n published(items, false, \"yes\")\nend\nfn refused_argument() -> ()\n let pick = accept\n let items = []\n pick(items, 7, \"no\")\n let later: Vec<String> = items\n ()\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(delayed_vector_from_fixed_ordinary_alias_parameter) :-
    delayed_vector_ordinary_alias_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"delayed_context vec: 2")),
    assertion(sub_string(Summary,_,_,_,"missing vec: 1")),
    memberchk(signature(F,refused_argument,_,unit,[],true),Facts),
    memberchk(completed_local(F,_,adt(builtin,'Vec',[string])),Facts).

test(corrupt_delayed_vector_from_fixed_ordinary_alias_parameter,
    [throws(error(invalid_certificate(test,_,delayed_vector_context(_,_,adt(builtin,'Vec',[int]))),_))]) :-
    delayed_vector_ordinary_alias_facts(Facts),
    memberchk(signature(F,local_alias,_,unit,[],false),Facts),
    selectchk(completed_local(F,K,adt(builtin,'Vec',[int])),Facts,
              completed_local(F,K,adt(builtin,'Vec',[string])),Changed),
    certificate(Changed,_).

test(corrupt_delayed_vector_call_result_context,
    [throws(error(invalid_certificate(test,_,delayed_vector_call_result(int,string)),_))]) :-
    delayed_vector_argument_facts(Facts),
    selectchk(signature(F,tail,Ps,int,[],false),Facts,signature(F,tail,Ps,string,[],false),ChangedResult),
    selectchk(node(F,N,call,Ids,int,int,[]),ChangedResult,
              node(F,N,call,Ids,string,int,[]),Changed),
    certificate(Changed,_).

test(corrupt_delayed_vector_conditional_argument,
    [throws(error(invalid_certificate(test,_,branches(_,adt(builtin,'Vec',[int]),[])),_))]) :-
    delayed_vector_argument_facts(Facts),
    memberchk(signature(F,tail,_,int,[],false),Facts),
    T = adt(builtin,'Vec',[int]),
    memberchk(node(F,_,if,[_,Then,_],T,T,[]),Facts),
    selectchk(node(F,Then,branch,Ids,T,T,[]),Facts,node(F,Then,branch,Ids,none,T,[]),Changed),
    certificate(Changed,_).

test(corrupt_vector, [forall(member(case(E,A,Element,Child),[
    case(int,int,none,int), case(int,bool,int,int), case(int,int,int,bool)])),
    throws(error(invalid_certificate(test,2,_),_))]) :-
    certificate([signature(1,f,[],unit,[],false),
        node(1,2,vec,[3],adt(builtin,'Vec',[E]),adt(builtin,'Vec',[A]),[]),
        node(1,3,name([n]),[],Element,Child,[])],_).

test(dictionary_from_source) :-
    module_facts("fn ok() -> Dict<String, Int>\n {\"key\": 1}\nend\nfn bad() -> Dict<String, Int>\n {\"key\": false}\nend\nfn inferred() -> Int\n let xs = {\"key\": 1}\n 1\nend\nfn empty() -> Dict<String, Int>\n {}\nend\nfn mixed() -> Bool\n let xs = {\"k\": 0, \"v\": false}\n 0\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual dict: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual record: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized dict: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_collection dict: 2")).

nominal_collections(Facts) :-
    module_facts("fn items() -> Vec<Option<Int>>\n  [Some(1), None]\nend\nfn mapping() -> Dict<Option<Int>, Option<String>>\n  {Some(1): None, None: Some(\"x\")}\nend\nfn yes() -> Int\n  1\nend\nfn no() -> Int\n  false\nend\n",Facts).

test(nominal_collections) :-
    nominal_collections(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual vec: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual dict: 1")).

test(corrupt_nominal_column,[forall(member(Kind-Position,[vec-2,dict-3,dict-4])),
     throws(error(invalid_certificate(test,_,children(_,_,_)),_))]) :-
    nominal_collections(Facts), memberchk(node(F,_,Kind,Ids,_,_,_),Facts),
    nth1(Position,Ids,I),
    selectchk(node(F,I,K,C,_,A,[]),Facts,node(F,I,K,C,none,A,[]),Changed),
    certificate(Changed,_).

test(narrowed_vector_result,[throws(error(invalid_certificate(test,_,result(_,_,_)),_))]) :-
    nominal_collections(Facts), T = adt(builtin,'Vec',[B]),
    selectchk(node(F,I,vec,Ids,T,T,[]),Facts,
              node(F,I,vec,Ids,T,adt(builtin,'Vec',[singleton(B,'Some')]),[]),Changed),
    certificate(Changed,_).

test(corrupt_dictionary, [forall(member(case(Ids,K,V),[
    case([3],string,int),case([4,3],string,int),case([3,4],int,string)])),
    throws(error(invalid_certificate(test,2,_),_))]) :-
    T = adt(builtin,'Dict',[string,int]),
    certificate([signature(1,f,[],unit,[],false),
        node(1,2,dict,Ids,T,adt(builtin,'Dict',[K,V]),[]),
        node(1,3,string,[],string,string,[]),node(1,4,int,[],int,int,[])],_).

test(conditional_from_source) :-
    module_facts("fn ok(flag: Bool) -> Int\n if flag\n   1\n else\n   2\n end\nend\nfn bad(flag: Bool) -> Int\n if flag\n   1\n else\n   false\n end\nend\nfn missing(flag: Bool) -> ()\n if flag\n   ()\n end\nend\nfn fail() -> Int\n if 1\n   2\n else\n   3\n end\nend\nfn good_root() -> Int\n  0\nend\nfn bad_root() -> Bool\n  0\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual if: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible_conditional if: 2")).

test(corrupt_conditional, [forall(member(case(C,B,T),[
    case(int,int,int),case(bool,none,int),case(bool,int,bool)])),
    throws(error(invalid_certificate(test,2,_),_))]) :-
    certificate([signature(1,f,[],unit,[],false),node(1,2,if,[3,4,5,6,7],int,T,[]),
        node(1,3,bool,[],bool,bool,[]),node(1,4,branch,[],int,int,[]),
        node(1,5,name([g]),[],C,bool,[]),node(1,6,branch,[],B,int,[]),
        node(1,7,branch,[],int,int,[])],_).

test(propagation_from_source) :-
    module_facts("fn run(r: Result<Int, String>) -> Result<Int, String>\n  let n: Int = r?\n  Ok(n)\nend\nfn wrong(r: Result<Int, Bool>) -> Result<Int, String>\n  let n: Int = r?\n  Ok(n)\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized try: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_propagation try: 1")).

literal_propagation_facts(Facts) :-
    module_facts("fn refused() -> Result<Int, String>\n let value = 1?\n Ok(0)\nend\nfn accepted(x: Result<Int, String>) -> Result<Int, String>\n let value = x?\n Ok(value)\nend\nfn hinted() -> Result<Int, String>\n let value: Int = 1?\n Ok(0)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(non_result_literal_propagation) :-
    literal_propagation_facts(Facts), certificate(Facts,Summary),
    forall(member(Row,["incompatible_propagation try: 1", "synthesized try: 1",
                      "unsupported try: 1"]),assertion(sub_string(Summary,_,_,_,Row))).

test(corrupt_non_result_literal_propagation,
    [forall(member(Failed-Actual,[true-int,false-none])),
     throws(error(invalid_certificate(test,_,non_result_literal(int,_,_)),_))]) :-
    literal_propagation_facts(Facts),
    selectchk(signature(F,refused,[],R,[],true),Facts,signature(F,refused,[],R,[],Failed),WithBody),
    selectchk(node(F,N,try,C,none,none,[]),WithBody,node(F,N,try,C,none,Actual,[]),Changed),
    certificate(Changed,_).

contextual_propagation_facts(Facts,F,N,Cs,Base,Success) :-
    module_facts("type State\n Ready\n Closed\nend\nfn input() -> Result<State::Ready, String>\n Ok(Ready)\nend\nfn sample() -> Result<State, String>\n Ok(input()?)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    Base = adt(resolved('State'),'State',[]), Success = singleton(Base,'Ready'),
    memberchk(node(F,N,try,Cs,Base,Success,[]),Facts).

test(contextual_propagation_preserves_payload) :-
    contextual_propagation_facts(Facts,_,_,_,_,_), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized try: 1")).

test(corrupt_contextual_propagation,
    [throws(error(invalid_certificate(test,_,payload(_,_)),_))]) :-
    contextual_propagation_facts(Facts,F,N,Cs,Base,Success),
    selectchk(node(F,N,try,Cs,Base,Success,[]),Facts,node(F,N,try,Cs,Base,Base,[]),Changed),
    certificate(Changed,_).

deferred_program(Cleanup,Facts) :-
    atomics_to_string(["fn f(x: Result<(), String>) -> Result<(), String>\n  defer ",Cleanup,
        "\n  x?\n  Ok(())\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n"],Source),
    module_facts(Source,Facts).

test(deferred_propagation,[forall(member(Cleanup,["x?","begin\n    x?\n  end"]))]) :-
    deferred_program(Cleanup,Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"forbidden_propagation try: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized try: 1")).

test(accepted_cleanup_propagation,[forall(member(Actual,[unit,none])),
     throws(error(invalid_certificate(test,_,deferred_propagation),_))]) :-
    deferred_program("begin\n    x?\n  end",Facts),
    selectchk(signature(F,f,Ps,T,Row,true),Facts,signature(F,f,Ps,T,Row,false),Ok),
    selectchk(node(F,N,try,C,E,unit,[]),Ok,node(F,N,try,C,E,Actual,[]),Changed),
    certificate(Changed,_).

structural_errors(Facts) :-
    module_facts("fn wide(x: Result<Int, {a: Int, b: Bool}>) -> Result<Int, {a: Int}>\n  Ok(x?)\nend\nfn narrow(x: Result<Int, {a: Int}>) -> Result<Int, {a: Int, b: Bool}>\n  Ok(x?)\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(structural_error_assignment) :-
    structural_errors(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized try: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_propagation try: 1")).

nominal_errors(Facts) :-
    module_facts("type Failure<T>\n  Failed(T)\nend\nfn wide(x: Result<Int, Failure<{a: Int, b: Bool}>>) -> Result<Int, Failure<{a: Int}>>\n  Ok(x?)\nend\nfn narrow(x: Result<Int, Failure<{a: Int}>>) -> Result<Int, Failure<{a: Int, b: Bool}>>\n  Ok(x?)\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(nominal_error_assignment) :-
    nominal_errors(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized try: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_propagation try: 1")).

test(corrupt_nominal_error,
     [throws(error(invalid_certificate(test,_,propagation_error(_,_)),_))]) :-
    nominal_errors(Facts),
    selectchk(signature(F,narrow,Ps,T,Row,true),Facts,signature(F,narrow,Ps,T,Row,false),Changed),
    certificate(Changed,_).

test(accepted_missing_error_field,
     [throws(error(invalid_certificate(test,_,propagation_error(record([a-int]),record([a-int,b-bool]))),_))]) :-
    structural_errors(Facts),
    selectchk(signature(F,narrow,Ps,T,Row,true),Facts,signature(F,narrow,Ps,T,Row,false),Changed),
    certificate(Changed,_).

test(corrupt_try, [forall(member(case(Hint,Actual,Error,Problem),[
    case(bool,int,string,operand_context(_,_,_)),case(int,string,string,payload(int,string)),
    case(int,int,bool,propagation_error(bool,string))])),
    throws(error(invalid_certificate(test,2,Problem),_))]) :-
    certificate([signature(1,f,[],adt(builtin,'Result',[unit,string]),[],false),
        node(1,2,try,[3],int,Actual,[]),
        node(1,3,name([x]),[],adt(builtin,'Result',[Hint,string]),adt(builtin,'Result',[int,Error]),[])],_).

test(reads_from_committed_match_declarations) :-
    committed_match_facts(Facts,_,_,_), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 5")),
    assertion(sub_string(Summary,_,_,_,"compatible local: 1")),
    assertion(sub_string(Summary,_,_,_,"1 without a declaration")).

test(corrupt_committed_match_read,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,first),string)),_))]) :-
    committed_match_facts(Facts,F,Key,_),
    selectchk(node(F,N,local(Key,first),[],Hint,int,[]),Facts,
              node(F,N,local(Key,first),[],Hint,string,[]),Changed),
    certificate(Changed,_).

pattern_root_facts(Facts) :-
    module_facts("fn nested(value: Option<Option<Int>>) -> Int\n match value\n Some(payload) => begin\n  let kept = payload\n  match payload\n   Some(item) => begin\n    let narrower = payload\n    item\n   end\n   None => 0\n  end\n end\n None => 0\n end\nend\nfn alias(value: Option<Int>) -> Int\n match value\n whole => match whole\n  Some(item) => begin\n   let narrowed = value\n   item\n  end\n  None => 0\n end\n end\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n", Facts).

test(pattern_binder_roots) :-
    pattern_root_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 7")),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 2")).

test(corrupt_pattern_binder_read,
    [forall(member(Which,[before,nested])),
    throws(error(invalid_certificate(test,_,synthesis(local(_,payload),_)),_))]) :-
    pattern_root_facts(Facts), Base = adt(builtin,'Option',[int]),
    ( Which == before -> From = Base, To = singleton(Base,'Some')
    ; From = singleton(Base,'Some'), To = Base ),
    selectchk(node(F,N,local(Key,payload),[],Hint,From,[]),Facts,
              node(F,N,local(Key,payload),[],Hint,To,[]),Corrupt),
    certificate(Corrupt,_).

test(nested_bindings_from_source) :-
    module_facts("fn inspect(x: Option<{a: Int}>) -> Int\n  match x\n    Some({a: y}) => y\n    None => 0\n  end\nend\nfn select(x: {a: Int}) -> Int\n  let {a: v} = x\n  v\nend\nfn scoped(x: Option<Int>) -> Int\n  match x\n    Some(n) => begin\n      let m = n\n      m\n    end\n    None => 1\n  end\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"0 without a declaration")),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 6")),
    assertion(sub_string(Summary,_,_,_,"compatible local: 1")).

source_patterns(Order,Facts) :-
    Chain = "type Chain<A, B>\n  More(x: B, y: Option<{n: A}>, tail: Chain<A, B>)\n  Empty\nend\n",
    Other = "type Other\n  OtherCase\nend\n",
    Bodies = "fn inspect(x: Chain<Int, String>) -> Int\n  match x\n    Chain::More(_, Some({n: v}), _) => begin\n      v\n      1\n    end\n    _ => 0\n  end\nend\nfn item(x: Chain<Int, String>) -> String\n  let More(_, _, More(v, _, _)) = x\n  v\nend\nfn ok() -> Int\n  0\nend\nfn bad() -> Int\n  false\nend\n",
    ( Order == first -> Parts = [Chain,Other,Bodies] ; Parts = [Other,Chain,Bodies] ),
    atomics_to_string(Parts,Source), module_facts(Source,Facts).

test(local_payload_paths, [forall(member(Order,[first,last]))]) :-
    source_patterns(Order,Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"0 without a declaration")),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 3")),
    assertion(sub_string(Summary,_,_,_,"compatible local: 1")).

test(corrupt_source_pattern_read, [forall(member(Old-New,[int-string,string-int])),
     throws(error(invalid_certificate(test,_,synthesis(local(_,v),New)),_))]) :-
    source_patterns(first,Facts),
    selectchk(node(F,I,local(K,v),[],E,Old,[]),Facts,node(F,I,local(K,v),[],E,New,[]),Changed),
    certificate(Changed,_).

test(unresolved_source_pattern) :-
    source_patterns(first,Facts), selectchk(source_adt('Chain',_,_),Facts,Missing),
    certificate(Missing,A), assertion(sub_string(A,_,_,_,"1 without a declaration")),
    exclude(match_binding_fact,Missing,Uncommitted),
    certificate(Uncommitted,C), assertion(sub_string(C,_,_,_,"2 without a declaration")),
    selectchk(decompose(I,false,variant(N,[_|Args])),Facts,decompose(I,false,variant(N,Args)),Short),
    certificate(Short,B), assertion(sub_string(B,_,_,_,"1 without a declaration")).

match_binding_fact(match_binding(_,_,_)).

test(corrupt_pattern_read, [forall(member(Pattern-Type,[
        variant(['Err'],[binding(k,x)])-int,
        variant(['Result','Ok'],[binding(k,x)])-string])),
        throws(error(invalid_certificate(test,4,synthesis(local(k,x),Type)),_))]) :-
    B = adt(builtin,'Result',[int,string]),
    certificate([signature(1,f,[param(p,x,false,B)],Type,[],false),
        node(1,2,match,[3,4],Type,Type,[]),arm(2,4,Pattern),
        node(1,3,local(p,x),[],none,B,[]),node(1,4,local(k,x),[],Type,Type,[])],_).

test(match_from_source) :-
    module_facts("fn result(flag: Bool) -> Int\n  match flag\n    true => 1\n    false => 2\n  end\nend\nfn wrong(flag: Bool) -> Int\n  match flag\n    true => 1\n    false => false\n  end\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual match: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_conditional match: 1")).

contextual_arms(Facts) :-
    module_facts("fn pick(b: Bool) -> Option<Int>\n  if b\n    Some(1)\n  else\n    None\n  end\nend\nfn same(b: Bool) -> Option<Int>\n  match b\n    true => Some(1)\n    false => Some(2)\n  end\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(contextual_arms) :-
    contextual_arms(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual if: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual match: 1")).

scoped_contextual_arms(Facts) :-
    module_facts("type Box<T>\n  Boxed(T)\nend\nfn choose_if(flag: Bool, wide: Box<{x: Int, tag: Bool}>, narrow: Box<{x: Int}>) -> Box<{x: Int}>\n  if flag\n    wide\n  else\n    narrow\n  end\nend\nfn choose_match(flag: Bool, wide: Box<{x: Int, tag: Bool}>, narrow: Box<{x: Int}>) -> Box<{x: Int}>\n  match flag\n    true => narrow\n    false => wide\n  end\nend\nfn reject(flag: Bool, narrow: Box<{x: Int}>, wide: Box<{x: Int, tag: Bool}>) -> Box<{x: Int, tag: Bool}>\n  if flag\n    narrow\n  else\n    wide\n  end\nend\nfn anchor() -> Int\n  0\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(scoped_contextual_arms) :-
    scoped_contextual_arms(Facts), certificate(Facts,Summary),
    forall(member(Row,["contextual if: 1","contextual match: 1","unsupported if: 1"]),
        assertion(sub_string(Summary,_,_,_,Row))).

test(corrupt_scoped_contextual_arm,
     [forall(member(Kind,[if,match])),
      throws(error(invalid_certificate(test,_,result(_,_,_)),_))]) :-
    scoped_contextual_arms(Facts),
    memberchk(node(F,_,Kind,[_,First,Last],Narrow,Narrow,[]),Facts),
    ( Kind == if -> Arm = First ; Arm = Last ),
    Wide = adt(resolved('Box'),'Box',[record([x-int,tag-bool])]),
    Incompatible = adt(resolved('Box'),'Box',[record([x-bool,tag-bool])]),
    selectchk(node(F,Arm,K,Ids,Narrow,Wide,E),Facts,
              node(F,Arm,K,Ids,Narrow,Incompatible,E),Changed),
    certificate(Changed,_).

test(narrowed_contextual_result, [forall(member(Kind,[if,match])),
     throws(error(invalid_certificate(test,_,result(_,_,_)),_))]) :-
    contextual_arms(Facts),
    selectchk(node(F,I,Kind,Ids,T,T,[]),Facts,node(F,I,Kind,Ids,T,singleton(T,'Some'),[]),Changed),
    certificate(Changed,_).

test(duplicate_arm_still_requires_context, [throws(error(invalid_certificate(test,_,arms(_,_,_)),_))]) :-
    contextual_arms(Facts), memberchk(node(F,_,match,[_,_,Last],T,_,_),Facts),
    selectchk(node(F,Last,K,Ids,T,A,[]),Facts,node(F,Last,K,Ids,none,A,[]),Changed),
    certificate(Changed,_).

test(corrupt_match, [forall(member(case(Hint,Actual,Result),[
    case(bool,int,int), case(int,bool,int), case(int,int,bool)])),
    throws(error(invalid_certificate(test,2,_),_))]) :-
    certificate([signature(1,f,[],int,[],false),
        node(1,2,match,[3,4,5],int,Result,[]),node(1,3,bool,[],none,bool,[]),
        node(1,4,int,[],int,int,[]),node(1,5,name([x]),[],Hint,Actual,[])],_).

source_constructors(Facts) :-
    module_facts("type Box<A>\n  Pack(x: A)\nend\ntype Chain<A, B>\n  More(x: B, y: Option<{n: A}>, tail: Chain<A, B>)\n  Empty\nend\nfn item() -> Chain<Int, String>\n  More(\"ok\", Some({n: 0}), Chain::Empty)\nend\nfn none() -> Chain<Int, String>\n  Empty\nend\nfn bad() -> Chain<Int, String>\n  Chain::More(0, None, Empty)\nend\nfn wrapped() -> Box<Int>\n  Pack(1)\nend\nfn ok() -> Int\n  1\nend\nfn wrong() -> Int\n  false\nend\n",Facts).

test(schema_signature_comparison) :-
    schema_operation_facts(Facts), certificate(Facts,Summary),
    forall(member(S,["admitted decode: 1", "admitted encode: 2", "admitted validate: 1",
                     "refused decode: 1", "refused encode: 1", "refused validate: 1", "unsupported decode: 1"]),
        assertion(sub_string(Summary,_,_,_,S))).

schema_decoder_facts(Facts) :-
    module_facts("schema Wire\n\tformat binary\n\ttag: UInt8\nend\n\nschema Plain\n\ttag: Int\nend\n\nfn binary_ok(view: ByteView) -> Result<{ tag: Int }, String>\n\tbyte_decode_wire(view)\nend\n\nfn binary_bad(input: Int) -> Result<{ tag: Int }, String>\n\tbyte_decode_wire(input)\nend\n\nfn neutral_ok(input: { tag: Int }) -> Result<{ tag: Int }, String>\n\tbyte_decode_plain(input)\nend\n\nfn neutral_bad(input: { tag: Bool }) -> Result<{ tag: Int }, String>\n\tbyte_decode_plain(input)\nend\n\nfn byte_decode_source(input: Int) -> Int\n\tinput\nend\n\nfn source() -> Int\n\tbyte_decode_source(7)\nend\n\nfn wrong() -> Int\n\tfalse\nend\n",Facts).

test(selected_schema_decoder_calls) :-
    schema_decoder_facts(Facts), certificate(Facts,Summary),
    findall(Identity-Format,member(schema_callable(_,Identity,decode,Format,record([tag-int])),Facts),Shapes),
    assertion(Shapes == ['Wire'-binary,'Wire'-binary,'Plain'-neutral,'Plain'-neutral]),
    assertion(sub_string(Summary,_,_,_,"admitted call: 3")),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")),
    assertion(sub_string(Summary,_,_,_,"target name: 5")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported call:")).

test(corrupt_selected_schema_decoder,
     [forall(member(Change,[shape,refusal,result])),throws(error(invalid_certificate(test,_,_),_))]) :-
    schema_decoder_facts(Facts), memberchk(schema_callable(N,'Wire',decode,binary,record([tag-int])),Facts),
    ( Change == shape -> Old = schema_callable(N,'Wire',decode,binary,record([tag-int])),
      New = schema_callable(N,'Wire',decode,binary,record([tag-bool]))
    ; Change == refusal -> memberchk(decision(N,H,none,true,true,A),Facts),
      Old = decision(N,H,none,true,true,A), New = decision(N,H,none,true,false,A)
    ; memberchk(node(F,N,call,Children,E,Actual,[]),Facts),
      Old = node(F,N,call,Children,E,Actual,[]), New = node(F,N,call,Children,E,int,[]) ),
    selectchk(Old,Facts,New,Changed), certificate(Changed,_).

schema_step_facts(Facts) :-
    module_facts("schema Wire\n\tformat binary\n\ttag: UInt8\nend\n\nfn good(view: ByteView, base: ByteOffset) -> DecodeStep<{ tag: Int }>\n\tbyte_decode_step_wire(view, base)\nend\n\nfn wrong_view(input: Int, base: ByteOffset) -> DecodeStep<{ tag: Int }>\n\tbyte_decode_step_wire(input, base)\nend\n\nfn wrong_base(view: ByteView, input: Int) -> DecodeStep<{ tag: Int }>\n\tbyte_decode_step_wire(view, input)\nend\n\nfn byte_decode_step_source(input: Int) -> Int\n\tinput\nend\n\nfn ordinary() -> Int\n\tbyte_decode_step_source(7)\nend\n\nfn bad_root() -> Int\n\tfalse\nend\n",Facts).

test(selected_schema_step_calls) :-
    schema_step_facts(Facts), certificate(Facts,Summary),
    findall(Name-Admission,
        ( member(schema_callable(N,'Wire',step,binary,record([tag-int])),Facts),
          memberchk(decision(N,byte_decode_step_wire,none,true,Admission,_),Facts),
          memberchk(node(F,N,call,_,_,_,[]),Facts), memberchk(signature(F,Name,_,_,_,_),Facts) ),Cases),
    assertion(Cases == [good-true,wrong_view-false,wrong_base-false]),
    assertion(sub_string(Summary,_,_,_,"admitted call: 2")),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")),
    assertion(sub_string(Summary,_,_,_,"target name: 4")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported call:")).

test(corrupt_selected_schema_step,
     [forall(member(Change,[shape,offset_hint,decision,retained_row])),
      throws(error(invalid_certificate(test,_,_),_))]) :-
    schema_step_facts(Facts), memberchk(schema_callable(N,'Wire',step,binary,record([tag-int])),Facts),
    memberchk(node(F,N,call,[C,View,Base],Hint,Actual,[]),Facts),
    ( Change == shape -> Old = schema_callable(N,'Wire',step,binary,record([tag-int])),
      New = schema_callable(N,'Wire',step,binary,record([tag-bool]))
    ; Change == offset_hint -> memberchk(node(F,Base,K,[],Offset,Offset,[]),Facts),
      Old = node(F,Base,K,[],Offset,Offset,[]), New = node(F,Base,K,[],int,Offset,[])
    ; Change == decision -> memberchk(decision(N,H,none,true,true,A),Facts),
      Old = decision(N,H,none,true,true,A), New = decision(N,H,none,true,false,A)
    ; Old = node(F,N,call,[C,View,Base],Hint,Actual,[]),
      New = node(F,N,call,[C,View,Base],Hint,Actual,[stdio]) ),
    selectchk(Old,Facts,New,Changed), certificate(Changed,_).

schema_validator_facts(Facts) :-
    module_facts("type State\n\tReady\n\tClosed\nend\n\nschema Packet\n\tstate: State::Ready\nend\n\nfn good(input: { state: State }, base: ByteOffset) -> Result<{ state: State::Ready }, DecodeError>\n\tvalidate_runtime_packet(input, base)\nend\n\nfn wrong_input(input: { state: Int }, base: ByteOffset) -> Result<{ state: State::Ready }, DecodeError>\n\tvalidate_runtime_packet(input, base)\nend\n\nfn wrong_base(input: { state: State }, base: Int) -> Result<{ state: State::Ready }, DecodeError>\n\tvalidate_runtime_packet(input, base)\nend\n\nfn validate_runtime_source(input: Int) -> Int\n\tinput\nend\n\nfn ordinary() -> Int\n\tvalidate_runtime_source(7)\nend\n\nfn bad_root() -> Int\n\tfalse\nend\n",Facts).

test(selected_schema_validator_calls) :-
    schema_validator_facts(Facts), certificate(Facts,Summary),
    State = adt(resolved('State'),'State',[]),
    Shape = refined_validate(record([state-State]),record([state-singleton(State,'Ready')])),
    findall(Name-Admission,
        ( member(schema_callable(N,'Packet',validate,neutral,Shape),Facts),
          memberchk(decision(N,validate_runtime_packet,none,true,Admission,_),Facts),
          memberchk(node(F,N,call,_,_,_,[]),Facts), memberchk(signature(F,Name,_,_,_,_),Facts) ),Cases),
    assertion(Cases == [good-true,wrong_input-false,wrong_base-false]),
    assertion(sub_string(Summary,_,_,_,"admitted call: 2")),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")),
    assertion(sub_string(Summary,_,_,_,"target name: 4")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported call:")).

test(corrupt_selected_schema_validator,
     [forall(member(Change,[erased_shape,refined_shape,admission,retained_row])),
      throws(error(invalid_certificate(test,_,_),_))]) :-
    schema_validator_facts(Facts),
    memberchk(schema_callable(N,'Packet',validate,neutral,refined_validate(Erased,Refined)),Facts),
    memberchk(node(F,N,call,Children,Hint,Actual,[]),Facts),
    ( Change == erased_shape -> Old = schema_callable(N,'Packet',validate,neutral,refined_validate(Erased,Refined)),
      New = schema_callable(N,'Packet',validate,neutral,refined_validate(Refined,Refined))
    ; Change == refined_shape -> Old = schema_callable(N,'Packet',validate,neutral,refined_validate(Erased,Refined)),
      New = schema_callable(N,'Packet',validate,neutral,refined_validate(Erased,Erased))
    ; Change == admission -> memberchk(decision(N,H,none,true,true,A),Facts),
      Old = decision(N,H,none,true,true,A), New = decision(N,H,none,true,false,A)
    ; Old = node(F,N,call,Children,Hint,Actual,[]), New = node(F,N,call,Children,Hint,Actual,[stdio]) ),
    selectchk(Old,Facts,New,Changed), certificate(Changed,_).

schema_encoder_facts(Facts) :-
    module_facts("schema Wire\n\tformat binary\n\ttag: uint8\nend\n\nschema Plain\n\ttag: Int\nend\n\nfn binary_ok(input: { tag: Int }) -> Result<ByteChunk, EncodeError>\n\tbyte_encode_wire(input)\nend\n\nfn binary_bad(input: Int) -> Result<ByteChunk, EncodeError>\n\tbyte_encode_wire(input)\nend\n\nfn neutral_ok(input: { tag: Int }) -> Result<{ tag: Int }, String>\n\tbyte_encode_plain(input)\nend\n\nfn neutral_bad(input: { tag: Bool }) -> Result<{ tag: Int }, String>\n\tbyte_encode_plain(input)\nend\n\nfn byte_encode_source(input: Int) -> Int\n\tinput\nend\n\nfn source() -> Int\n\tbyte_encode_source(7)\nend\n\nfn wrong() -> Int\n\tfalse\nend\n",Facts).

test(selected_schema_encoder_calls) :-
    schema_encoder_facts(Facts), certificate(Facts,Summary),
    findall(Identity-Format,member(schema_callable(_,Identity,encode,Format,record([tag-int])),Facts),Shapes),
    assertion(Shapes == ['Wire'-binary,'Wire'-binary,'Plain'-neutral,'Plain'-neutral]),
    assertion(sub_string(Summary,_,_,_,"admitted call: 3")),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")),
    assertion(sub_string(Summary,_,_,_,"target name: 5")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported call:")).

test(corrupt_selected_schema_encoder,
     [forall(member(Change,[shape,effects,result])),throws(error(invalid_certificate(test,_,_),_))]) :-
    schema_encoder_facts(Facts), memberchk(schema_callable(N,'Wire',encode,binary,record([tag-int])),Facts),
    memberchk(node(F,N,call,Children,E,Actual,[]),Facts),
    ( Change == shape -> Old = schema_callable(N,'Wire',encode,binary,record([tag-int])),
      New = schema_callable(N,'Wire',encode,binary,record([tag-bool]))
    ; Old = node(F,N,call,Children,E,Actual,[]),
      ( Change == effects -> New = node(F,N,call,Children,E,Actual,[time])
      ; New = node(F,N,call,Children,E,int,[]) ) ),
    selectchk(Old,Facts,New,Changed), certificate(Changed,_).

qualified_pattern_facts(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/qualified-patterns',['app.veln'],[Facts]).

test(qualified_pattern_binds_selected_payload) :-
    qualified_pattern_facts(Facts),
    findall(Steps-Owner,member(selected_pattern(_,_,Steps,Owner,'Pack'),Facts),Selections),
    assertion(Selections == [[]-'library::Payload',[]-'app::Payload',
                             [payload(0),field(item)]-'library::Payload']),
    forall(member(Name,[nested_wrong_owner,nested_wrong_arity,nested_rejected]),
           assertion(memberchk(signature(_,Name,_,string,[],true),Facts))),
    % Compare the derivation with no retained binding types as inputs.
    exclude(is_match_binding,Facts,WithoutBindings),
    certificate(WithoutBindings,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 11")),
    assertion(sub_string(Summary,_,_,_,"no_declaration local: 2")).

is_match_binding(match_binding(_,_,_)).

test(corrupt_qualified_pattern_payload_read,
     [forall(member(Name,[saved,nested_read])),
      throws(error(invalid_certificate(test,_,synthesis(local(_,Name),int)),_))]) :-
    qualified_pattern_facts(Facts), exclude(is_match_binding,Facts,WithoutBindings),
    selectchk(node(F,N,local(Key,Name),[],E,string,[]),WithoutBindings,
              node(F,N,local(Key,Name),[],E,int,[]),Changed),
    certificate(Changed,_).

test(inapplicable_qualified_pattern_selection,
     [forall(member(ChangedPart,[root_owner,nested_owner,nested_field,nested_payload]))]) :-
    qualified_pattern_facts(Facts), exclude(is_match_binding,Facts,WithoutBindings),
    ( ChangedPart == root_owner -> Steps = [], NewSteps = Steps, NewOwner = 'app::Payload'
    ; Steps = [payload(0),field(item)],
      ( ChangedPart == nested_owner -> NewSteps = Steps, NewOwner = 'app::Payload'
      ; NewOwner = 'library::Payload',
        ( ChangedPart == nested_field -> NewSteps = [payload(0),field(other)]
        ; NewSteps = [payload(1),field(item)] ) ) ),
    selectchk(selected_pattern(M,A,Steps,'library::Payload','Pack'),WithoutBindings,
              selected_pattern(M,A,NewSteps,NewOwner,'Pack'),Changed),
    certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"no_declaration local: 3")).

test(corrupt_schema_admission, [throws(error(invalid_certificate(test,_,schema_admission(false,true)),_))]) :-
    schema_operation_facts(Facts),
    selectchk(schema_operation(N,'Wire',B,false),Facts,schema_operation(N,'Wire',B,true),Corrupt),
    certificate(Corrupt,_).

test(corrupt_schema_result, [throws(error(invalid_certificate(test,_,schema_types(_,_,_,_)),_))]) :-
    schema_operation_facts(Facts),
    selectchk(node(F,N,validate,C,E,A,[]),Facts,node(F,N,validate,C,E,int,[]),Corrupt),
    assertion(A \== int), certificate(Corrupt,_).

test(local_constructors) :-
    source_constructors(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 3")),
    assertion(sub_string(Summary,_,_,_,"contextual name: 4")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    selectchk(source_adt('Chain',_,_),Facts,Missing), certificate(Missing,Without),
    assertion(sub_string(Without,_,_,_,"contextual call: 2")),
    assertion(sub_string(Without,_,_,_,"contextual name: 1")).

test(local_constructor_corruption, [forall(member(What-Error,[
        tag-nullary_constructor(_,_,_,_), phantom-nullary_constructor(_,_,_,_),
        effects-nullary_constructor(_,_,_,_), hint-constructor(_,_,_)])),
     throws(error(invalid_certificate(test,_,Error),_))]) :-
    source_constructors(Facts),
    ( What == hint ->
        selectchk(node(F,I,string,[],string,string,[]),Facts,node(F,I,string,[],int,string,[]),Changed)
    ; B = adt(resolved('Chain'),'Chain',[int,string]),
      ( What == tag -> R = singleton(B,'More'), Effects = []
      ; What == phantom -> R = singleton(adt(resolved('Chain'),'Chain',[int,bool]),'Empty'), Effects = []
      ; R = singleton(B,'Empty'), Effects = [fs] ),
      selectchk(node(F,I,name(['Empty']),[],B,singleton(B,'Empty'),[]),Facts,
                node(F,I,name(['Empty']),[],B,R,Effects),Changed) ), certificate(Changed,_).

test(local_constructor_accepts_bad_payload, [throws(error(invalid_certificate(test,_,payloads('More',_,_)),_))]) :-
    source_constructors(Facts),
    selectchk(signature(F,bad,Ps,T,R,true),Facts,signature(F,bad,Ps,T,R,false),Changed),
    certificate(Changed,_).

fixed_constructor_facts(Facts) :-
    module_facts("type Box<T>\n  Boxed(T)\nend\ntype Narrow\n  Small(Box<{ x: Int }>)\nend\ntype Wide\n  Big(Box<{ x: Int, y: Bool }>)\nend\nfn accepted(x: Box<{ x: Int, y: Bool }>) -> Narrow\n  Small(x)\nend\nfn rejected(x: Box<{ x: Int }>) -> Wide\n  Big(x)\nend\nfn ok() -> Int\n  1\nend\nfn wrong() -> Int\n  false\nend\n",Facts).

test(fixed_constructor_source_variance) :-
    fixed_constructor_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    selectchk(source_adt('Box',_,_),Facts,Incomplete), certificate(Incomplete,Without),
    assertion(\+ sub_string(Without,_,_,_,"contextual call:")),
    assertion(\+ sub_string(Without,_,_,_,"incompatible_payload call:")).

test(fixed_constructor_source_variance_corruption,
     [throws(error(invalid_certificate(test,_,payloads('Big',_,_)),_))]) :-
    fixed_constructor_facts(Facts),
    selectchk(signature(F,rejected,Ps,T,R,true),Facts,signature(F,rejected,Ps,T,R,false),Changed),
    certificate(Changed,_).

test(partial_sibling_hint) :-
    module_facts("type Pair<T>\n  Paired(T,T)\nend\nfn sample(first: Option<Pair<Result<Int, String>>::Paired>) -> ()\n  let partial = Ok(1)\n  let values = [first, Some(Paired(partial, partial))]\n  let checked: Result<Int, String> = partial\n  ()\nend\nfn ok() -> Int\n  1\nend\nfn wrong() -> Int\n  false\nend\n",Facts),
    memberchk(node(_,_,call,[_,_,Last],adt(resolved('Pair'),_,_),singleton(_, 'Paired'),_),Facts),
    memberchk(node(_,Last,_,_,none,singleton(_, 'Ok'),_),Facts),
    % The projected Some is checked; the partial generic payloads are not.
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"contextual call: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 2")).

inferred_constructor_facts(Facts) :-
    module_facts("type Pair<A, B>\n  Build(B, A)\nend\nfn sample() -> ()\n  let one = Some(1)\n  let two = Pair::Build(\"text\", 1)\n  ()\nend\nfn bad_root() -> Int\n  false\nend\nfn incompatible() -> Option<Int>\n  Some(\"not an Int\")\nend\n",Facts).

projected_constructor_facts(Facts,Kind,N) :-
    module_facts("type State\n Ready(Int)\n Closed\nend\ntype Middle\n Wrap(Option<State>)\nend\nfn narrow() -> Middle\n let x = Wrap(Some(Ready(1)))\n x\nend\nfn fixed() -> Middle\n Wrap(Some(Ready(2)))\nend\nfn bad() -> Middle\n let x = Wrap(Some(Ready(false)))\n x\nend\nfn ok() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,Kind,_,_,_,_),Facts),
    once((member(node(F,N,call,_,adt(builtin,'Option',[_]),_,_),Facts),
        memberchk(selected_constructor(N,builtin,'Option','Some'),Facts))).

test(projected_constructor_context, [forall(member(K-C,[narrow-true,fixed-none,bad-false]))]) :-
    projected_constructor_facts(Facts,K,N),
    findall(B,member(projected_constructor(N,B),Facts),Modes),
    ( C == none -> assertion(Modes == []) ; assertion(Modes == [C]) ),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"target name:")).

test(contextual_constructor_result_types) :-
    module_facts("type State\n Ready(Int)\n Closed\nend\ntype Wrapper\n Wrap(Option<State>)\n WrapList(List<State>)\nend\nfn sample() -> ()\n let direct: Option<State> = Some(Ready(1))\n let nested = Wrap(Some(Ready(1)))\n let list = WrapList(Cons(Ready(1), Nil))\n ()\nend\nfn inferred()\n [Some(1), Some(2)]\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,sample,_,unit,[],false),Facts),
    State = adt(resolved('State'),'State',[]),
    findall(A,(member(node(F,N,call,_,adt(builtin,'Option',[State]),A,_),Facts),
               memberchk(selected_constructor(N,builtin,'Option','Some'),Facts)),Options),
    Some = singleton(adt(builtin,'Option',[State]),'Some'),
    assertion(Options == [Some,Some]),
    memberchk(selected_constructor(Cons,builtin,'List','Cons'),Facts),
    assertion(memberchk(node(F,Cons,call,_,_,singleton(adt(builtin,'List',[State]),'Cons'),[]),Facts)),
    assertion(memberchk(signature(_,inferred,[],adt(builtin,'Vec',[singleton(adt(builtin,'Option',[int]),'Some')]),[],false),Facts)),
    certificate(Facts,_).

test(cons_complete_list_context) :-
    module_facts("type State\n Ready\n Closed\nend\nfn mixed(xs: List<State>) -> List<State>\n Cons(Ready, xs)\nend\nfn distinct(xs: List<State::Closed>) -> List<State>\n Cons(Ready, xs)\nend\nfn incompatible(xs: List<Int>) -> List<State>\n Cons(Ready, xs)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n", Facts),
    List = adt(builtin,'List',[adt(resolved('State'),'State',[])]),
    forall(member(Name,[mixed,distinct]),
        ( memberchk(signature(F,Name,_,List,[],false),Facts),
          memberchk(node(F,Cons,call,[_,_,Tail],List,singleton(List,'Cons'),[]),Facts),
          memberchk(selected_constructor(Cons,builtin,'List','Cons'),Facts),
          assertion(memberchk(node(F,Tail,local(_,_),[],List,_,[]),Facts)) )),
    % The scalar-vs-nominal tail is outside the certificate's comparison domain.
    % Check its frontend rejection without counting it as a certified call.
    assertion(memberchk(signature(_,incompatible,_,List,[],true),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")).

test(corrupt_projected_some,
    [throws(error(invalid_certificate(test,_,projected_some(_,_,_,_)),_))]) :-
    projected_constructor_facts(Facts,narrow,N),
    B = adt(builtin,'Option',[State]),
    Narrow = singleton(adt(builtin,'Option',[singleton(State,'Ready')]),'Some'),
    selectchk(node(F,N,call,Cs,B,singleton(B,'Some'),[]),Facts,node(F,N,call,Cs,B,Narrow,[]),Changed),
    certificate(Changed,_).

inferred_fixed_constructor_facts(Facts) :-
    module_facts("type Packet\n  Frame(Int)\n  Empty\nend\nfn build() -> ()\n  let good = Packet::Frame(1)\n  let bad = Packet::Frame(false)\n  ()\nend\nfn ok() -> Int\n  1\nend\nfn wrong() -> Int\n  false\nend\n",Facts).

test(inferred_fixed_constructor_payloads) :-
    inferred_fixed_constructor_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 1")).

test(corrupt_inferred_fixed_constructor,
    [throws(error(invalid_certificate(test,_,constructor(_,_,_)),_))]) :-
    inferred_fixed_constructor_facts(Facts), Base = adt(resolved('Packet'),'Packet',[]),
    memberchk(node(F,N,call,[C,I],none,singleton(Base,'Frame'),[]),Facts),
    memberchk(node(F,I,int,[],_,int,[]),Facts),
    selectchk(node(F,N,call,[C,I],none,singleton(Base,'Frame'),[]),Facts,
        node(F,N,call,[C,I],none,singleton(Base,'Empty'),[]),Changed),
    certificate(Changed,_).

test(inferred_constructors) :-
    inferred_constructor_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 2")).

test(corrupt_inferred_constructor,
    [throws(error(invalid_certificate(test,_,inferred_constructor(_,_,_,_,_)),_))]) :-
    inferred_constructor_facts(Facts),
    memberchk(selected_constructor(N,resolved('Pair'),'Pair','Build'),Facts),
    Pair = adt(resolved('Pair'),'Pair',[int,string]), Wrong = adt(resolved('Pair'),'Pair',[string,int]),
    selectchk(node(F,N,call,Cs,none,singleton(Pair,'Build'),[]),Facts,
        node(F,N,call,Cs,none,singleton(Wrong,'Build'),[]),Corrupt),
    certificate(Corrupt,_).

canonical_constructor_facts(Facts,N,Base) :-
    module_facts("type Whole\n Only(Int)\nend\ntype Part\n One(Int)\n Other\nend\nfn sample() -> ()\n let complete = Some(Only(1))\n let partial = Some(One(2))\n ()\nend\nfn bad_root() -> Int\n false\nend\n",Facts),
    Base = adt(resolved('Whole'),'Whole',[]),
    member(node(F,N,call,[_,P],none,_,[]),Facts),
    memberchk(node(F,P,call,_,none,singleton(Base,'Only'),[]),Facts), !.

test(canonical_constructor_contribution_preserves_operand) :-
    canonical_constructor_facts(Facts,N,Base),
    assertion(memberchk(node(_,N,call,_,none,singleton(adt(builtin,'Option',[Base]),'Some'),[]),Facts)),
    Part = adt(resolved('Part'),'Part',[]),
    assertion(memberchk(node(_,_,call,_,none,singleton(adt(builtin,'Option',[singleton(Part,'One')]),'Some'),[]),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 4")).

test(corrupt_constructor_contribution,
    [throws(error(invalid_certificate(test,_,inferred_constructor(_,_,_,_,_)),_))]) :-
    canonical_constructor_facts(Facts,N,Base),
    selectchk(node(F,N,call,Cs,none,singleton(adt(builtin,'Option',[Base]),'Some'),[]),Facts,
        node(F,N,call,Cs,none,singleton(adt(builtin,'Option',[singleton(Base,'Only')]),'Some'),[]),Changed),
    certificate(Changed,_).

test(corrupt_inferred_constructor_target,
    [throws(error(invalid_certificate(test,_,target(selected_variant('Build'),_,_,int,_)),_))]) :-
    inferred_constructor_facts(Facts),
    selectchk(node(F,N,name(['Pair','Build']),[],none,none,[]),Facts,
        node(F,N,name(['Pair','Build']),[],none,int,[]),Corrupt),
    certificate(Corrupt,_).

selected_nullary_facts(Facts) :-
    module_facts("type State\n Ready\n Closed\nend\ntype Other\n Ready\nend\nfn fixed() -> State\n let picked = State::Ready\n picked\nend\nfn contextual() -> Option<Int>\n None\nend\nfn rejected() -> State\n Other::Ready\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(selected_nullary_certificates) :-
    selected_nullary_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual name: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible name: 1")).

test(corrupt_nullary_selection,
    [throws(error(invalid_certificate(test,_,nullary_constructor(_,_,_,_)),_))]) :-
    selected_nullary_facts(Facts),
    selectchk(selected_constructor(N,resolved('State'),'State','Ready'),Facts,
              selected_constructor(N,resolved('Other'),'Other','Ready'),Corrupt),
    certificate(Corrupt,_).

test(corrupt_nullary_admission,
    [throws(error(invalid_certificate(test,_,root(name(_),_,rejected,failed(false))),_))]) :-
    selected_nullary_facts(Facts),
    selectchk(signature(F,rejected,[],T,[],true),Facts,
              signature(F,rejected,[],T,[],false),Corrupt),
    certificate(Corrupt,_).

refined_constructor_context_facts(Facts) :-
    module_facts("type Box<T>\n Boxed(T)\n Empty\nend\nfn good() -> Box<Int>::Boxed\n Boxed(1)\nend\nfn bad() -> Box<Int>::Boxed\n Boxed(false)\nend\nfn good_root() -> Int\n 1\nend\nfn bad_root() -> Int\n false\nend\n",Facts).

test(refined_constructor_context) :-
    refined_constructor_context_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 1")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 1")).

test(corrupt_refined_constructor_result,
    [throws(error(invalid_certificate(test,_,constructor(_,_,_)),_))]) :-
    refined_constructor_context_facts(Facts),
    Base = adt(resolved('Box'),'Box',[int]), Context = singleton(Base,'Boxed'),
    selectchk(node(F,N,call,C,Context,Context,[]),Facts,node(F,N,call,C,Context,Base,[]),Changed),
    certificate(Changed,_).

test(imported_constructor_alias_target,
    [throws(error(invalid_certificate(test,_,target(selected_variant('Boxed'),_,_,_,_)),_))]) :-
    project_sources('examples/specification/check/generic-cross-module-explicit-calls',['main.veln'],[Facts]),
    memberchk(selected_constructor(N,resolved('library::api::Boxed'),'Boxed','Boxed'),Facts),
    memberchk(node(F,N,call,[Target|_],_,_,_),Facts),
    selectchk(node(F,Target,name(['channel','Boxed']),[],none,none,[]),Facts,
              node(F,Target,name(['channel','Boxed']),[],none,int,[]),Changed),
    certificate(Changed,_).

test(constructors_from_source) :-
    module_facts("fn result() -> Result<Int, String>\n  Ok(1)\nend\nfn list() -> List<Int>\n  Cons(1, Nil)\nend\nfn empty() -> Option<Int>\n  None\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"contextual name: 2")).

constructor_payloads(Facts) :-
    module_facts("fn nested() -> Option<Option<Int>>\n  Some(Some(1))\nend\nfn fail() -> Option<Int>\n  Some(false)\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(contextual_payloads) :-
    constructor_payloads(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible_payload call: 1")).

test(accepted_wrong_payload,[throws(error(invalid_certificate(test,_,payloads('Some',[int],[bool])),_))]) :-
    constructor_payloads(Facts),
    selectchk(signature(F,fail,[],T,R,true),Facts,signature(F,fail,[],T,R,false),Changed),
    certificate(Changed,_).

test(corrupt_outer_tag,[throws(error(invalid_certificate(test,_,constructor(_,_,_)),_))]) :-
    constructor_payloads(Facts),
    B = adt(builtin,'Option',[adt(builtin,'Option',[int])]),
    selectchk(node(F,N,call,C,B,singleton(B,'Some'),[]),Facts,
              node(F,N,call,C,B,singleton(B,'None'),[]),Changed),
    certificate(Changed,_).

test(corrupt_constructor, [forall(member(case(Hint,Error,Variant),[
    case(bool,string,'Ok'), case(int,int,'Ok'), case(int,string,'Err')])),
    throws(error(invalid_certificate(test,2,constructor(_,_,_)),_))]) :-
    B = adt(builtin,'Result',[int,string]), T = adt(builtin,'Result',[int,Error]),
    certificate([signature(1,f,[],B,[],false),node(1,2,call,[3,4],B,singleton(T,Variant),[]),
        selected_constructor(2,builtin,'Result','Ok'),
        node(1,3,name(['Ok']),[],none,none,[]),node(1,4,int,[],Hint,int,[])],_).

source_variance_value(Facts) :-
    module_facts("type Box<T>\n  Boxed(T)\nend\nfn keep<T>(tag: T, value: Box<{x: Int, y: Bool}>) -> Box<{x: Int, y: Bool}>\n  value\nend\nfn choose() -> ()\n  let widened: fn(Int, Box<{x: Int, y: Bool}>) -> Box<{x: Int}> = keep\n  ()\nend\nfn reject() -> ()\n  let narrowed: fn(Int, Box<{x: Int}>) -> Box<{x: Int}> = keep\n  ()\nend\nfn good_root() -> Int\n  1\nend\nfn bad_root() -> Int\n  false\nend\n",Facts).

test(source_variance_value_selection) :-
    source_variance_value(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual name: 1")),
    memberchk(signature(F,reject,[],unit,[],true),Facts),
    memberchk(node(F,N,name([keep]),[],_,_,_),Facts),
    assertion(\+ memberchk(value_instance(N,_,_),Facts)),
    selectchk(source_adt('Box',_,_),Facts,Incomplete), certificate(Incomplete,Without),
    assertion(\+ sub_string(Without,_,_,_,"contextual name:")).

test(source_variance_value_selection_corruption,
     [throws(error(invalid_certificate(test,_,reference(_,_,_)),_))]) :-
    source_variance_value(Facts),
    selectchk(node(F,N,name([keep]),[],Expected,Actual,[]),Facts,
              node(F,N,name([keep]),[],Wrong,Actual,[]),Corrupt),
    Expected = fn([int,_],none,Narrow,Row), Wrong = fn([int,Narrow],none,Narrow,Row),
    certificate(Corrupt,_).

test(function_values_from_source) :-
    module_facts("fn plain(x: Int) -> Int\n  x\nend\nfn id<T>(x: T) -> T\n  x\nend\nfn pick() -> fn(Int) -> Int\n  let original = plain\n  id\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual name: 1")).

wider_selection(Facts) :-
    module_facts("fn identity<T>(x: T) -> T\n  x\nend\nfn choose() -> ()\n  let f: fn(Int) -> Int effects [fs] = identity\n  ()\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(wider_selection) :-
    wider_selection(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual name: 1")).

test(fabricated_selection,[throws(error(invalid_certificate(test,_,reference(_,_,_)),_))]) :-
    wider_selection(Facts),
    selectchk(node(F,N,name([identity]),[],Expected,Actual,[]),Facts,
              node(F,N,name([identity]),[],Expected,Expected,[]),Nodes),
    selectchk(value_instance(N,[int],Actual),Nodes,value_instance(N,[int],Expected),Changed),
    certificate(Changed,_).

callable_facts(Facts) :- module_facts("fn pick<A, B>(x: B, y: A) -> B\n  x\nend\nfn many(x: Bool, ys: ...Int) -> Bool\n  x\nend\nfn choose() -> fn(Int, Bool) -> Int\n  let original = many\n  pick\nend\nfn ok() -> Int\n  1\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(ordered_callable_selection) :-
    callable_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 1")),
    assertion(sub_string(Summary,_,_,_,"contextual name: 1")).

test(corrupt_callable_selection, [forall(member(Change,[order,argument,arity,committed,variadic])),
        throws(error(invalid_certificate(test,_,reference(_,_,_)),_))]) :-
    callable_facts(Facts),
    ( Change == order -> Old = binders(D,['A','B'],none), Bad = binders(D,['B','A'],none)
    ; Change == variadic -> Old = node(F,N,name([many]),[],none,fn([bool],some(int),bool,E),[]),
        Bad = node(F,N,name([many]),[],none,fn([bool,int],none,bool,E),[])
    ; Old = value_instance(N,[bool,int],T),
      ( Change == argument -> Bad = value_instance(N,[int,bool],T)
      ; Change == arity -> Bad = value_instance(N,[bool],T)
      ; Bad = value_instance(N,[bool,int],fn([int,bool],none,bool,effects([]))) ) ),
    selectchk(Old,Facts,Bad,Changed), certificate(Changed,_).

test(helper_from_source) :-
    module_facts("fn convert(x: Int) -> String\n  int_to_string(x)\nend\nfn ok() -> Int\n  0\nend\nfn bad() -> String\n  1\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"contextual call: 1")).

text_helper_facts(Facts) :-
    module_facts("fn split() -> Option<{left: String, right: String}>\n  string_split_once(\"a:b\", \":\")\nend\nfn parse() -> Result<Int, String>\n  string_parse_int(\"7\")\nend\nfn bad() -> Result<Int, String>\n  string_parse_int(false)\nend\nfn ok() -> Int\n  1\nend\nfn wrong_tail() -> Int\n  false\nend\n",Facts).

test(text_helpers_compare_exact_arguments) :-
    text_helper_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(corrupt_text_helper_result, [forall(member(H-New,[
        string_parse_int-adt(builtin,'Result',[string,int]),
        string_split_once-adt(builtin,'Option',[record([left-string,right-int])])])),
        throws(error(invalid_certificate(test,_,helper(H,_,_,_,_,_)),_))]) :-
    text_helper_facts(Facts), memberchk(helper(C,H),Facts),
    selectchk(node(F,N,call,[C|Args],Context,Old,[]),Facts,
              node(F,N,call,[C|Args],Context,New,[]),Changed),
    Old \== New, certificate(Changed,_).

byte_integer_facts(Prefix,Facts) :-
    format(string(Source),'~sfn read(v: ByteView) -> Result<Int, String>~n  byte_read_u8_be(v)~nend~nfn write(n: Int) -> Result<ByteChunk, String>~n  byte_write_u16_le(n)~nend~nfn ok() -> Int~n  1~nend~nfn bad() -> Int~n  false~nend~n',[Prefix]),
    module_facts(Source,Facts).

test(byte_integer_helpers_from_source) :-
    byte_integer_facts("",Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 2")).

test(ambiguous_byte_helper_type, [forall(member(Name,['ByteView','ByteChunk']))]) :-
    format(string(Prefix),'type ~w~n  Other~nend~n',[Name]),
    byte_integer_facts(Prefix,Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual call: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(corrupt_byte_integer_signature, [throws(error(invalid_certificate(test,_,helper(byte_write_u16_le,_,_,_,_,_)),_))]) :-
    byte_integer_facts("",Facts), memberchk(helper(C,byte_write_u16_le),Facts),
    selectchk(node(F,N,call,[C,A],H,_,[]),Facts,
              node(F,N,call,[C,A],H,adt(builtin,'Result',[adt(resolved(other),'ByteChunk',[]),string]),[]),Changed),
    certificate(Changed,_).

test(corrupt_helper, [forall(member(case(Context,T,Row),[
        case(string,string,[]),case(int,int,[]),case(int,string,[fs])])),
        throws(error(invalid_certificate(test,2,helper(int_to_string,_,_,_,_,_)),_))]) :-
    certificate([signature(1,f,[],string,[],false),node(1,2,call,[3,4],string,T,Row),
        node(1,3,name([int_to_string]),[],none,none,[]),helper(3,int_to_string),
        node(1,4,int,[],Context,int,[])],_).

test(queries_from_source) :-
    module_facts("fn count(xs: Vec<Int>) -> Int\n  vec_len(xs)\nend\nfn contains(d: Dict<String, Int>) -> Bool\n  dict_contains(d, \"hello\")\nend\nfn ok() -> Int\n  0\nend\nfn bad() -> String\n  1\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"contextual call: 2")).

selected_query_certificate(Args,Arity,Admitted,Context,T,Row,Facts) :-
    V = adt(builtin,'Vec',[string]),
    Facts = [signature(1,f,[param(p,p,false,V)],int,[],false),
        node(1,2,call,[3|Args],none,T,Row),decision(2,vec_len,some(6),Arity,Admitted,[evidence(4,accepted)]),
        node(1,3,name([vec_len]),[],none,none,[]),node(1,4,local(p,p),[],Context,V,[]),
        node(1,5,int,[],none,int,[]),declaration_owner(6,std,'std::prelude'),
        signature(6,vec_len,[param(x,x,false,adt(builtin,'Vec',[adt(resolved('A'),'A',[])]))],int,[],false),
        signature(7,sample,[],int,[],false),root(7,expr,8),node(7,8,int,[],int,int,[]),
        signature(9,rejected,[],int,[],true),root(9,expr,10),node(9,10,bool,[],int,bool,[])].

test(selected_unary_query, [forall(member(case(Args,A,Text),[
        case([4],true,"admitted call: 1"),case([4,5],false,"refused call: 1")]))]) :-
    selected_query_certificate(Args,A,A,none,int,[],Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,Text)), assertion(sub_string(Summary,_,_,_,"target name: 1")).

test(corrupt_selected_unary_query, [forall(member(case(A,Ok,E,T,Row),[
        case(false,true,none,int,[]),case(true,false,none,int,[]),case(true,true,int,int,[]),
        case(true,true,none,bool,[]),case(true,true,none,int,[stdio])])),
        throws(error(invalid_certificate(test,2,selected_query(vec_len,_,_,_,_,_)),_))]) :-
    selected_query_certificate([4],A,Ok,E,T,Row,Facts), certificate(Facts,_).

test(query_namesake_is_a_fixed_call) :-
    module_facts("fn vec_len(x: Bool) -> String\n \"local\"\nend\nfn f() -> String\n vec_len(true)\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"admitted call: 1")).

test(corrupt_query, [forall(member(case(E,T),[case(int,int),case(none,bool)])),
        throws(error(invalid_certificate(test,2,helper(vec_len,_,_,_,_,_)),_))]) :-
    certificate([signature(1,f,[],int,[],false),node(1,2,call,[3,4],int,T,[]),
        node(1,3,name([vec_len]),[],none,none,[]),helper(3,vec_len),
        node(1,4,vec,[],E,adt(builtin,'Vec',[string]),[])],_).

failed_reference_facts(Facts) :-
    module_facts("fn pick() -> Int\n  1\nend\nfn unrelated() -> fn() -> Int\n  let wrong: Int = false\n  pick\nend\nfn rejected() -> fn() -> Bool\n  pick\nend\nfn local() -> Int\n  let copy = pick\n  false\nend\n",Facts).

test(fixed_reference_roots_in_failed_bodies) :-
    failed_reference_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- compatible name: 1")),
    assertion(sub_string(Summary,_,_,_,"- incompatible name: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized name: 1")).

test(corrupt_fixed_reference_in_failed_body,
     [throws(error(invalid_certificate(test,_,reference(_,_,_)),_))]) :-
    failed_reference_facts(Facts), memberchk(signature(F,rejected,[],Target,[],true),Facts),
    selectchk(node(F,N,name([pick]),[],Target,fn([],none,int,effects([])),[]),Facts,
              node(F,N,name([pick]),[],Target,fn([],none,bool,effects([])),[]),Changed),
    certificate(Changed,_).

test(corrupt_reference, [forall(member(case(Key,Effects,Type),[
        case(4,[],int),case(3,[net],int),case(3,[],string)])),
        throws(error(invalid_certificate(test,2,reference(_,_,_)),_))]) :-
    certificate([signature(1,f,[],int,[],false),
        node(1,2,name([alias]),[],none,fn([],none,Type,effects([net])),Effects),reference(2,Key),
        signature(3,g,[],int,[net],false),signature(4,g,[],int,[],false)],_).

test(corrupt_value_argument, [throws(error(invalid_certificate(test,2,reference(_,_,_)),_))]) :-
    T = fn([int],none,int,effects([])), B = rigid(key,t),
    certificate([signature(1,f,[],T,[],false),node(1,2,name([id]),[],T,T,[]),
        reference(2,3),binders(3,[t],none),value_instance(2,[bool],T),signature(3,id,[param(x,x,false,B)],B,[],false)],_).

test(initializers_from_source) :-
    module_facts("fn width() -> {x: Int}\n  {y: true, x: 0}\nend\nfn failed() -> {x: Int}\n  {x: true}\nend\nfn ok() -> Int\n  0\nend\nfn bad() -> Bool\n  1\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"contextual record: 1")),
    assertion(sub_string(Summary,_,_,_,"invalid_record record: 1")).

test(corrupt_initializer, [forall(member(case(Name,Expected,Result),[
    case(x,none,int),case(x,int,string),case(y,none,int)])),
    throws(error(invalid_certificate(test,2,_),_))]) :-
    certificate([signature(1,f,[],record([x-int]),[],false),
                 node(1,2,record([Name]),[3],record([x-int]),record([x-Result]),[]),
                 node(1,3,int,[],Expected,int,[])],_).

test(local_keys) :-
    certificate([signature(1,f,[param(p,x,false,int)],string,[],true),
        root(1,let(binding(old,y),none),2), node(1,2,local(p,x),[],none,int,[]),
        root(1,let(binding(new,y),some('String')),3), node(1,3,int,[],string,int,[]),
        node(1,4,local(old,y),[],none,int,[]),
        root(1,expr,5),node(1,5,local(new,y),[],string,string,[]),
        signature(6,g,[param(q,x,false,none),param(r,z,true,int)],unit,[],true),
        node(6,7,local(old,y),[],none,int,[]), node(6,8,local(q,x),[],none,int,[]),
        node(6,9,local(r,z),[],none,adt(builtin,'List',[int]),[])],Summary),
    assertion(sub_string(Summary,_,_,_,"5/7 expressions checked")),
    assertion(sub_string(Summary,_,_,_,"1 without a declaration, 1 without a binding type")),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 3")).

completed_local_facts(Facts) :-
    module_facts("fn empty<T>() -> Vec<T>\n []\nend\nfn caller() -> ()\n let xs = empty()\n let dict = {}\n let ghost = []\n let first: Vec<Int> = xs\n let resolved: Dict<String, Int> = dict\n let wrong: Vec<String> = xs\n ()\nend\nfn hold() -> Dict<String, Int>\n begin\n  let v = {}\n  let fixed: Dict<String, Int> = v\n  fixed\n end\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(completed_local_reads) :-
    completed_local_facts(Facts),
    memberchk(signature(F,caller,[],unit,[],true),Facts),
    findall(Key-Type,member(completed_local(F,Key,Type),Facts),Completed),
    memberchk(root(F,let(binding(V,xs),none),_),Facts),
    memberchk(root(F,let(binding(D,dict),none),_),Facts),
    assertion(Completed == [V-adt(builtin,'Vec',[int]),D-adt(builtin,'Dict',[string,int])]),
    memberchk(signature(G,hold,[],_,[],false),Facts),
    memberchk(decompose(_,false,binding(N,v)),Facts),
    assertion(memberchk(completed_local(G,N,adt(builtin,'Dict',[string,int])),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"compatible local: 2")),
    assertion(sub_string(Summary,_,_,_,"incompatible local: 1")),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 1")).

test(corrupt_completed_type, [throws(error(invalid_certificate(test,_,synthesis(local(_,xs),_)),_))]) :-
    completed_local_facts(Facts),
    selectchk(completed_local(F,K,adt(builtin,'Vec',[int])),Facts,
              completed_local(F,K,adt(builtin,'Vec',[string])),Changed),
    certificate(Changed,_).

completed_argument_facts(Facts) :-
    module_facts("fn fresh<T>() -> Option<T>\n None\nend\nfn accept(value: Option<Int>) -> ()\n ()\nend\nfn sample() -> ()\n let value = fresh()\n accept(value)\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(completed_local_argument) :-
    completed_argument_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 1")),
    assertion(\+ sub_string(Summary,_,_,_,"unsupported local:")).

test(corrupt_completed_local_argument,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,value),_)),_))]) :-
    completed_argument_facts(Facts),
    T = adt(builtin,'Option',[int]),
    selectchk(node(F,N,local(Key,value),[],T,T,[]),Facts,
              node(F,N,local(Key,value),[],T,singleton(T,'None'),[]),Changed),
    % The narrowed observation is still assignable to the fixed parameter.
    % The read itself must synthesize its declaration's type, not just fit it.
    certificate(Changed,_).

later_completed_facts(Facts) :-
    module_facts("fn fresh<T>() -> Option<T>\n None\nend\nfn accept(value: Option<Int>) -> ()\n ()\nend\nfn sample() -> ()\n let value = fresh()\n let _ = value\n accept(value)\n let _ = value\n defer\n  let _ = value\n end\n ()\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(later_completed_local_read) :-
    later_completed_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 2")),
    assertion(sub_string(Summary,_,_,_,"missing local: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 1")).

test(later_completion_does_not_type_an_earlier_read) :-
    later_completed_facts(Facts),
    T = singleton(adt(builtin,'Option',[int]),'None'),
    selectchk(node(F,N,local(Key,value),[],none,none,[]),Facts,
              node(F,N,local(Key,value),[],none,T,[]),Changed),
    certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 2")).

test(corrupt_later_completed_local_read,
     [throws(error(invalid_certificate(test,_,synthesis(local(_,value),_)),_))]) :-
    later_completed_facts(Facts), T = adt(builtin,'Option',[int]),
    memberchk(node(F,N,local(Key,value),[],none,T,[]),Facts),
    assertion(\+ memberchk(deferred(N),Facts)),
    selectchk(node(F,N,local(Key,value),[],none,T,[]),Facts,
              node(F,N,local(Key,value),[],none,singleton(T,'None'),[]),Changed),
    certificate(Changed,_).

test(completed_local_argument_inside_rejected_call) :-
    module_facts("fn fresh<T>() -> Option<T>\n None\nend\nfn accept(value: Option<Int>) -> Int\n 1\nend\nfn outer(x: Int, y: Bool) -> ()\n ()\nend\nfn sample() -> ()\n let value = fresh()\n outer(accept(value), 7)\n let fixed: Option<String> = value\n ()\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,sample,[],unit,[],true),Facts),
    memberchk(completed_local(F,K,adt(builtin,'Option',[string])),Facts),
    memberchk(node(F,N,local(K,value),[],_,adt(builtin,'Option',[int]),[]),Facts),
    memberchk(decision(_,accept,_,true,true,[evidence(N,accepted)]),Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 1")),
    assertion(sub_string(Summary,_,_,_,"compatible local: 1")).

test(completed_local_does_not_certify_rolled_back_operand) :-
    module_facts("fn need_some(value: Option<Int>::Some) -> ()\n ()\nend\nfn caller() -> ()\n let value = None\n need_some(value)\n let fixed: Option<String> = value\n ()\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    memberchk(signature(F,caller,[],unit,[],true),Facts),
    memberchk(completed_local(F,K,singleton(adt(builtin,'Option',[string]),'None')),Facts),
    memberchk(node(F,N,local(K,value),[],_,singleton(adt(builtin,'Option',[int]),'None'),[]),Facts),
    memberchk(decision(_,need_some,_,true,false,[evidence(N,_)]),Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"compatible local: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 1")).

test(composite_from_source) :-
    module_facts("fn rest(xs: ...Int) -> List<Int>\n  xs\nend\nfn id<T>(v: T) -> T\n  v\nend\nfn failed() -> Int\n  let n: Int = 1\n  false\nend\n", Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"4/4 expressions checked")).

local_roots(Facts) :-
    module_facts("fn take(x: {a: Int, b: String}) -> {a: Int}\n  let y: {a: Int} = x\n  x\nend\nfn wrong(x: {a: Int}) -> {a: Int, b: String}\n  x\nend\n",Facts).

test(composite_roots) :-
    local_roots(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"3/3 expressions checked")),
    assertion(sub_string(Summary,_,_,_,"compatible roots: 2; incompatible roots in failed bodies: 1")).

test(accepted_narrow_read,[throws(error(invalid_certificate(test,_,root(local(_,x),_,rejected,failed(false))),_))]) :-
    local_roots(Facts),
    selectchk(signature(F,wrong,Ps,T,R,true),Facts,signature(F,wrong,Ps,T,R,false),Changed),
    certificate(Changed,_).

variance_local_roots(Facts) :-
    module_facts("type Box<T>\n Boxed(T)\nend\nfn widen(x: Box<{a: Int, b: Bool}>) -> Box<{a: Int}>\n let fixed: Box<{a: Int}> = x\n x\nend\nfn narrow(x: Box<{a: Int}>) -> Box<{a: Int, b: Bool}>\n let fixed: Box<{a: Int, b: Bool}> = x\n x\nend\nfn ok() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(variance_of_local_roots) :-
    variance_local_roots(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"- compatible local: 2")),
    assertion(sub_string(Summary,_,_,_,"- incompatible local: 2")).

test(variance_of_local_roots_without_declaration) :-
    variance_local_roots(Facts), selectchk(source_adt(_,['T'],_),Facts,Changed),
    certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"- synthesized local: 4")),
    assertion(\+ sub_string(Summary,_,_,_,"- compatible local:")).

test(corrupt_variance_of_local_root,
    [throws(error(invalid_certificate(test,_,root(local(_,x),_,rejected,failed(false))),_))]) :-
    variance_local_roots(Facts),
    selectchk(signature(F,narrow,Ps,T,Row,true),Facts,signature(F,narrow,Ps,T,Row,false),Changed),
    certificate(Changed,_).

dependency_variance_sources(Accepted,Refused) :-
    project_sources('examples/specification/check/dependency-source-adt-variance',['main.veln'],[Accepted]),
    project_sources('examples/specification/check/dependency-source-adt-variance-diagnostics',['main.veln'],[Refused]).

test(variance_of_dependency_local_root) :-
    dependency_variance_sources(Accepted,Refused),
    certificate_sources([covariant-Accepted,invariant-Refused],Summary),
    assertion(sub_string(Summary,_,_,_,"- compatible local: 1")),
    assertion(sub_string(Summary,_,_,_,"- incompatible local: 1")),
    assertion(\+ sub_string(Summary,_,_,_,"no_binding_type local:")).

test(corrupt_variance_of_dependency_local_root,
    [throws(error(invalid_certificate(invariant,_,root(local(_,value),_,rejected,failed(false))),_))]) :-
    dependency_variance_sources(Accepted,Refused),
    selectchk(signature(F,verify,Ps,T,Row,true),Refused,signature(F,verify,Ps,T,Row,false),Changed),
    certificate_sources([covariant-Accepted,invariant-Changed],_).

test(composite_synthesis_only) :-
    A = record([a-int]), B = record([a-int,b-string]),
    X = adt(resolved(m),box,[int]), Y = adt(resolved(m),box,[string]),
    local_roots(Facts),
    append(Facts,[signature(12,f,[param(p,x,false,A),param(q,y,false,X)],B,[],false),
        deferred(13),root(12,expr,13),node(12,13,local(p,x),[],B,A,[]),
        root(12,expr,14),node(12,14,local(p,x),[],none,A,[]),
        root(12,let(binding(k,v),some(box)),15),node(12,15,local(q,y),[],Y,X,[])],More),
    certificate(More,Summary), assertion(sub_string(Summary,_,_,_,"synthesized local: 3")).

test(composite_boundaries) :-
    A = adt(resolved(m),state,[]), Rec = record([b-string,a-int]),
    certificate([signature(1,f,[param(p,x,false,A),param(q,r,false,Rec)],int,[],true),
        node(1,2,match,[3,4],none,none,[]),node(1,3,local(p,x),[],none,A,[]),
        node(1,4,local(p,x),[],none,singleton(A,ready),[]),
        node(1,5,local(q,r),[],none,record([a-int,b-string]),[]),
        root(1,let(binding(k,v),none),6),node(1,6,record([]),[],none,record([]),[]),
        node(1,7,local(k,v),[],none,adt(builtin,'Dict',[int,int]),[]),
        root(1,expr,8),node(1,8,int,[],int,int,[]),root(1,expr,9),node(1,9,bool,[],int,bool,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 2")),
    assertion(sub_string(Summary,_,_,_,"synthesized local: 2")).

test(corrupt_composite, [forall(member(case(Rest,T,Actual),[
    case(true,int,int), case(false,rigid(a,t),rigid(b,t)),
    case(false,adt(resolved(a),state,[]),adt(resolved(b),state,[])),
    case(false,fn([],none,int,effects([fs])),fn([],none,int,effects([])))])),
    throws(error(invalid_certificate(test,2,synthesis(local(p,x),Actual)),_))]) :-
    certificate([signature(1,f,[param(p,x,Rest,T)],int,[],false),
        node(1,2,local(p,x),[],none,Actual,[])],_).

test(corrupt_local, [forall(member(Node-Error,[
    node(1,2,local(p,x),[],int,string,[])-synthesis(local(p,x),string),
    node(1,2,local(p,z),[],int,int,[])-wrong_name(p,z,x),
    node(1,2,local(p,x),[],int,int,[log])-invalid_leaf(local(p,x),[],[log])])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    certificate([signature(1,f,[param(p,x,false,int)],int,[],false),root(1,expr,2),Node],_).

test(duplicate_key, [throws(error(invalid_certificate(test,p,duplicate_declaration),_))]) :-
    certificate([signature(1,f,[param(p,x,false,int),param(p,y,false,int)],int,[],false)],_).

test(no_positive_witness, [throws(error(incomplete_certificates,_))]) :-
    certificate([signature(1,f,[],int,[],true),root(1,expr,2),node(1,2,bool,[],int,bool,[])],_).

test(no_negative_witness, [throws(error(incomplete_certificates,_))]) :-
    certificate([signature(1,f,[],int,[],false),root(1,expr,2),node(1,2,int,[],int,int,[])],_).

test(direct_call_outcomes) :-
    certificate([signature(1,caller,[],int,[],true),
        root(1,expr,2),node(1,2,call,[3,4],none,string,[]),
        decision(2,f,some(20),true,true,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]), node(1,4,int,[],int,int,[]),
        root(1,expr,5),node(1,5,call,[6],none,string,[]),
        decision(5,f,some(20),false,false,[]),node(1,6,name([f]),[],none,none,[]),
        root(1,expr,7),node(1,7,call,[8,9,10],none,string,[]),
        decision(7,f,some(20),false,false,[evidence(9,accepted)]),
        node(1,8,name([f]),[],none,none,[]),node(1,9,int,[],int,int,[]),
        node(1,10,bool,[],none,bool,[]),
        root(1,expr,11),node(1,11,call,[12],none,bool,[]),
        decision(11,f,none,true,true,[]),node(1,12,name([f]),[],none,none,[]),
        root(1,expr,13),node(1,13,bool,[],int,bool,[]),
        signature(20,f,[param(p,x,false,int)],string,[],false),
        root(20,expr,21),node(20,21,string,[],string,string,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"1 admitted, 2 refused")),
    assertion(sub_string(Summary,_,_,_,"target name: 3")),
    assertion(sub_string(Summary,_,_,_,"unsupported name: 1")),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | name | facts | callee_identity | 1 |")),
    assertion(sub_string(Summary,_,_,_,"| unsupported | call | facts | callee_identity | 1 |")).

test(corrupt_target, [forall(member(case(K,Hint,A,Row),[
        case(name([prelude,int_to_string]),none,int,[]),case(name([int_to_string]),none,none,[fs]),
        case(name([other,int_to_string]),none,none,[]),case(name([vec_len]),none,none,[]),
        case(name([int_to_string]),string,none,[])])),
        throws(error(invalid_certificate(test,3,target(_,_,_,_,_)),_))]) :-
    certificate([signature(1,f,[],string,[],false),node(1,2,call,[3,4],string,string,[]),
        node(1,3,K,[],Hint,A,Row),helper(3,int_to_string),node(1,4,int,[],int,int,[])],_).

callback_instance(Prefix,Label,Facts) :-
    atomics_to_string(["fn apply<T, U, effect E>(f: fn(T) -> U effects [",Prefix,"...E], x: T) -> U effects [",Prefix,"...E]\n f(x)\nend\nfn text(x: Int) -> String",Label,"\n int_to_string(x)\nend\nfn answer() -> String effects [stdio]\n apply<Int, String>(text, 42)\nend\nfn bad() -> String\n 1\nend\nfn good() -> Int\n 1\nend\n"],Source),
    module_facts(Source,Facts).

test(closed_callback_solution, [forall(member(case(Fixed,Label,Solution),[
        case("","",[]),case(""," effects [stdio]",[stdio]),case("stdio, "," effects [stdio]",[])]))]) :-
    callback_instance(Fixed,Label,Facts),
    assertion(memberchk(instance(_,[int,string],[bind('$explicit_call_row',Solution)],string),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"1 admitted, 0 refused")).

test(corrupt_effect_solution, [forall(member(Wrong,[[],[net],[stdio,net]])),
        throws(error(invalid_certificate(test,_,row_argument(_, [stdio],_,Wrong)),_))]) :-
    callback_instance(""," effects [stdio]",Facts),
    selectchk(instance(C,Ts,[bind(B,[stdio])],R),Facts,instance(C,Ts,[bind(B,Wrong)],R),Changed),
    certificate(Changed,_).

unconstrained_row_facts(Facts) :-
    module_facts("fn relay<T, effect E>(value: T) -> T effects [stdio, ...E]\n stdio::println(\"relay\")\n value\nend\nfn sample() -> Int effects [stdio]\n relay<Int>(7)\nend\nfn bad() -> Int\n false\nend\n",Facts).

test(unconstrained_row_preserves_fixed_effects) :-
    unconstrained_row_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"2 admitted, 0 refused")),
    assertion(sub_string(Summary,_,_,_,"target apply: 1")).

test(corrupt_unconstrained_row, [throws(error(invalid_certificate(test,_,
        row_argument('$explicit_call_row',[],'$explicit_call_row',[fs])),_))]) :-
    unconstrained_row_facts(Facts),
    selectchk(instance(C,Ts,[bind(B,[])],R),Facts,instance(C,Ts,[bind(B,[fs])],R),Changed),
    certificate(Changed,_).

test(corrupt_invocation_row, [throws(error(invalid_certificate(test,_,direct_effects([stdio],[])),_))]) :-
    callback_instance("stdio, "," effects [stdio]",Facts),
    selectchk(node(F,N,call,C,string,string,[stdio]),Facts,node(F,N,call,C,string,string,[]),Changed),
    certificate(Changed,_).

scheme_alias_facts(Facts) :-
    module_facts("fn relay<T, effect E>(value: T) -> T\n value\nend\npub fn forwarded = relay\nfn sample() -> String\n let again = forwarded\n again<Int>(7)\n forwarded<String>(\"ok\")\nend\nfn bad() -> Int\n false\nend\n",Facts).

resolved_arguments_facts(Facts) :-
    module_facts("type Chosen\n Ready\nend\nfn relay<T>(value: T) -> T\n value\nend\nfn sample(value: {tag: Chosen}) -> {tag: Chosen}\n relay<{tag: Chosen}>(value)\nend\nfn unresolved() -> Int\n relay<{tag: Absent}>(false)\n false\nend\n", Facts).

test(resolved_written_arguments_are_independent) :-
    resolved_arguments_facts(Facts),
    memberchk(signature(F,sample,_,_,[],false),Facts),
    memberchk(node(F,_,call,[C,_],_,T,[]),Facts),
    memberchk(resolved_type_arguments(C,[T]),Facts),
    assertion(T = record([tag-adt(resolved(_),'Chosen',[])])),
    memberchk(instance(C,[T],[],T),Facts),
    memberchk(signature(G,unresolved,_,_,[],true),Facts),
    memberchk(node(G,_,call,[Bad,_],_,_,_),Facts),
    assertion(\+ memberchk(resolved_type_arguments(Bad,_),Facts)),
    assertion(\+ memberchk(instance(Bad,_,_,_),Facts)),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"1 admitted, 0 refused")),
    assertion(sub_string(Summary,_,_,_,"target apply: 1")).

test(corrupt_resolved_written_arguments,
        [throws(error(invalid_certificate(test,_,type_argument(record([tag-bool]),record([tag-_]))),_))]) :-
    resolved_arguments_facts(Facts),
    selectchk(resolved_type_arguments(C,[record([tag-_])]),Facts,
              resolved_type_arguments(C,[record([tag-bool])]),Changed),
    certificate(Changed,_).

scheme_initializer_facts(Facts) :-
    module_facts("fn relay<T>(value: T) -> T\n value\nend\nfn select_scheme() -> ()\n let first = relay\n let chained = first\n ()\nend\nfn fail() -> Int\n let failed = relay\n false\nend\n",Facts).

test(chained_scheme_initializer_preserves_local_selection) :-
    scheme_initializer_facts(Facts),
    memberchk(root(F,let(binding(K,first),none),_),Facts),
    memberchk(root(F,let(binding(L,chained),none),N),Facts),
    memberchk(scheme_alias_binding(F,K,D),Facts),
    memberchk(scheme_alias_binding(F,L,D),Facts),
    assertion(memberchk(scheme_alias_initializer(N,D,local(K)),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"target name: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported name: 1")).

test(scheme_initializer_requires_selected_binding) :-
    scheme_initializer_facts(Facts),
    memberchk(signature(F,select_scheme,_,unit,[],false),Facts),
    memberchk(root(F,let(binding(K,first),none),_),Facts),
    selectchk(scheme_alias_binding(F,K,D),Facts,WithoutBinding),
    selectchk(scheme_alias_initializer(_,D,local(K)),WithoutBinding,Unchecked),
    certificate(Unchecked,Summary),
    assertion(\+ sub_string(Summary,_,_,_,"target name:")),
    assertion(sub_string(Summary,_,_,_,"unsupported name: 3")).

test(corrupt_chained_scheme_initializer_origin,
     [throws(error(invalid_certificate(test,_,scheme_initializer_origin(99999,_)),_))]) :-
    scheme_initializer_facts(Facts),
    selectchk(scheme_alias_initializer(C,_,local(K)),Facts,
              scheme_alias_initializer(C,99999,local(K)),Changed),
    certificate(Changed,_).

test(corrupt_chained_scheme_initializer_scope,
     [throws(error(invalid_certificate(test,_,scheme_initializer_binding(_,_)),_))]) :-
    scheme_initializer_facts(Facts),
    memberchk(root(_,let(binding(K,chained),none),N),Facts),
    selectchk(scheme_alias_initializer(N,D,local(_)),Facts,
              scheme_alias_initializer(N,D,local(K)),Changed),
    certificate(Changed,_).

test(retained_scheme_initializer_in_failed_body) :-
    module_facts("fn relay<T>(value: T) -> T\n value\nend\npub fn forwarded = relay\nfn unrelated_failure() -> Int\n let retained = forwarded\n false\nend\nfn rejected_binding() -> Int\n let duplicate = forwarded\n let duplicate = forwarded\n false\nend\nfn good() -> ()\n ()\nend\n",Facts),
    memberchk(signature(F,rejected_binding,_,int,[],true),Facts),
    findall(N,member(root(F,let(binding(_,duplicate),none),N),Facts),[First,Rejected]),
    memberchk(scheme_alias_initializer(First,D,public_alias(forwarded)),Facts),
    memberchk(scheme_alias_initializer(Rejected,D,public_alias(forwarded)),Facts),
    memberchk(root(F,let(binding(K,duplicate),none),Rejected),Facts),
    assertion(\+ memberchk(scheme_alias_binding(F,K,_),Facts)),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"target name: 2")),
    assertion(sub_string(Summary,_,_,_,"unsupported name: 1")).

test(corrupt_published_scheme_initializer,
     [throws(error(invalid_certificate(test,_,target(public_alias(relay),_,_,_,_)),_))]) :-
    scheme_alias_facts(Facts),
    selectchk(scheme_alias_initializer(N,D,public_alias(forwarded)),Facts,
              scheme_alias_initializer(N,D,public_alias(relay)),Changed),
    certificate(Changed,_).

test(corrupt_scheme_initializer,
     [forall(member(E-A-Effects,[int-none-[],none-int-[],none-none-[stdio]])),
      throws(error(invalid_certificate(test,_,target(direct(relay),_,_,_,_)),_))]) :-
    scheme_initializer_facts(Facts), memberchk(signature(F,select_scheme,_,unit,[],false),Facts),
    selectchk(node(F,N,name([relay]),[],none,none,[]),Facts,
              node(F,N,name([relay]),[],E,A,Effects),Changed),
    certificate(Changed,_).

test(corrupt_qualified_scheme_initializer,
     [throws(error(invalid_certificate(test,_,target(imported(apply),_,_,int,_)),_))]) :-
    project_facts(Facts),
    memberchk(signature(F,retain_scheme,_,unit,[],false),Facts),
    selectchk(node(F,N,name([library,apply]),[],none,none,[]),Facts,
              node(F,N,name([library,apply]),[],none,int,[]),Changed),
    certificate(Changed,_).

provider_state_facts(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/provider-state',['main.veln'],[Facts]).

test(provider_state_allocation_comparison) :-
    provider_state_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"4 admitted, 1 refused")),
    assertion(sub_string(Summary,_,_,_,"- target name: 5")).

test(corrupt_provider_state_allocation,
     [throws(error(invalid_certificate(test,_,provider_state(_,_,_,false,[],_,_,_,_)),_))]) :-
    provider_state_facts(Facts),
    selectchk(decision(N,'io_provider::state',D,true,false,E),Facts,
              decision(N,'io_provider::state',D,true,true,E),Changed),
    certificate(Changed,_).

provider_update_facts(Facts) :-
    project_sources('docs/specification/typing/typing-fixtures/projects/provider-state',['update.veln'],[Facts]).

test(provider_state_update_comparison) :-
    provider_update_facts(Facts), certificate(Facts,Summary),
    % Also counts the stdio invocation in the third callback.
    assertion(sub_string(Summary,_,_,_,"2 admitted, 2 refused")),
    assertion(sub_string(Summary,_,_,_,"- target name: 4")).

test(corrupt_provider_state_update,
     [throws(error(invalid_certificate(test,_,provider_update(_,_,false,[],_,_,_)),_))]) :-
    provider_update_facts(Facts),
    selectchk(decision(N,'io_provider::update',D,true,false,E),Facts,
              decision(N,'io_provider::update',D,true,true,E),Changed),
    certificate(Changed,_).

fixed_alias_facts(Facts) :-
    module_facts("fn terminal(x: Int) -> Int\n x\nend\npub fn first = terminal\npub fn published = first\nfn good() -> Int\n published(42)\nend\nfn bad() -> Int\n published(false)\nend\nfn unrelated_error() -> Int\n false\nend\n",Facts).

test(fixed_alias_follows_terminal_signature) :-
    fixed_alias_facts(Facts),
    memberchk(signature(D,terminal,_,int,[],false),Facts),
    findall(C,member(selected_fixed_alias(C,D,published),Facts),Cs),
    assertion(Cs = [_,_]),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"1 admitted, 1 refused")),
    assertion(sub_string(Summary,_,_,_,"- target name: 2")).

test(corrupt_fixed_alias_terminal,
     [throws(error(invalid_certificate(test,_,fixed_alias_target(some(_),published,99999,published)),_))]) :-
    fixed_alias_facts(Facts),
    selectchk(selected_fixed_alias(C,_,published),Facts,selected_fixed_alias(C,99999,published),Changed),
    certificate(Changed,_).

test(corrupt_fixed_alias_name,
     [throws(error(invalid_certificate(test,_,fixed_alias_target(some(_),published,_,first)),_))]) :-
    fixed_alias_facts(Facts),
    selectchk(selected_fixed_alias(C,D,published),Facts,selected_fixed_alias(C,D,first),Changed),
    certificate(Changed,_).

test(explicit_applications_preserve_original_scheme) :-
    scheme_alias_facts(Facts),
    assertion((member(scheme_alias_binding(_,K,D),Facts),
        memberchk(selected_scheme_alias(_,D,local(K)),Facts),
        memberchk(selected_scheme_alias(_,D,public_alias(forwarded)),Facts))),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"2 admitted, 0 refused")),
    assertion(sub_string(Summary,_,_,_,"target apply: 2")).

omitted_scheme_alias_facts(Facts) :-
    module_facts("fn relay<T>(value: T) -> T\n value\nend\npub fn forwarded = relay\nfn sample() -> String\n let again = forwarded\n relay(7)\n again(7)\n forwarded(\"ok\")\nend\nfn rejected() -> Int\n let again = forwarded\n again()\n forwarded(5, 6)\nend\nfn shadow() -> Int\n let forwarded: fn(Int) -> Int = relay\n forwarded(7)\nend\nfn wrong_root() -> Int\n false\nend\n", Facts).

test(omitted_applications_record_selection_before_instantiation) :-
    omitted_scheme_alias_facts(Facts),
    memberchk(signature(D,relay,_,_,[],false),Facts),
    memberchk(signature(F,sample,_,string,[],false),Facts),
    memberchk(signature(G,rejected,_,int,[],true),Facts),
    memberchk(signature(H,shadow,_,int,[],false),Facts),
    memberchk(scheme_alias_binding(F,K,D),Facts),
    memberchk(scheme_alias_binding(G,L,D),Facts),
    assertion(K \== L),
    memberchk(node(F,Local,name([again]),[],_,_,_),Facts),
    memberchk(node(F,_,call,[Public,_],_,string,[]),Facts),
    memberchk(node(F,Public,name([forwarded]),[],_,_,_),Facts),
    memberchk(node(G,Rejected,name([again]),[],_,_,_),Facts),
    memberchk(node(G,_,call,[Extra,_,_],_,none,[]),Facts),
    memberchk(node(G,Extra,name([forwarded]),[],_,_,_),Facts),
    memberchk(node(H,_,call,[Shadow,_],_,int,[]),Facts),
    memberchk(local_target(Shadow,_),Facts),
    findall(C-Decl-Source,member(selected_scheme_alias(C,Decl,Source),Facts),Selections),
    assertion(Selections == [Local-D-local(K),Public-D-public_alias(forwarded),
                             Rejected-D-local(L),Extra-D-public_alias(forwarded)]),
    memberchk(instance(Local,[int],[],int),Facts),
    memberchk(instance(Public,[string],[],string),Facts),
    assertion(\+ (member(C,[Rejected,Extra]), memberchk(instance(C,_,_,_),Facts))).

test(omitted_scheme_alias_comparison) :-
    omitted_scheme_alias_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"4 admitted, 2 refused")),
    assertion(\+ sub_string(Summary,_,_,_,"- unsupported call:")).

test(corrupt_omitted_scheme_alias_origin,
     [throws(error(invalid_certificate(test,_,scheme_alias_origin(99999,_)),_))]) :-
    omitted_scheme_alias_facts(Facts),
    selectchk(selected_scheme_alias(C,_,local(K)),Facts,
        selected_scheme_alias(C,99999,local(K)),Changed),
    certificate(Changed,_).

test(corrupt_omitted_alias_arity,
     [throws(error(invalid_certificate(test,_,omitted_alias_value_arity(false,true,none,[],false)),_))]) :-
    omitted_scheme_alias_facts(Facts),
    selectchk(decision(N,relay,D,false,false,[]),Facts,
        decision(N,relay,D,false,true,[]),Changed),
    certificate(Changed,_).

test(corrupt_scheme_alias_origin, [throws(error(invalid_certificate(test,_,scheme_alias_origin(99999,_)),_))]) :-
    scheme_alias_facts(Facts),
    selectchk(selected_scheme_alias(C,_,public_alias(forwarded)),Facts,
        selected_scheme_alias(C,99999,public_alias(forwarded)),Changed),
    certificate(Changed,_).

test(corrupt_scheme_alias_binding, [throws(error(invalid_certificate(test,_,scheme_alias_binding(_,99999,_)),_))]) :-
    scheme_alias_facts(Facts),
    selectchk(scheme_alias_binding(F,K,_),Facts,scheme_alias_binding(F,K,99999),Changed),
    certificate(Changed,_).

test(corrupt_public_alias_name, [throws(error(invalid_certificate(test,_,scheme_alias_target(public_alias(relay),[forwarded])),_))]) :-
    scheme_alias_facts(Facts),
    selectchk(selected_scheme_alias(C,D,public_alias(forwarded)),Facts,
        selected_scheme_alias(C,D,public_alias(relay)),Changed),
    certificate(Changed,_).

uncommitted_refusal_facts(Facts) :-
    module_facts("fn relay<T, effect E>(f: fn(T) -> T effects [...E], value: T) -> T effects [...E]\n f(value)\nend\nfn good(x: Int) -> Int\n x\nend\nfn bad(size: Bool) -> Int\n relay<Int>(good, size)\nend\nfn wrong() -> Int\n false\nend\n",Facts).

test(explicit_refusal_does_not_require_closing_other_parameters) :-
    uncommitted_refusal_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"0 admitted, 1 refused")),
    assertion(sub_string(Summary,_,_,_,"target apply: 1")).

test(corrupt_uncommitted_refusal, [forall(member(Admission-Row,[true-[],false-[stdio]])),
        throws(error(invalid_certificate(test,_,explicit_refusal(_,int,bool,true,Admission,Row)),_))]) :-
    uncommitted_refusal_facts(Facts),
    selectchk(decision(N,relay,D,true,false,E),Facts,decision(N,relay,D,true,Admission,E),First),
    selectchk(node(F,N,call,Cs,Hint,A,[]),First,node(F,N,call,Cs,Hint,A,Row),Changed),
    certificate(Changed,_).

literal_argument_block_facts(Facts) :-
    module_facts("fn consumer<T, effect E>(value: T) -> T effects [net]
  value
end

pub fn forward = consumer

fn source() -> Int effects [fs]
  2
end

fn sample() -> Int effects [fs, net]
  let alias = forward
  alias<Int>(begin
    source()
    let value = 2 % -0
    1
  end)
end

fn control() -> Int effects [net]
  forward<Int>(begin
    let value = 2 << 63
    1
  end)
end

fn bad_root() -> Int
  false
end
",Facts).

test(literal_argument_block_refuses_call_not_its_evaluation) :-
    literal_argument_block_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"refused call: 1")),
    assertion(sub_string(Summary,_,_,_,"admitted call: 2")),
    assertion(sub_string(Summary,_,_,_,"refused binary: 1")),
    memberchk(signature(Caller,sample,_,int,_,true),Facts),
    assertion(memberchk(node(Caller,_,call,[_],none,int,[fs]),Facts)).

test(corrupt_literal_argument_block,
     [forall(member(Corruption,[admission,evidence,row,instance,arity])),
      throws(error(invalid_certificate(test,_,argument_block_refusal(_,_,_,_,_,_,_)),_))]) :-
    literal_argument_block_facts(Facts),
    memberchk(signature(F,sample,_,int,_,_),Facts),
    memberchk(root(F,expr,N),Facts),
    memberchk(node(F,N,call,[C,A],Hint,Result,[]),Facts),
    memberchk(decision(N,consumer,D,true,false,[evidence(A,rejected)]),Facts),
    ( Corruption == admission ->
        selectchk(decision(N,consumer,D,true,false,[evidence(A,rejected)]),Facts,
                  decision(N,consumer,D,true,true,[evidence(A,rejected)]),Changed)
    ; Corruption == evidence ->
        selectchk(decision(N,consumer,D,true,false,[evidence(A,rejected)]),Facts,
                  decision(N,consumer,D,true,false,[evidence(A,accepted)]),Changed)
    ; Corruption == row ->
        selectchk(node(F,N,call,[C,A],Hint,Result,[]),Facts,
                  node(F,N,call,[C,A],Hint,Result,[net]),Changed)
    ; Corruption == arity ->
        selectchk(decision(N,consumer,D,true,false,[evidence(A,rejected)]),Facts,
                  decision(N,consumer,D,false,false,[evidence(A,rejected)]),Changed)
    ; Changed = [instance(C,[int],[],int)|Facts] ),
    certificate(Changed,_).

selection_argument_block_facts(Facts) :-
    module_facts("type Left
  Same(Int)
end

type Right
  Same(Int)
end

fn consume<T, effect E>(value: T) -> T effects [net]
  value
end

fn unresolved_call() -> Int effects [net]
  consume<Int>(begin
    let _ = absent<Int>(2)
    1
  end)
end

fn ambiguous_call() -> Int effects [net]
  consume<Int>(begin
    Same(2)
    1
  end)
end

fn unresolved_value() -> Int effects [net]
  consume<Int>(begin
    let value = absent
    1
  end)
end

fn selected_call() -> Int effects [net]
  consume<Int>(begin
    Left::Same(2)
    1
  end)
end

fn wrong_result() -> Int
  false
end
",Facts).

test(selection_argument_block_refuses_outer_call_not_lookup_itself) :-
    selection_argument_block_facts(Facts), certificate(Facts,Summary),
    forall(member(Row,["refused call: 3","admitted call: 1","contextual call: 1",
                       "| unsupported | call | outside | unresolved_selection | 1 |",
                       "| unsupported | call | outside | ambiguous_selection | 1 |"]),
        assertion(sub_string(Summary,_,_,_,Row))).

test(corrupt_selection_argument_block_admission,
     [throws(error(invalid_certificate(test,_,argument_block_refusal(_,true,true,true,[],false,_)),_))]) :-
    selection_argument_block_facts(Facts),
    memberchk(signature(F,ambiguous_call,_,int,_,true),Facts), memberchk(root(F,expr,N),Facts),
    selectchk(decision(N,consume,D,true,false,E),Facts,decision(N,consume,D,true,true,E),Corrupt),
    certificate(Corrupt,_).

test(selection_argument_block_requires_exact_unselected_nondeferred_line,
     [forall(member(Mutation,[no_event,wrong_namespace,unrelated,selected,deferred]))]) :-
    selection_argument_block_facts(Facts),
    memberchk(signature(F,unresolved_call,_,int,_,true),Facts),
    memberchk(node(F,Leaf,name([absent]),[],_,_,_),Facts),
    memberchk(node(F,A,apply(['Int']),[Leaf],_,_,_),Facts),
    memberchk(node(F,Inner,call,[A,Arg],_,_,_),Facts),
    Event = blocked_selection(A,call_target,unresolved),
    selectchk(Event,Facts,Without),
    ( Mutation == no_event -> Changed = Without
    ; Mutation == wrong_namespace -> Changed = [blocked_selection(A,value,unresolved)|Without]
    ; Mutation == unrelated -> Changed = [blocked_selection(Arg,call_target,unresolved)|Without]
    ; Mutation == deferred -> Changed = [deferred(Inner)|Facts]
    ; memberchk(signature(D,consume,_,_,_,false),Facts),
      Changed = [reference(Leaf,D)|Facts] ),
    certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"refused call: 2")).

annotation_argument_block_facts(Facts) :-
    module_facts("fn consume<T, effect E>(value: T) -> T effects [net]
  value
end

pub fn sink = consume

fn too_many() -> Int effects [net]
  sink<Int>(begin
    let _: Vec<Int, String> = [1]
    1
  end)
end

fn too_few() -> Int effects [net]
  consume<Int>(begin
    let _: Result<Int> = Ok(1)
    1
  end)
end

fn control() -> Int effects [net]
  sink<Int>(begin
    let _: Vec<Int> = [1]
    1
  end)
end

fn bad_result() -> Int
  false
end
",Facts).

test(annotation_arity_checks_refusal_without_an_initializer_type) :-
    annotation_argument_block_facts(Facts), certificate(Facts,Summary),
    forall(member(Row,["refused call: 2","admitted call: 1"]),
        assertion(sub_string(Summary,_,_,_,Row))).

test(corrupt_annotation_arity_refusal,
     [throws(error(invalid_certificate(test,_,argument_block_refusal(_,true,true,true,[],false,_)),_))]) :-
    annotation_argument_block_facts(Facts),
    memberchk(signature(F,too_many,_,int,_,true),Facts), memberchk(root(F,expr,N),Facts),
    selectchk(decision(N,consume,D,true,false,E),Facts,decision(N,consume,D,true,true,E),Corrupt),
    certificate(Corrupt,_).

test(annotation_arity_requires_exact_nested_let_and_builtin_head,
     [forall(member(Mutation,[no_annotation,unrelated,qualified,matching,not_annotated]))]) :-
    annotation_argument_block_facts(Facts),
    memberchk(signature(F,too_many,_,int,_,true),Facts),
    memberchk(node(F,_,begin,[Line,Tail],_,_,_),Facts),
    Written = written_local_annotation(Line,'Vec<Int, String>'),
    selectchk(Written,Facts,Without),
    ( Mutation == no_annotation -> Changed = Without
    ; Mutation == unrelated -> Changed = [written_local_annotation(Tail,'Vec<Int, String>')|Without]
    ; Mutation == qualified -> Changed = [written_local_annotation(Line,'other::Vec<Int, String>')|Without]
    ; Mutation == matching -> Changed = [written_local_annotation(Line,'Vec<Int>')|Without]
    ; selectchk(decompose(Line,true,wildcard),Facts,decompose(Line,false,wildcard),Changed) ),
    certificate(Changed,Summary),
    assertion(sub_string(Summary,_,_,_,"refused call: 1")).

explicit_value_arity_facts(Facts) :-
    module_facts("fn relay<T, effect E>(f: fn(T) -> T effects [...E], value: T) -> T effects [...E]\n  f(value)\nend\n\nfn traced(value: Int) -> Int effects [stdio]\n  stdio::println(\"value\")\n  value\nend\n\nfn good() -> Int effects [stdio]\n  relay<Int>(traced, 1)\nend\n\nfn short() -> Int effects [stdio]\n  relay<Int>(traced)\nend\n\nfn extra() -> Int effects [stdio]\n  relay<Int>(traced, 1, traced(2))\nend\nfn wrong_result() -> Int\n false\nend\n",Facts).

test(explicit_generic_value_arity_without_an_instance) :-
    explicit_value_arity_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"3 admitted, 2 refused")),
    assertion(sub_string(Summary,_,_,_,"target apply: 3")),
    memberchk(signature(Body,extra,_,_,_,true),Facts),
    memberchk(node(Body,N,call,[_,_,_,Arg],int,none,[]),Facts),
    assertion(memberchk(decision(N,relay,some(_),false,false,_),Facts)),
    assertion(memberchk(node(Body,Arg,call,_,none,int,[stdio]),Facts)).

test(corrupt_explicit_value_arity,
     [forall(member(Arity-Admission-Type-Row-Committed,
                    [true-false-none-[]-false,false-true-none-[]-false,
                     false-false-int-[]-false,false-false-none-[stdio]-false,
                     false-false-none-[]-true])),
      throws(error(invalid_certificate(test,_,explicit_value_arity(Arity,Admission,Type,Row,Committed)),_))]) :-
    explicit_value_arity_facts(Facts),
    memberchk(signature(Body,short,_,_,_,true),Facts),
    selectchk(node(Body,N,call,[C,Arg],Hint,none,[]),Facts,
              node(Body,N,call,[C,Arg],Hint,Type,Row),WithNode),
    selectchk(decision(N,relay,D,false,false,E),WithNode,
              decision(N,relay,D,Arity,Admission,E),WithDecision),
    ( Committed == true -> Changed = [instance(C,[int],[],int)|WithDecision]
    ; Changed = WithDecision ),
    certificate(Changed,_).

test(variadic_local_invocations) :-
    module_facts("fn f(g: fn(Int, ...String) -> Int effects [fs]) -> Int effects [fs]\n g(1, \"ok\")\n g(1, 2)\n g()\n g(1)\nend\nfn good() -> Int\n 1\nend\nfn bad() -> Int\n false\nend\n",Facts),
    certificate(Facts,S), assertion(sub_string(S,_,_,_,"2 admitted, 2 refused")),
    assertion(sub_string(S,_,_,_,"target name: 4")).

test(shadowed_local_invocation) :-
    module_facts("fn g() -> String\n \"x\"\nend\nfn use_it(g: fn() -> Int) -> Int\n let f: fn() -> Int = g\n g()\n f()\nend\nfn bad() -> Int\n false\nend\n",Facts),
    certificate(Facts,S), assertion(sub_string(S,_,_,_,"2 admitted, 0 refused")).

test(local_invocation_mismatch, [forall(member(case(Key,Origin,Result,Effects,Error),[
        case(other,none,int,[fs],local_name(other,f,g)),
        case(k,some(7),int,[fs],local_origin(k,some(7))),
        case(k,none,string,[fs],result(int,string)),
        case(k,none,int,[],direct_effects([fs],[]))])),
        throws(error(invalid_certificate(test,_,Error),_))]) :-
    Fn = fn([],none,int,effects([fs])),
    certificate([signature(1,use_it,[param(k,f,false,Fn),param(other,g,false,Fn)],int,[fs],false),
        node(1,2,call,[3],int,Result,Effects),decision(2,f,Origin,true,true,[]),
        node(1,3,name([f]),[],none,none,[]),local_target(3,Key)],_).

recovery_source(Facts) :-
    read_file_to_string('examples/specification/check/generic-joint-public-unresolved-consumer-json/main.veln',Text,[]),
    module_facts(Text,Facts).

recovery_comparison(Facts) :-
    rules(Rules), index_rules(Rules,Index),
    setup_call_cleanup(trie_new(I),
        ( direct_calls:index_calls(I,test,Facts),
          direct_calls:check_recovery(Index,I,test,Facts) ),
        trie_destroy(I)).

test(recovery_context) :-
    recovery_source(Facts), recovery_comparison(Facts),
    assertion(memberchk(node(_,_,call,[_],int,int,[fs]),Facts)).

test(recovery_mismatch, [forall(member(Kind,[context,inner,outer,evidence,instance])),
        throws(error(invalid_certificate(test,_,recovered_argument(_,string,int,_)),_))]) :-
    recovery_source(Facts), memberchk(decision(N,outer,D,true,false,[evidence(A,recovery)]),Facts),
    memberchk(node(F,A,call,[C,B],string,none,[]),Facts),
    ( Kind == context -> selectchk(node(F,A,call,[C,B],string,none,[]),Facts,
            node(F,A,call,[C,B],none,none,[]),Changed)
    ; Kind == inner -> selectchk(node(F,A,call,[C,B],string,none,[]),Facts,
            node(F,A,call,[C,B],string,none,[stdio]),Changed)
    ; Kind == outer -> selectchk(node(F,N,call,Cs,E,T,[]),Facts,
            node(F,N,call,Cs,E,T,[net]),Changed)
    ; Kind == evidence -> selectchk(decision(N,outer,D,true,false,_),Facts,
            decision(N,outer,D,true,false,[evidence(A,accepted)]),Changed)
    ; Changed = [instance(C,[int],[],int)|Facts] ),
    recovery_comparison(Changed).

test(single_instance_from_source) :-
    module_facts("fn id<T>(x: T) -> T\n  x\nend\nfn run() -> Int\n  id(1)\n  id<Int>(2)\n  false\nend\nfn ok() -> Int\n  1\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"target apply: 1")),
    assertion(sub_string(Summary,_,_,_,"target name: 2")),
    assertion(sub_string(Summary,_,_,_,"2 admitted, 0 refused")).

immutable_instance(Facts) :-
    module_facts("fn id<T>(x: T) -> T\n  x\nend\nfn run(x: Dict<Int, Result<String, List<Bool>>>) -> Dict<Int, Result<String, List<Bool>>>\n  id<Dict<Int, Result<String, List<Bool>>>>(x)\nend\nfn bad() -> Int\n  false\nend\n",Facts).

test(immutable_instance) :-
    immutable_instance(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"1 admitted, 0 refused")).

test(wrong_nested_argument, [forall(member(Text,['Dict<Int,Result<String,List<Int>>>',
        'Dict<Int,Result<List<Bool>,String>>','Dict<Int,Result<String,Vec<Bool>>>',
        'Option<Dict<Int,Result<String,List<Bool>>>>'])),
        throws(error(invalid_certificate(test,_,type_argument(_,adt(builtin,'Dict',_))),_))]) :-
    immutable_instance(Facts),
    selectchk(node(F,N,apply(_),C,E,A,L),Facts,node(F,N,apply([Text]),C,E,A,L),Changed),
    certificate(Changed,_).

test(outside_written_fragment, [forall(member(Text,['Vec<Int>x','List<Int,Bool>',
        'Dict<String>','Option<Other>','selected::Vec<Int>']))]) :-
    immutable_instance(Facts),
    selectchk(node(F,N,apply(_),C,E,A,L),Facts,node(F,N,apply([Text]),C,E,A,L),WithSpelling),
    selectchk(resolved_type_arguments(N,_),WithSpelling,Changed),
    certificate(Changed,Summary), assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(ordered_instances_from_source) :-
    module_facts("fn pick<A, B>(x: B, y: A) -> B\n  x\nend\nfn run() -> Int\n  pick(1, true)\n  pick<Bool, Int>(2, false)\n  false\nend\nfn ok() -> Int\n  1\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"2 admitted, 0 refused")).

prelude_instances(Facts) :-
    module_facts("fn render(x: Int) -> String\n  \"v\"\nend\nfn run(xs: Vec<Int>) -> Vec<String>\n  vec_map(xs, render)\nend\nfn both() -> List<Int>\n  list_cons<Int>(1, list_nil())\nend\nfn bad() -> Int\n  false\nend\nfn good() -> Int\n  1\nend\n",Facts).

test(prelude_instances) :-
    prelude_instances(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"3 admitted, 0 refused")).

test(swapped_prelude_binders,[throws(error(invalid_certificate(test,_,instance_result(adt(builtin,'Vec',[int]),_)),_))]) :-
    prelude_instances(Facts), selectchk(instance(C,[int,string],[],T),Facts,Rest),
    certificate([instance(C,[string,int],[],T)|Rest],_).

test(wrong_callback_context,[throws(error(invalid_certificate(test,_,arguments(vec_map,_,_,_)),_))]) :-
    prelude_instances(Facts), selectchk(node(F,I,name([render]),[],none,T,[]),Facts,Rest),
    certificate([node(F,I,name([render]),[],fn([bool],none,string,effects([])),T,[])|Rest],_).

test(no_context_for_empty_list) :-
    module_facts("fn f() -> List<Int>\n list_nil()\nend\nfn bad() -> Int\n false\nend\nfn good() -> Int\n 1\nend\n",Facts), memberchk(decision(N,list_nil,prelude,_,_,_),Facts),
    selectchk(node(F,N,call,C,T,T,[]),Facts,node(F,N,call,C,none,T,[]),Rest),
    certificate(Rest,Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

record_instances(Facts) :-
    module_facts("fn flip<A, B>(pair: {a: B, b: A}) -> {a: A, b: B}\n  {a: pair.b, b: pair.a}\nend\nfn run() -> {a: Bool, b: Int}\n  flip<Bool, Int>({a: 2, b: true})\n  flip({b: false, a: 3})\nend\nfn bad() -> Int\n  false\nend\nfn good() -> Int\n  1\nend\n",Facts).

test(record_instances) :-
    record_instances(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"2 admitted, 0 refused")).

test(corrupt_record_instance,[forall(member(Fields,[[a-int,b-bool],[a-bool,c-int]])),
        throws(error(invalid_certificate(test,_,instance_result(record([a-bool,b-int]),_)),_))]) :-
    record_instances(Facts),
    selectchk(instance(C,[bool,int],[],_),Facts,Rest),
    certificate([instance(C,[bool,int],[],record(Fields))|Rest],_).

test(swapped_instance, [throws(error(invalid_certificate(test,2,type_argument(bool,int)),_))]) :-
    certificate([signature(1,caller,[],int,[],false),
        node(1,2,call,[3,4,7],none,int,[]),
        decision(2,pick,some(5),true,true,[evidence(4,accepted),evidence(7,accepted)]),
        node(1,3,apply(['Bool','Int']),[6],none,none,[]), instance(3,[int,bool],[],int),
        node(1,6,name([pick]),[],none,none,[]),node(1,4,int,[],int,int,[]),node(1,7,bool,[],bool,bool,[]),
        signature(5,pick,[param(x,x,false,rigid(b,b)),param(y,y,false,rigid(a,a))],rigid(b,b),[],false),
        binders(5,[a,b],none)],_).

test(missing_second_witness) :-
    certificate([signature(1,caller,[],int,[],true),
        node(1,2,call,[3,4],none,int,[]),decision(2,f,some(5),true,true,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),instance(3,[bool,int],[],int),node(1,4,bool,[],none,bool,[]),
        root(1,expr,6),node(1,6,bool,[],int,bool,[]),
        signature(5,f,[param(x,x,false,rigid(a,a))],rigid(b,b),[],false),binders(5,[a,b],none),
        signature(7,ok,[],int,[],false),root(7,expr,8),node(7,8,int,[],int,int,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(corrupt_instance, [forall(member(case(X,Reported,Context,Actual,Error),[
    case(bool,bool,int,int,type_argument(int,bool)),
    case(int,bool,int,int,instance_result(int,bool)),
    case(int,int,bool,int,arguments(id,_,_,_)),
    case(int,int,int,bool,result(int,bool))])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    T = rigid(b,t),
    certificate([signature(1,caller,[],int,[],false),
        node(1,2,call,[3,4],none,Actual,[]),
        decision(2,id,some(5),true,true,[evidence(4,accepted)]),
        node(1,3,apply(['Int']),[6],none,none,[]), instance(3,[X],[],Reported),
        node(1,6,name([id]),[],none,none,[]),node(1,4,int,[],Context,int,[]),
        signature(5,id,[param(x,x,false,T)],T,[],false),binders(5,[t],none)],_).

test(no_instance_witness) :-
    certificate([signature(1,caller,[],int,[],true),
        node(1,2,call,[3],none,int,[]),decision(2,f,some(5),true,true,[]),
        node(1,3,name([f]),[],none,none,[]),instance(3,[int],[],int),
        root(1,expr,6),node(1,6,bool,[],int,bool,[]),
        signature(5,f,[],rigid(b,t),[],false),binders(5,[t],none),
        signature(7,ok,[],int,[],false),root(7,expr,8),node(7,8,int,[],int,int,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(composite_calls_from_source) :-
    module_facts("fn echo(xs: Vec<Int>) -> Vec<Int>\n  xs\nend\nfn caller() -> Int\n  echo([1])\n  false\nend\nfn ok() -> Int\n  1\nend\n",Facts),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"1 admitted, 0 refused")).

test(nested_record_calls) :-
    module_facts("fn take(r: {item: {x: Int}}) -> Int\n  1\nend\nfn run() -> Int\n  let wide = {item: {x: 1, y: false}, z: true}\n  let missing = {item: {y: 1}}\n  let wrong = {item: {x: false}}\n  take(wide)\n  take(missing)\n  take(wrong)\n  false\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"1 admitted, 2 refused")).

test(corrupt_record_admission,[forall(member(case(Fields,Flag,Expected),[
     case([x-int,y-bool],false,accepted),case([y-int],true,rejected),case([x-bool],true,rejected)])),
     throws(error(invalid_certificate(test,2,admission(_,Expected,Flag)),_))]) :-
    P = record([item-record([x-int])]), A = record([item-record(Fields)]),
    certificate([signature(1,caller,[],unit,[],false),node(1,2,call,[3,4],none,int,[]),
        decision(2,f,some(5),true,Flag,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,name([v]),[],P,A,[]),
        signature(5,f,[param(x,x,false,P)],int,[],false)],_).

% The Ok payload alone does not justify changing the error argument.
% A dictionary has two independent covariant positions and no tag.
builtin_comparison(W,N,Actual,Expected,Flag,Decision) :-
    member(case(Actual,Expected,Flag,Decision),[
        case(singleton(adt(builtin,'Result',[W,W]),'Ok'),singleton(adt(builtin,'Result',[N,N]),'Ok'),false,accepted),
        case(singleton(adt(builtin,'Result',[W,N]),'Ok'),singleton(adt(builtin,'Result',[N,W]),'Ok'),true,rejected),
        case(singleton(adt(builtin,'Result',[N,W]),'Ok'),adt(builtin,'Result',[W,N]),true,rejected),
        case(singleton(adt(builtin,'Result',[W,W]),'Err'),singleton(adt(builtin,'Result',[N,N]),'Ok'),true,rejected),
        case(adt(builtin,'Dict',[W,W]),adt(builtin,'Dict',[N,N]),false,accepted),
        case(adt(builtin,'Dict',[W,N]),adt(builtin,'Dict',[N,W]),true,rejected),
        case(adt(builtin,'Dict',[N,W]),adt(builtin,'Dict',[W,N]),true,rejected)]).

test(corrupt_builtin_covariance,[forall(builtin_comparison(record([x-int,y-bool]),record([x-int]),A,P,Flag,Decision)),
     throws(error(invalid_certificate(test,2,admission(_,Decision,Flag)),_))]) :-
    certificate([signature(1,caller,[],unit,[],false),node(1,2,call,[3,4],none,int,[]),
        decision(2,f,some(5),true,Flag,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,name([v]),[],P,A,[]),
        signature(5,f,[param(x,x,false,P)],int,[],false)],_).

test(source_variance_recursive_order,[forall(member(Order,[forward,reverse]))]) :-
    Declarations = [source_adt(p,['T'],[variant(v,[adt(resolved(q),q,[parameter(0)])])]),
        source_adt(q,['T'],[variant(v,[parameter(0),adt(resolved(p),p,[parameter(0)])])]),
        source_adt(c,['T'],[variant(v,[fn([],some(parameter(0)),unit,effects([]))])]),
        source_adt(i,['T'],[variant(v,[parameter(0),adt(resolved(c),c,[parameter(0)])])]),
        source_adt(e,['T'],[variant(v,[self_type])]),
        source_adt(u,['T'],[variant(v,[adt(resolved(external),external,[parameter(0)])])]),
        source_adt(w,['T'],[variant(v,[adt(resolved(u),u,[parameter(0)])])])],
    ( Order == forward -> Input = Declarations ; reverse(Declarations,Input) ),
    setup_call_cleanup(trie_new(Scope),
        ( index_source_classes(Scope,Input),
          findall(K-V,trie_gen(Scope,source_classes(K),[V]),Actual),
          sort(Actual,Sorted),
          assertion(Sorted == [c-contravariant,e-irrelevant,i-invariant,p-covariant,q-covariant]) ),
        trie_destroy(Scope)).

test(corrupt_source_variance,[forall(member(Shape-Flag-Expected,[covariant-false-accepted,
        contravariant-true-rejected,invariant-true-rejected,irrelevant-false-accepted])),
        throws(error(invalid_certificate(test,2,admission(_,Expected,Flag)),_))]) :-
    ( Shape == covariant -> Fields = [parameter(0)]
    ; Callback = fn([parameter(0)],none,unit,effects([])),
      ( Shape == contravariant -> Fields = [Callback]
      ; Shape == invariant -> Fields = [parameter(0),Callback]
      ; Fields = [] ) ),
    A = adt(resolved(p),p,[record([x-int,y-bool])]), P = adt(resolved(p),p,[record([x-int])]),
    certificate([source_adt(p,['T'],[variant(v,Fields)]),
        signature(1,caller,[],unit,[],false),node(1,2,call,[3,4],none,int,[]),
        decision(2,f,some(5),true,Flag,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,name([v]),[],P,A,[]),
        signature(5,f,[param(x,x,false,P)],int,[],false)],_).

test(variant_calls_from_source) :-
    module_facts("fn use_any(x: Option<Int>) -> Int\n  1\nend\nfn use_some(x: Option<Int>::Some) -> Int\n  2\nend\nfn run() -> Int\n  use_any(Some(1))\n  use_some(None)\n  false\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"1 admitted, 1 refused")).

test(variant_alias_call) :-
    module_facts("type State\n  Ready\n  Closed\nend\npub type First = State\npub type Second = First\nfn keep(x: First::Ready) -> Int\n  1\nend\nfn f(x: Second::Ready) -> Int\n  keep(x)\n  false\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"1 admitted, 0 refused")).

test(corrupt_variant_admission,[forall(member(case(V,Admitted,Decision),[
     case('Some',false,accepted),case('None',true,rejected)])),
     throws(error(invalid_certificate(test,2,admission(_,Decision,Admitted)),_))]) :-
    B = adt(builtin,'Option',[int]), P = singleton(B,'Some'),
    certificate([signature(1,caller,[],unit,[],false),node(1,2,call,[3,4],none,int,[]),
        decision(2,f,some(5),true,Admitted,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,name([v]),[],P,singleton(B,V),[]),
        signature(5,f,[param(x,x,false,P)],int,[],false)],_).

test(corrupt_nominal_call, [forall(member(case(Context,Owner,Admitted,Error),[
    case(other,m,true,arguments(f,_,_,_)),case(m,other,true,result(_,_)),
    case(m,m,false,admission(_,accepted,false))])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    T = adt(resolved(m),state,[]),
    certificate([signature(1,caller,[],unit,[],false),
        node(1,2,call,[3,4],none,adt(resolved(Owner),state,[]),[]),
        decision(2,f,some(5),true,Admitted,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,name([v]),[],adt(resolved(Context),state,[]),T,[]),
        signature(5,f,[param(x,x,false,T)],T,[],false)],_).

test(closed_callback_arguments) :-
    module_facts("fn take(f: fn() -> Int effects [stdio]) -> Int\n  1\nend\nfn pure() -> Int\n  1\nend\nfn other() -> Int effects [fs]\n  1\nend\nfn run() -> Int\n  take(pure)\n  take(other)\n  false\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"1 admitted, 1 refused")).

test(corrupt_callback_admission,[forall(member(case(Labels,Flag,Expected),[
     case([],false,accepted),case([fs],true,rejected)])),
     throws(error(invalid_certificate(test,2,admission(_,Expected,Flag)),_))]) :-
    P = fn([],none,int,effects([stdio])), A = fn([],none,int,effects(Labels)),
    certificate([signature(1,caller,[],unit,[],false),node(1,2,call,[3,4],none,int,[]),
        decision(2,f,some(5),true,Flag,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,name([v]),[],P,A,[]),
        signature(5,f,[param(x,x,false,P)],int,[],false)],_).

factory_facts(Facts) :-
    module_facts("fn work() -> Int effects [stdio]\n  1\nend\nfn make() -> fn() -> Int effects [stdio] effects [fs]\n  work\nend\nfn run() -> Int effects [fs]\n  make()\n  false\nend\n",Facts).

test(returned_callback) :-
    factory_facts(Facts), certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"1 admitted, 0 refused")).

test(corrupt_factory_rows,[forall(member(case(Inner,Outer,Error),[
     case([], [fs],result(_,_)), case([stdio],[fs,stdio],direct_effects([fs],[fs,stdio]))])),
     throws(error(invalid_certificate(test,_,Error),_))]) :-
    factory_facts(Facts),
    selectchk(node(F,I,call,Args,E,fn([],none,int,effects([stdio])),[fs]),Facts,
              node(F,I,call,Args,E,fn([],none,int,effects(Inner)),Outer),Changed),
    certificate(Changed,_).

test(omitted_callback_result) :-
    module_facts("fn work() -> Int effects [stdio]\n  1\nend\nfn make()\n  work\nend\nfn run() -> Int\n  make()\n  false\nend\n",Facts),
    certificate(Facts,Summary), assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(invocation_effects_from_source) :-
    module_facts("fn inner() -> Int effects [stdio, fs]\n  1\nend\nfn outer(s: String) -> Int effects [net]\n  2\nend\nfn run() -> Int effects [stdio, fs]\n  inner()\n  outer(inner())\n  false\nend\n", Facts),
    findall(Effects,member(node(_,_,call,_,_,_,Effects),Facts),Rows),
    maplist(sort,Rows,Sets),
    assertion(Sets == [[fs,stdio],[],[fs,stdio]]),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"2 admitted, 1 refused")).

test(unsupported_invocation_rows, [forall(member(Row,[['...E'],[stdio,'net::IO'],[unknown]]))]) :-
    certificate([signature(1,caller,[],int,[],true),
        root(1,expr,2),node(1,2,call,[3,4],int,int,[]),
        decision(2,f,some(5),true,false,[]),node(1,3,name([f]),[],none,none,[]),
        node(1,4,int,[],none,int,[]),root(1,expr,6),node(1,6,bool,[],int,bool,[]),
        signature(5,f,[param(x,x,false,int)],int,Row,false),
        root(5,expr,7),node(5,7,int,[],int,int,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"unsupported call: 1")).

test(corrupt_invocation_effects, [forall(member(case(Arg,Admitted,Effects,Error),[
    case(int,true,[stdio],direct_effects([fs,stdio],[stdio])),
    case(int,true,[fs,net,stdio],direct_effects([fs,stdio],[fs,net,stdio])),
    case(bool,false,[fs,stdio],direct_effects([],[fs,stdio])),
    case(int,false,[],admission(_,accepted,false)),
    case(bool,true,[fs,stdio],admission(_,rejected,true))])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    certificate([signature(1,caller,[],int,[],true),
        root(1,expr,2),node(1,2,call,[3,4],int,int,Effects),
        decision(2,f,some(5),true,Admitted,[evidence(4,accepted)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,Arg,[],int,Arg,[]),
        signature(5,f,[param(x,x,false,int)],int,[stdio,fs],false)],_).

test(variadic_calls_from_source) :-
    module_facts("fn take(first: Int, more: ...String) -> Int\n  first\nend\nfn entry() -> Int\n  take()\n  take(1)\n  take(1, \"a\", \"b\")\n  take(1, \"a\", false)\n  true\nend\n", Facts),
    findall(Arity-Admitted,member(decision(_,take,some(_),Arity,Admitted,_),Facts),Decisions),
    assertion(Decisions == [false-false,true-true,true-true,true-false]),
    certificate(Facts,Summary),
    assertion(sub_string(Summary,_,_,_,"2 admitted, 2 refused")).

test(corrupt_variadic_call, [forall(member(case(Arity,Expected,Tail,Error),[
    case(false,string,[evidence(5,accepted),evidence(6,accepted)],arity(true,false)),
    case(true,adt(builtin,'List',[string]),[evidence(5,accepted),evidence(6,accepted)],arguments(f,_,_,_)),
    case(true,string,[evidence(6,accepted),evidence(5,accepted)],arguments(f,_,_,_)),
    case(true,string,[evidence(5,accepted)],arguments(f,_,_,_)),
    case(true,string,[evidence(5,accepted),evidence(6,rejected)],admission(_,rejected,true))])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    certificate([signature(1,caller,[],int,[],false),
        root(1,expr,2),node(1,2,call,[3,4,5,6],int,int,[]),
        decision(2,f,some(7),Arity,true,[evidence(4,accepted)|Tail]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,int,[],int,int,[]),
        node(1,5,string,[],string,string,[]),node(1,6,string,[],Expected,string,[]),
        signature(7,f,[param(p,x,false,int),param(q,ys,true,string)],int,[],false)],_).

test(corrupt_call, [forall(member(case(Arity,Admitted,Arg,Status,Expected,Result,Effects,Error),[
    case(true,false,int,accepted,int,string,[],admission(_,accepted,false)),
    case(true,true,bool,accepted,int,string,[],admission(_,rejected,true)),
    case(true,true,int,rejected,int,string,[],admission(_,rejected,true)),
    case(false,false,int,accepted,int,string,[],arity(true,false)),
    case(true,true,int,accepted,none,string,[],arguments(f,_,_,_)),
    case(true,true,int,accepted,int,bool,[],result(string,bool)),
    case(true,true,int,accepted,int,string,[log],direct_effects([],[log]))])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    certificate([signature(1,caller,[],string,[],true),
        root(1,expr,2),node(1,2,call,[3,4],string,Result,Effects),
        decision(2,f,some(5),Arity,Admitted,[evidence(4,Status)]),
        node(1,3,name([f]),[],none,none,[]),node(1,4,Arg,[],Expected,Arg,[]),
        signature(5,f,[param(x,x,false,int)],string,[],false)],_).

:- end_tests(certificates).
