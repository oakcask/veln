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
