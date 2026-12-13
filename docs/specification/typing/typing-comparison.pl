:- module(typing_comparison, [compare_compiler/2, check_results/3, check_preorder/2]).
:- use_module('../executable-spec-source.pl').
:- use_module('typing-model.pl').
:- use_module(library(assoc)).
line_value(line(_,Term),Term).

% Enumerate independently of the compiler stream. A lost or repeated row
% must not turn a partial comparison into a successful run.
sample(T) :-
    State = adt(owner(demo,states),'State',[]),
    member(Base, [int,string,unit,State,singleton(State,'Ready'),singleton(State,'Closed')]),
    Option = adt(builtin,'Option',[Base]),
    member(T, [Base,Option,adt(builtin,'Option',[Option])]).

compare_compiler(Rules, Directory) :-
    directory_file_path(Directory, 'known-divergences.pl', Path),
    read_spec_terms(Path, [], Lines), maplist(line_value, Lines, Ledger),
    read_compiler(Compiler),
    setof(T, sample(T), Types),
    findall(assignable(A,B)-Result,
        (member(A,Types), member(B,Types), outcome(Rules,assignable(A,B),Result)), Model),
    length(Model, Count), require(Count =:= 324, unexpected_sample_size(Count)),
    check_results(Model, Compiler, Ledger),
    list_to_assoc(Model, Relation), check_preorder(Types, Relation),
    length(Ledger, Known),
    format('Assignment: ~d pairs, 0 unmodeled, ~d known differences; reflexive and transitive.~n',
           [Count, Known]).

read_compiler(Rows) :-
    read_term(user_input, Term, [syntax_errors(error),quasi_quotations([])]),
    ( Term == end_of_file, at_end_of_stream(user_input) -> Rows = []
    ; ground(Term), Term = compiler(Key,Result) ->
        Rows = [Key-Result|Rest], read_compiler(Rest)
    ; throw(error(invalid_compiler_row(Term), _)) ).

require(Condition, Failure) :- ( call(Condition) -> true ; throw(error(Failure, _)) ).

check_preorder(Types, Relation) :-
    forall(member(T,Types),
        require(get_assoc(assignable(T,T),Relation,accepted), non_reflexive(T))),
    forall((gen_assoc(assignable(A,B),Relation,accepted), member(C,Types),
            get_assoc(assignable(B,C),Relation,accepted)),
        require(get_assoc(assignable(A,C),Relation,accepted), non_transitive(A,B,C))).

check_results(Model, Compiler, Ledger) :-
    unique_index(model, Model, Expected),
    unique_index(compiler, Compiler, Actual),
    maplist(ledger_entry, Ledger, Recorded),
    unique_index(ledger, Recorded, Exceptions),
    forall(gen_assoc(Key, Expected, M),
        ( require(get_assoc(Key,Actual,C), missing_comparison(Key)),
          require((decision(M),decision(C)), unsupported_comparison(Key,M,C)),
          ( M == C -> true
          ; require(get_assoc(Key,Exceptions,outcomes(M,C)), divergence(Key,model(M),compiler(C))) ) )),
    forall(gen_assoc(Key,Actual,_), require(get_assoc(Key,Expected,_), unexpected_comparison(Key))),
    forall(gen_assoc(Key,Exceptions,outcomes(M,C)),
        require((get_assoc(Key,Expected,M),get_assoc(Key,Actual,C)), stale_divergence(Key,M,C))).

unique_index(Source, Pairs, Index) :-
    keysort(Pairs, Sorted),
    ( append(_, [Key-_,Key-_|_], Sorted) -> throw(error(duplicate_key(Source,Key), _))
    ; ord_list_to_assoc(Sorted, Index) ).

decision(accepted).
decision(rejected).

ledger_entry(Entry, Key-outcomes(M,C)) :-
    require((ground(Entry), Entry = divergence(Key,M,C,Class,Reason,Tracking),
             decision(M), decision(C), M \== C, memberchk(Class,[model,compiler,ambiguous]),
             atom(Reason), normalize_space(atom(Text), Reason), Text \== '',
             atom(Tracking), atom_concat('https://github.com/oakcask/veln/pull/', Number, Tracking),
             atom_codes(Number, [D|Ds]), between(0'1,0'9,D), maplist(between(0'0,0'9),Ds)),
            invalid_divergence(Entry)).
