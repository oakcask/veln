:- module(typing_comparison, [compare_compiler/2, check_results/3, check_preorder/2, type_results/3, read_compiler/1]).
:- use_module('../executable-spec-source.pl').
:- use_module('typing-model.pl').
:- use_module('row-comparison.pl').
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

sample(fn(Params,Rest,Result,row([],[]))) :-
    state_arg(Result),
    ( Params=[], Rest=none
    ; state_arg(Input), member(Params-Rest, [[Input]-none,[]-some(Input)]) ).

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

type_results(Rules,Types,Results) :-
    setof(T, sample(T), Types),
    findall(Key-Result,
        (member(A,Types), member(B,Types), model_result(Rules,A,B,Key,Result)), Pairs),
    findall(variance(N)-V, (type_terms:modeled_feature(source(N)), derive(Rules,variance(N,V),_)), Classes),
    append(Classes,Pairs,Results).

compare_compiler(Rules, Directory) :-
    directory_file_path(Directory, 'known-divergences.pl', Path),
    read_spec_terms(Path, [], Lines), maplist(line_value, Lines, Ledger),
    read_compiler(Compiler),
    type_results(Rules,Types,TypeResults),
    row_results(Rules,Rows), append(TypeResults,Rows,Model),
    length(Model, Count), require(Count =:= 17245, unexpected_sample_size(Count)),
    with_results(Model, Compiler, Ledger, check_laws(Types)),
    length(Ledger, Known),
    format('Types and effect rows: ~d comparisons, 0 unmodeled, ~d known differences; laws checked.~n',
           [Count, Known]).

read_compiler(Rows) :-
    read_term(user_input, Term, [syntax_errors(error),quasi_quotations([])]),
    ( Term == end_of_file, at_end_of_stream(user_input) -> Rows = []
    ; ground(Term), Term = compiler(Key,Result) ->
        Rows = [Key-Result|Rest], read_compiler(Rest)
    ; throw(error(invalid_compiler_row(Term), _)) ).

require(Condition, Failure) :- ( call(Condition) -> true ; throw(error(Failure, _)) ).

check_laws(Types, Relation) :-
    check_preorder(Types, Relation), check_variance(Relation), check_row_laws(Relation),
    maplist(check_bounds(Types,Relation), [join,meet]).

check_preorder(Types, Relation) :-
    forall(member(T,Types),
        require(trie_lookup(Relation,assignable(T,T),accepted), non_reflexive(T))),
    forall((member(A,Types),member(B,Types),trie_lookup(Relation,assignable(A,B),accepted),
            member(C,Types),
            trie_lookup(Relation,assignable(B,C),accepted)),
        require(trie_lookup(Relation,assignable(A,C),accepted), non_transitive(A,B,C))).

check_results(Model, Compiler, Ledger) :- with_results(Model, Compiler, Ledger, no_laws).
no_laws(_).

% Keep occurs checking enabled without repeatedly traversing list tails
% to build a balanced tree. The same model index serves every law.
with_results(Model, Compiler, Ledger, Laws) :-
    maplist(ledger_entry, Ledger, Recorded),
    setup_call_cleanup(
        maplist(trie_new, [Expected,Actual,Exceptions]),
        ( index_rows(model, Model, Expected),
          index_rows(compiler, Compiler, Actual),
          index_rows(ledger, Recorded, Exceptions),
          check_indexes(Model, Compiler, Recorded, Expected, Actual, Exceptions),
          call(Laws, Expected) ),
        maplist(trie_destroy, [Expected,Actual,Exceptions])).

index_rows(Source, Rows, Index) :-
    forall(member(Row, Rows),
        ( require((ground(Row), Row = Key-Value), invalid_row(Source,Row)),
          ( trie_lookup(Index,Key,_) -> throw(error(duplicate_key(Source,Key), _))
          ; trie_insert(Index,Key,Value) ) )).

check_indexes(Model, Compiler, Recorded, Expected, Actual, Exceptions) :-
    forall(member(Key-M, Model),
        ( require(trie_lookup(Actual,Key,C), missing_comparison(Key)),
          require((decision(M),decision(C)), unsupported_comparison(Key,M,C)),
          ( M == C -> true
          ; require(trie_lookup(Exceptions,Key,outcomes(M,C)), divergence(Key,model(M),compiler(C))) ) )),
    forall(member(Key-_, Compiler), require(trie_lookup(Expected,Key,_), unexpected_comparison(Key))),
    forall(member(Key-outcomes(M,C), Recorded),
        require((trie_lookup(Expected,Key,M),trie_lookup(Actual,Key,C)), stale_divergence(Key,M,C))).

check_bounds(Types, Relation, Op) :-
    forall(member(A,Types),
        require(bound(Relation,Op,A,A,some(A)), non_idempotent(Op,A))),
    forall((member(A,Types),member(B,Types),bound(Relation,Op,A,B,some(X))),
        ( require(bound(Relation,Op,B,A,some(X)), non_commutative(Op,A,B,X)),
          require((fits(Relation,Op,A,X),fits(Relation,Op,B,X)), invalid_bound(Op,A,B,X)),
          forall((member(C,Types),bound(Relation,Op,B,C,some(Y))),
              require((bound(Relation,Op,X,C,R),bound(Relation,Op,A,Y,R)),
                      non_associative(Op,A,B,C))) )).

bound(Relation,Op,A,B,Result) :- Key =.. [Op,A,B], trie_lookup(Relation,Key,Result).
fits(R,join,T,U) :- trie_lookup(R,assignable(T,U),accepted).
fits(R,meet,T,L) :- trie_lookup(R,assignable(L,T),accepted).

check_variance(R) :-
    forall((type_terms:modeled_feature(source(N)),trie_lookup(R,variance(N),V),state_arg(A),state_arg(B)),
        ( X = adt(owner(demo,states),N,[A]), Y = adt(owner(demo,states),N,[B]),
          require((argument_direction(V,R,A,B,Expected),trie_lookup(R,assignable(X,Y),Expected)),
                  inconsistent_variance(V,X,Y)) )).

argument_direction(covariant,R,A,B,D) :- trie_lookup(R,assignable(A,B),D).
argument_direction(contravariant,R,A,B,D) :- trie_lookup(R,assignable(B,A),D).
argument_direction(invariant,R,A,B,D) :- trie_lookup(R,exact(A,B),D).
argument_direction(irrelevant,_,_,_,accepted).

decision(V) :- memberchk(V,[covariant,contravariant,invariant,irrelevant]).
decision(row(L,T)) :- caller_row(row(L,T)).
decision(checked(S,I)) :- caller_row(S), caller_row(I).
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
