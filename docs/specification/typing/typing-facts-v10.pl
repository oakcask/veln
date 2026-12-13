% Wire vocabulary for typing_facts(10). Add a new version for a changed shape.
:- module(typing_facts_v10, [read_header/1, read_fact/2, fold_corpus/5]).
:- meta_predicate fold_corpus(+,3,+,-,-).

read_header(Stream) :-
    read_term(Stream, Header, []),
    ( Header == typing_facts(10) -> true
    ; throw(error(domain_error(typing_facts_version, Header),
                  'Select the matching reader before interpreting typing facts')) ).

read_fact(Stream, Fact) :-
    read_term(Stream, Term, []),
    ( ground(Term), acyclic_term(Term), Term = fact(Value), once(valid(Value)) -> Fact = Value
    ; throw(error(domain_error(typing_facts_v10, Term),
                  'Correct the serializer or bump the version and add a corresponding reader')) ).

valid(case(Path)) :- atom(Path).
valid(source(Path, Diagnostics)) :- atom(Path), uint(Diagnostics).
valid(invalid_utf8(Path)) :- atom(Path).
valid(end_source).
valid(end_corpus(Cases, Sources)) :- uint(Cases), uint(Sources).
valid(signature(Id, Name, Params, Return, Effects, Failed)) :-
    uint(Id), atom(Name), maplist(param, Params), optional(Return), atoms(Effects), boolean(Failed).
valid(binders(Id, Names, Effect)) :-
    uint(Id), atoms(Names), ( Effect = some(E) -> atom(E) ; Effect == none, Names \== [] ).
valid(omitted(Id,Params,Result)) :-
    uint(Id), atoms(Params), boolean(Result), ( Result == true -> true ; Params \== [] ),
    sort(Params,Unique), same_length(Unique,Params).
valid(deferred(Id)) :- uint(Id).
valid(root(Owner, Form, Id)) :- uint(Owner), root_form(Form), uint(Id).
valid(node(Owner, Id, Form, Children, Expected, Actual, Effects)) :-
    uint(Owner), uint(Id), form(Form), maplist(uint, Children),
    optional(Expected), optional(Actual), atoms(Effects).
valid(arm(Match, Result, Pattern)) :- uint(Match), uint(Result), pattern(Pattern).
valid(decompose(Id, Annotated, Pattern)) :- uint(Id), boolean(Annotated), pattern(Pattern).
valid(helper(Id, Name)) :- uint(Id), atom(Name), Name \= ''.
valid(reference(Id, Declaration)) :- uint(Id), uint(Declaration).
valid(value_instance(Id, Types, Callable)) :-
    uint(Id), maplist(type, Types), Callable = fn(_,_,_,_), type(Callable).
valid(instance(Id, Types, Rows, Return)) :-
    uint(Id), maplist(type, Types), maplist(row, Rows), type(Return).
valid(decision(Id, Target, Declaration, Arity, Admitted, Evidence)) :-
    uint(Id), atom(Target), declaration(Declaration), boolean(Arity), boolean(Admitted), maplist(evidence, Evidence).

pattern(binding(Key,Name)) :- atom(Key), atom(Name).
pattern(fields(Fields)) :- maplist(pattern_field,Fields).
pattern(variant(Path,Args)) :- atoms(Path), maplist(pattern,Args).
pattern(Kind) :- memberchk(Kind,[wildcard,int,bool,float,string,unit]).
pattern_field(Label-P) :- atom(Label), pattern(P).

declaration(none).
declaration(prelude).
declaration(some(Id)) :- uint(Id).
uint(N) :- integer(N), N >= 0.
boolean(B) :- memberchk(B, [false,true]).
atoms(Names) :- maplist(atom, Names).
param(param(Key, Name, Rest, T)) :- atom(Key), atom(Name), boolean(Rest), optional(T).
row(bind(Name, Labels)) :- atom(Name), atoms(Labels).
evidence(evidence(Id,S)) :- uint(Id), memberchk(S, [accepted,rejected,recovery]).
root_form(expr).
root_form(let(Target, Annotation)) :- target(Target), annotation(Annotation).
target(pattern).
target(binding(Key, Name)) :- atom(Key), atom(Name).
annotation(none).
annotation(some(T)) :- atom(T).
form(K) :- memberchk(K, [missing,hole,string,int,float,bool,unit,call,handle,decode,encode,
                         validate,try,dict,vec,match,if,begin,branch]).
form(local(Key, Name)) :- atom(Key), atom(Name).
form(name(Path)) :- atoms(Path).
form(apply(Types)) :- atoms(Types).
form(perform(Path, Op)) :- atoms(Path), atom(Op).
form(field(Name)) :- atom(Name).
form(record(Names)) :- atoms(Names).
form(prefix(Op)) :- atom(Op).
form(binary(Op)) :- atom(Op).

optional(none).
optional(T) :- type(T).
type(T) :- memberchk(T, [int,string,bool,float,unit]).
type(rigid(Id, Name)) :- atom(Id), atom(Name).
type(adt(Owner, Name, Args)) :- owner(Owner), atom(Name), maplist(type, Args).
type(singleton(Base, Variant)) :- type(Base), atom(Variant).
type(finite_set(Base, Variants)) :- type(Base), atoms(Variants).
type(unresolved(Base, Variants, Others)) :- type(Base), atoms(Variants), maplist(alternative, Others).
type(record(Fields)) :- maplist(field, Fields).
type(fn(Params, Rest, Return, effects(Labels))) :-
    maplist(type, Params), rest(Rest), type(Return), atoms(Labels).
owner(builtin).
owner(resolved(Id)) :- atom(Id).
field(Name-T) :- atom(Name), type(T).
alternative(alternative(Name, Args, Variant)) :- atom(Name), maplist(type, Args), atom(Variant).
rest(none).
rest(some(T)) :- type(T).

% Hold at most one source so forward references and child observations are
% available together. Only the outer loop accepts file and case boundaries.
fold_corpus(Stream, Step, Initial, Final, Totals) :-
    read_header(Stream),
    ( consume(Stream, Step, totals(0,0,0), Totals, Initial, Final) -> true
    ; throw(error(invalid_corpus, 'Check source boundaries and counts in --corpus output')) ).

consume(Stream, Step, totals(C,S,N), Totals, State, Final) :-
    read_fact(Stream, Fact),
    ( Fact = end_corpus(C,S) ->
        C > 0, S > 0, N > 0,
        read_term(Stream,Tail,[]), Tail == end_of_file, at_end_of_stream(Stream),
        Totals = totals(C,S,N), Final = State
    ; ( Fact = case(_) -> C1 is C+1, S1 = S, N1 = N, Updated = State
      ; Fact = invalid_utf8(_) -> C1 = C, S1 is S+1, N1 = N, Updated = State
      ; Fact = source(Path,_) -> C1 = C, S1 is S+1,
        read_source(Stream,Facts,N,N1),
        once(call(Step,source(Path,Facts),State,Updated)) ),
      consume(Stream,Step,totals(C1,S1,N1),Totals,Updated,Final) ).

read_source(Stream,Facts,N,Total) :-
    read_fact(Stream,Fact),
    ( Fact == end_source -> Facts = [], Total = N
    ; functor(Fact,Kind,_), memberchk(Kind,[node,root,deferred,signature,binders,omitted,arm,decompose,decision,instance,helper,reference,value_instance]),
      ( Kind == node -> Next is N+1 ; Next = N ),
      Facts = [Fact|Rest], read_source(Stream,Rest,Next,Total) ).
