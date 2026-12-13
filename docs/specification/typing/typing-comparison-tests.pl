:- use_module('typing-comparison.pl').
:- begin_tests(typing_comparison).

record(Entry) :-
    Entry = divergence(assignable(int,int),accepted,rejected,compiler,'lost reflexivity',
                       'https://github.com/oakcask/veln/pull/2310').

test(exact_exception) :-
    record(E), check_results([assignable(int,int)-accepted],[assignable(int,int)-rejected],[E]).

test(invalid_batch, [forall(member(case(M,C,Error), [
    case([a-accepted],[bad],invalid_row(compiler,bad)),
    case([a-accepted],[a-rejected],divergence(a,model(accepted),compiler(rejected))),
    case([a-accepted],[],missing_comparison(a)),
    case([],[a-rejected],unexpected_comparison(a)),
    case([a-accepted],[a-accepted,a-rejected],duplicate_key(compiler,a)),
    case([a-accepted,a-accepted],[],duplicate_key(model,a)),
    case([a-unmodeled],[a-rejected],unsupported_comparison(a,unmodeled,rejected))
])), throws(error(Error,_))]) :- check_results(M,C,[]).

test(changed, [throws(error(divergence(_,model(rejected),compiler(accepted)),_))]) :-
    record(E), check_results([assignable(int,int)-rejected],[assignable(int,int)-accepted],[E]).

test(resolved, [throws(error(stale_divergence(_,_,_),_))]) :-
    record(E), M = [assignable(int,int)-accepted], check_results(M,M,[E]).

test(removed_input, [throws(error(stale_divergence(_,_,_),_))]) :-
    record(E), check_results([],[],[E]).

test(duplicate, [throws(error(duplicate_key(ledger,_),_))]) :-
    record(E), check_results([],[],[E,E]).

test(bad_entry, [forall(member(Index-Value, [1-_,2-rejected,4-unknown,5-'  ',
    6-'https://github.com/oakcask/veln/issues/2310',6-'https://github.com/oakcask/veln/pull/0',
    6-'https://github.com/oakcask/veln/pull/1x'])), throws(error(invalid_divergence(_),_))]) :-
    record(E), setarg(Index,E,Value), check_results([],[],[E]).

test(missing_diagonal, [throws(error(non_reflexive(a),_))]) :-
    verify_preorder([a], []).

test(missing_transitive_edge, [throws(error(non_transitive(a,b,c),_))]) :-
    verify_preorder([a,b,c], [assignable(a,a)-accepted,assignable(b,b)-accepted,assignable(c,c)-accepted,
        assignable(a,b)-accepted,assignable(b,c)-accepted,assignable(a,c)-rejected]).

verify_preorder(Types, Rows) :-
    setup_call_cleanup(trie_new(R),
        ( typing_comparison:index_rows(model, Rows, R), check_preorder(Types,R) ),
        trie_destroy(R)).

:- end_tests(typing_comparison).
