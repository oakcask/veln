:- module(typing_coverage, [measure/4, record_proof/2, report_coverage/2]).
:- use_module(library(ordsets)).
:- meta_predicate measure(+,1,-,-).

% One bounded set per run. Only completed derivations reach this boundary;
% speculative premises of a failed rule do not enter the set.
measure(Rules, Run, Used, Missing) :-
    setup_call_cleanup(trie_new(Seen),
        ( once(call(Run,tracked(Rules,Seen))),
          findall(Id,trie_gen(Seen,Id,true),Ids), sort(Ids,Used) ),
        trie_destroy(Seen)),
    findall(Id,member(rule(Id,_,_),Rules),All), sort(All,Sorted),
    ord_subtract(Sorted,Used,Missing).

record_proof(_,input).
record_proof(Seen,proof(Id,Children)) :-
    trie_update(Seen,Id,true), maplist(record_proof(Seen),Children).

report_coverage(Used,Missing) :-
    length(Used,N), length(Missing,M), Total is N+M,
    format('~n### Typing rule coverage~n~n~d/~d rule IDs exercised by fixtures and certificate checks.~n',[N,Total]),
    ( Missing == [] -> true
    ; format('~nNot exercised (~d). Check these IDs in the rule view when extending fixtures:~n~n',[M]),
      forall(member(Id,Missing), format('- `~w`~n',[Id])) ).
