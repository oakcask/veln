:- use_module('../typing-comparison.pl').
:- use_module('../typing-rules-export.pl').
:- use_module('../typing-model.pl').
:- use_module('../row-comparison.pl').
:- initialization(main, main).

main([Family]) :-
    set_prolog_flag(occurs_check,true),
    source_file(main(_),Here), file_directory_name(Here,Dir),
    directory_file_path(Dir,'../type-relations.pl',File),
    read_rules(File,Rules), index_rules(Rules,Index),
    expected(Family,Index,Expected), read_compiler(Lean),
    check_results(Expected,Lean,[]), length(Expected,N),
    format('Lean and Prolog agree on ~d results (~w).~n',[N,Family]).

expected(rows,Rules,Expected) :- row_results(Rules,Expected).
expected(types,Rules,Expected) :- type_results(Rules,_,Expected).
expected(admission,Rules,Expected) :-
    findall(Key-Result,(sample_input(E),flow_result(Rules,E,Key,Result)),Expected).
expected(safety,Rules,Expected) :-
    findall(synthesis(Expr)-Result,
        ( closed_expression(Expr),
          findall(T,derive(Rules,synth([],Expr,T,row([],[])),_),Outputs),
          ( Outputs == [] -> Result = none
          ; Outputs = [T] -> Result = some(T)
          ; throw(error(ambiguous_synthesis(Expr,Outputs),_)) ) ),Expected).

closed_expression(literal(T)) :- type_terms:primitive(T).
closed_expression(conditional([C],[X],Y)) :-
    maplist(type_terms:primitive,[C,X,Y]).

sample_input(evidence(Path,T,S)) :-
    member(Path,[[],[x],[y],[payload(ok),x],[x,payload(ok)],[x,x,x,x,x,x,x,x],
                 [payload(some)],[payload(ok)],[payload(err)],[payload(head)],[payload(tail)]]),
    type_terms:primitive(T), member(S,[accepted,rejected,recovery]).

flow_result(Rules,E,constraint(E,T),Result) :-
    E = evidence(_,T,_), outcome(Rules,constraint(E,T),Result).
flow_result(Rules,E,transfer(K,E,Output),accepted) :-
    member(K,[alias,destructure,match_binding,block,conditional,arm,wrapper,parameter,result,caller,
              callback(direct),callback(local),try,member(x),member(y),select(x),select(y),
              ok,err,pack(some),pack(head),pack(tail),unpack(ok),unpack(err),unpack(some),
              unpack(head),unpack(tail)]),
    findall(O,(derive(Rules,transport(K,E,O),_),type_terms:modeled_feature(O)),Outputs),
    ( Outputs == [] -> Output = none
    ; Outputs = [Output] -> true
    ; throw(error(ambiguous_transport(K,E,Outputs),_)) ).
