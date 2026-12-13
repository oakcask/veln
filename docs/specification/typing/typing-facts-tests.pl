:- use_module('typing-facts-v2.pl').
:- use_module(library(plunit)).
:- use_module(library(process)).

:- begin_tests(typing_facts).

test(version, [throws(error(domain_error(typing_facts_version,_),_))]) :-
    setup_call_cleanup(open_string("typing_facts(1).", S), read_header(S), close(S)).

test(bad_fact, [forall(member(Text, ["fact(node(1,2,int,[],int,int)).",
        "fact(node(1,2,int,[],int,int,[],unexpected)).", "fact(node(1,2,int,[],int,_,[])).",
        "fact(signature(1,f,[],int,false,[])).", "fact(signature(1,f,[param(x,false,int)],int,[],false)).",
        "fact(root(1,let(binding(i),none),2)).", "fact(instance(1,[],[],none)).",
        "fact(decision(2,f,true,true,[evidence(3,unknown)])).", ":- halt.", ""])),
        throws(error(domain_error(typing_facts_v2,_),_))]) :-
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
            signature(F,id,[param(P,x,false,T)],T,[],false), root(F,expr,X),
            node(F,X,local(P,x),[],T,T,[]),
            signature(G,use_id,[],int,[],false), root(G,let(binding(L,n),some('Int')),C),
            node(G,C,call,[A,I],int,int,[]), decision(C,id,true,true,[evidence(I,accepted)]),
            node(G,A,apply(['Int']),[D],none,none,[]), instance(A,[int],[],int),
            node(G,D,name([id]),[],none,none,[]), node(G,I,int,[],int,int,[]),
            root(G,expr,N), node(G,N,local(L,n),[],int,int,[]),
            signature(H,invalid,[],string,[],true), root(H,expr,R),
            node(H,R,call,[B,J],string,int,[]), decision(R,id,true,false,[evidence(J,accepted)]),
            node(H,B,apply(['Int']),[E],none,none,[]), node(H,E,name([id]),[],none,none,[]),
            node(H,J,string,[],int,string,[]), end_source]),
          T = rigid(_,'T'), read_term(Out,end_of_file,[]) ),
        (close(Out), process_wait(Pid,exit(0)))).

:- end_tests(typing_facts).

:- use_module('certificates.pl').
:- use_module('typing-model.pl').
:- use_module('typing-rules-export.pl').
:- begin_tests(certificates).

rules(Rules) :-
    source_file(typing_model:derive(_,_,_),File), file_directory_name(File,Dir),
    directory_file_path(Dir,'type-relations.pl',Path), read_rules(Path,Rules).

test(synthesis_without_observations) :-
    rules(Rules), findall(K-T,derive(Rules,synth([],literal(K),T,row([],[])),_),Answers),
    msort(Answers,Sorted),
    assertion(Sorted == [bool-bool,float-float,int-int,string-string,unit-unit]).

certificate(Facts, Summary) :-
    rules(Rules),
    append([case(sample),source(test,0)|Facts],[end_source,end_corpus(1,1)],Values),
    with_output_to(string(Text), (writeln('typing_facts(2).'),
        forall(member(V,Values),format('fact(~q).~n',[V])))),
    setup_call_cleanup(open_string(Text,S),
        with_output_to(string(Summary),check_certificates(Rules,S)), close(S)).

test(coverage) :-
    certificate([signature(1,f,[],string,[],true),
        root(1,let(binding(k,i),some('Int')),2), node(1,2,int,[],int,int,[]),
        root(1,expr,3),node(1,3,bool,[],string,bool,[]),
        node(4,5,vec,[6],none,none,[]), node(4,6,int,[],none,none,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"2/4 expressions checked (50.00%)")),
    assertion(sub_string(Summary,_,_,_,"1 unsupported, 1 without a synthesized type")).

test(corrupt, [forall(member(Failed-Node-Error,[
    true-node(1,2,int,[],int,bool,[])-synthesis(int,bool),
    false-node(1,2,int,[],int,int,[log])-invalid_leaf(int,[],[log]),
    false-node(1,2,int,[4],int,int,[])-invalid_leaf(int,[4],[]),
    false-node(1,2,string,[],int,string,[])-root(string,int,rejected,failed(false)),
    false-node(1,3,int,[],int,int,[])-missing_root_node])),
    throws(error(invalid_certificate(test,2,Error),_))]) :-
    certificate([signature(1,f,[],int,[],Failed),root(1,expr,2),Node],_).

test(local_keys) :-
    certificate([signature(1,f,[param(p,x,false,int)],string,[],true),
        root(1,let(binding(old,y),none),2), node(1,2,local(p,x),[],none,int,[]),
        root(1,let(binding(new,y),some('String')),3), node(1,3,int,[],string,int,[]),
        node(1,4,local(old,y),[],none,int,[]),
        root(1,expr,5),node(1,5,local(new,y),[],string,string,[]),
        signature(6,g,[param(q,x,false,none),param(r,z,true,int)],unit,[],true),
        node(6,7,local(old,y),[],none,int,[]), node(6,8,local(q,x),[],none,int,[]),
        node(6,9,local(r,z),[],none,int,[])],Summary),
    assertion(sub_string(Summary,_,_,_,"4/7 expressions checked")),
    assertion(sub_string(Summary,_,_,_,"1 without a declaration, 1 without a binding type")),
    assertion(sub_string(Summary,_,_,_,"unsupported local: 1")).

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

:- end_tests(certificates).
