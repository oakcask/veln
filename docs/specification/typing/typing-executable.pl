:- use_module('typing-comparison.pl').
:- use_module('typing-model.pl').
:- use_module('source-variance.pl').
:- use_module('type-terms.pl').
:- use_module('typing-coverage.pl').
:- use_module('certificates.pl').
:- use_module('typing-rules-export.pl').
:- use_module('../executable-spec-source.pl').
:- use_module(library(time)).
:- initialization(main, main).

main(Args) :-
    set_prolog_flag(occurs_check, true),
    source_file(main(_), Source),
    file_directory_name(Source, Directory),
    directory_file_path(Directory, 'type-relations.pl', Path),
    ( memberchk(Args,[['--certificates'],['--coverage']]) -> Limit = 45 ; Limit = 10 ),
    % Rendering one bounded document under the alarm keeps pipe writes out
    % of alarm cleanup. Streaming individual lines here can hang on exit
    % even after the parent has received the final byte.
    ( Args == ['--rules'] ->
        call_with_time_limit(Limit, with_output_to(string(View), export_rules(Path, current_output))),
        write(View)
    ; call_with_time_limit(Limit, run(Args, Directory, Path)) ).

run(['--coverage'], Directory, Path) :- !,
    read_rules(Path,Rules), measure(Rules,exercise(Directory),Used,Missing), report_coverage(Used,Missing).
run(['--certificates'], _, Path) :- !,
    read_rules(Path, Rules), check_certificates(Rules, user_input).
run(['--compare'], Directory, Path) :- !,
    read_rules(Path, Rules), index_rules(Rules,Index), compare_compiler(Index, Directory).
run(['--check'], Directory, Path) :- !,
    read_rules(Path, Rules),
    fixtures(Directory, Rules).
run(_, _, _) :-
    writeln(user_error, 'usage: swipl -q -s docs/specification/typing/typing-executable.pl -- --check|--rules|--compare|--certificates|--coverage'),
    halt(2).

exercise(Directory,Rules) :-
    with_output_to(string(_),fixtures(Directory,Rules)),
    check_certificates(Rules,user_input).

fixtures(Directory,RawRules) :-
    index_rules(RawRules,Rules),
    directory_file_path(Directory, 'typing-fixtures/assignable', Root),
    maplist(check_group(Root, Rules), [accepted, rejected, unmodeled]),
    directory_file_path(Directory, 'typing-fixtures/bounds', Bounds),
    maplist(check_group(Bounds, Rules), [accepted, rejected]),
    directory_file_path(Directory, 'typing-fixtures/rows', Rows),
    maplist(check_group(Rows, Rules), [accepted, rejected, unmodeled]),
    directory_file_path(Directory, 'typing-fixtures/expressions', Expressions),
    maplist(check_group(Expressions, Rules), [accepted, rejected, unmodeled]).

check_group(Root, Rules, Expected) :-
    directory_file_path(Root, Expected, Directory),
    directory_files(Directory, Entries),
    delete(Entries, '.', Names), delete(Names, '..', Files), sort(Files, Sorted),
    ( Sorted == [] -> throw(error(empty_typing_fixtures(Directory), _)) ; true ),
    maplist(check_file(Directory, Rules, Expected), Sorted, Counts),
    sum_list(Counts, Total), format('~w: ~d~n', [Expected, Total]).

check_file(Directory, Rules, Expected, File, Count) :-
    directory_file_path(Directory, File, Path),
    read_spec_terms(Path, [], Terms), length(Terms, Count),
    ( Count =:= 0 -> throw(error(empty_typing_fixtures(Path), _)) ; true ),
    forall(member(line(Line, Input), Terms),
        ( fixture_outcome(Rules, Input, Actual),
          ( Actual == Expected -> true
          ; format(user_error, '~w:~d: ~q expected ~w, got ~w~n',
                [Path, Line, Input, Expected, Actual]), fail ) )).

% Declaration inputs in assignment fixtures use the same scope as facts.
fixture_outcome(Indexed,source_assignment(Decls,A,B),Actual) :- !,
    ground(Decls-A-B), maplist(type_term,[A,B]),
    setup_call_cleanup(trie_new(Scope),
        ( index_source_classes(Scope,Decls),
          ( scoped_comparable(Scope,A,B) ->
              ( once(derive_scoped(Indexed,Scope,assignable(A,B),_)) -> Actual = accepted
              ; Actual = rejected )
          ; Actual = unmodeled ) ), trie_destroy(Scope)).
fixture_outcome(Rules,Input,Actual) :- outcome(Rules,Input,Actual).
