:- use_module('typing-facts-v1.pl').
:- use_module(library(plunit)).
:- use_module(library(process)).

:- begin_tests(typing_facts).

test(version, [throws(error(domain_error(typing_facts_version,_),_))]) :-
    setup_call_cleanup(open_string("typing_facts(2).", S), read_header(S), close(S)).

test(bad_fact, [forall(member(Text, ["fact(node(1,2,int,[],int,int)).",
        "fact(node(1,2,int,[],int,int,[],unexpected)).", "fact(node(1,2,int,[],int,_,[])).",
        "fact(signature(1,f,[],int,false,[])).", "fact(instance(1,[],[],none)).",
        "fact(decision(2,f,true,true,[evidence(3,unknown)])).", ":- halt.", ""])),
        throws(error(domain_error(typing_facts_v1,_),_))]) :-
    setup_call_cleanup(open_string(Text,S), read_fact(S,_), close(S)).

test(escaped_atoms) :-
    setup_call_cleanup(open_string("fact(source('a\\'b\\\\c\\xa\\λ',1)).", S),
                       read_fact(S,source('a\'b\\c\nλ',1)), close(S)).

test(module_round_trip) :-
    process_create('target/debug/veln-repo-typing-oracle', ['--facts'],
                   [stdin(pipe(In)), stdout(pipe(Out)), process(Pid)]),
    setup_call_cleanup(true,
        ( setup_call_cleanup(true, write(In, "fn id<T>(x: T) -> T\n  x\nend\nfn use_id() -> Int\n  let n: Int = id<Int>(1)\n  n\nend\nfn invalid() -> String\n  id<Int>(\"bad\")\nend\n"), close(In)),
          read_header(Out),
          maplist(read_fact(Out), [source('stdin.veln',0),
            signature(F,id,[param(x,false,T)],T,[],false), root(F,expr,X),
            node(F,X,name([x]),[],T,T,[]),
            signature(G,use_id,[],int,[],false), root(G,let(binding(n),some('Int')),C),
            node(G,C,call,[A,I],int,int,[]), decision(C,id,true,true,[evidence(I,accepted)]),
            node(G,A,apply(['Int']),[D],none,none,[]), instance(A,[int],[],int),
            node(G,D,name([id]),[],none,none,[]), node(G,I,int,[],int,int,[]),
            root(G,expr,N), node(G,N,name([n]),[],int,int,[]),
            signature(H,invalid,[],string,[],true), root(H,expr,R),
            node(H,R,call,[B,J],string,int,[]), decision(R,id,true,false,[evidence(J,accepted)]),
            node(H,B,apply(['Int']),[E],none,none,[]), node(H,E,name([id]),[],none,none,[]),
            node(H,J,string,[],int,string,[]), end_source]),
          T = rigid(_,'T'), read_term(Out,end_of_file,[]) ),
        (close(Out), process_wait(Pid,exit(0)))).

:- end_tests(typing_facts).

% Validate a stream one term at a time. Do not load compiler output as clauses.
check_corpus :-
    read_header(user_input),
    consume(outside, 0, 0, 0), !.
check_corpus :- throw(error(invalid_corpus, 'Check source boundaries and counts in --corpus output')).

consume(State, Cases, Sources, Nodes) :-
    read_fact(user_input, Fact),
    ( Fact = end_corpus(Cases, Sources) ->
        State == outside, Cases > 0, Sources > 0, Nodes > 0,
        read_term(user_input, Tail, []), Tail == end_of_file, at_end_of_stream(user_input),
        format('Validated typing_facts(1): ~d cases, ~d sources, ~d expressions.~n', [Cases,Sources,Nodes])
    ; Fact = case(_) -> State == outside, N is Cases+1, consume(outside,N,Sources,Nodes)
    ; Fact = source(Path,_) -> State == outside, N is Sources+1, consume(inside(Path),Cases,N,Nodes)
    ; Fact = invalid_utf8(_) -> State == outside, N is Sources+1, consume(outside,Cases,N,Nodes)
    ; Fact == end_source -> State = inside(_), consume(outside,Cases,Sources,Nodes)
    ; State = inside(_),
      ( Fact = node(_,_,_,_,_,_,_) -> N is Nodes+1 ; N = Nodes ),
      consume(State,Cases,Sources,N) ).
