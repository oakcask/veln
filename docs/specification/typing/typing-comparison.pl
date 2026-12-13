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

sample(T) :-
    Signal = adt(owner(demo,states),'Signal',[]),
    member(T, [Signal,singleton(Signal,'Amber'),singleton(Signal,'Green'),singleton(Signal,'Red'),
               finite_set(Signal,['Amber','Green']),finite_set(Signal,['Amber','Red']),
               finite_set(Signal,['Green','Red'])]).

sample(adt(owner(demo,states),N,[Arg])) :-
    type_terms:modeled_feature(source(N)), state_arg(Arg).

state_arg(Arg) :- State = adt(owner(demo,states),'State',[]),
    member(Arg,[State,singleton(State,'Ready'),singleton(State,'Closed')]).

model_result(Rules,A,B,exact(A,B),Result) :- outcome(Rules,exact(A,B),Result).
model_result(Rules,A,B,assignable(A,B),Result) :- outcome(Rules,assignable(A,B),Result).
model_result(Rules,A,B,Key,Result) :-
    member(Op,[join,meet]), Key =.. [Op,A,B], Goal =.. [Op,A,B,C],
    findall(C,derive(Rules,Goal,_),ProofResults), sort(ProofResults,Distinct),
    ( Distinct = [] -> Result = none
    ; Distinct = [Only], ground(Only) -> Result = some(Only)
    ; throw(error(ambiguous_bound(Key,Distinct),_)) ).

compare_compiler(Rules, Directory) :-
    directory_file_path(Directory, 'known-divergences.pl', Path),
    read_spec_terms(Path, [], Lines), maplist(line_value, Lines, Ledger),
    read_compiler(Compiler),
    setof(T, sample(T), Types),
    findall(Key-Result,
        (member(A,Types), member(B,Types), model_result(Rules,A,B,Key,Result)), Pairs),
    findall(variance(N)-V, (type_terms:modeled_feature(source(N)), derive(Rules,variance(N,V),_)), Classes),
    append(Classes,Pairs,Model),
    length(Model, Count), require(Count =:= 6405, unexpected_sample_size(Count)),
    check_results(Model, Compiler, Ledger),
    list_to_assoc(Model, Relation), check_preorder(Types, Relation), check_variance(Relation),
    maplist(check_bounds(Types,Relation), [join,meet]),
    length(Ledger, Known),
    format('Assignment and bounds: ~d comparisons, 0 unmodeled, ~d known differences; laws checked.~n',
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

check_bounds(Types, Relation, Op) :-
    forall(member(A,Types),
        require(bound(Relation,Op,A,A,some(A)), non_idempotent(Op,A))),
    forall((member(A,Types),member(B,Types),bound(Relation,Op,A,B,some(X))),
        ( require(bound(Relation,Op,B,A,some(X)), non_commutative(Op,A,B,X)),
          require((fits(Relation,Op,A,X),fits(Relation,Op,B,X)), invalid_bound(Op,A,B,X)),
          forall((member(C,Types),bound(Relation,Op,B,C,some(Y))),
              require((bound(Relation,Op,X,C,R),bound(Relation,Op,A,Y,R)),
                      non_associative(Op,A,B,C))) )).

bound(Relation,Op,A,B,Result) :- Key =.. [Op,A,B], get_assoc(Key,Relation,Result).
fits(R,join,T,U) :- get_assoc(assignable(T,U),R,accepted).
fits(R,meet,T,L) :- get_assoc(assignable(L,T),R,accepted).

check_variance(R) :-
    forall((gen_assoc(variance(N),R,V),state_arg(A),state_arg(B)),
        ( X = adt(owner(demo,states),N,[A]), Y = adt(owner(demo,states),N,[B]),
          require((argument_direction(V,R,A,B,Expected),get_assoc(assignable(X,Y),R,Expected)),
                  inconsistent_variance(V,X,Y)) )).

argument_direction(covariant,R,A,B,D) :- get_assoc(assignable(A,B),R,D).
argument_direction(contravariant,R,A,B,D) :- get_assoc(assignable(B,A),R,D).
argument_direction(invariant,R,A,B,D) :- get_assoc(exact(A,B),R,D).
argument_direction(irrelevant,_,_,_,accepted).

decision(V) :- memberchk(V,[covariant,contravariant,invariant,irrelevant]).
decision(none).
decision(some(T)) :- type_terms:type_term(T).
decision(accepted).
decision(rejected).

ledger_entry(Entry, Key-outcomes(M,C)) :-
    require((ground(Entry), Entry = divergence(Key,M,C,Class,Reason,Tracking),
             decision(M), decision(C), M \== C, memberchk(Class,[model,compiler,ambiguous]),
             atom(Reason), normalize_space(atom(Text), Reason), Text \== '',
             atom(Tracking), atom_concat('https://github.com/oakcask/veln/pull/', Number, Tracking),
             atom_codes(Number, [D|Ds]), between(0'1,0'9,D), maplist(between(0'0,0'9),Ds)),
            invalid_divergence(Entry)).
