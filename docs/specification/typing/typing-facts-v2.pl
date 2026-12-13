% Wire vocabulary for typing_facts(2). Add a new version for a changed shape.
:- module(typing_facts_v2, [read_header/1, read_fact/2, fold_corpus/5]).
:- meta_predicate fold_corpus(+,3,+,-,-).

read_header(Stream) :-
    read_term(Stream, Header, []),
    ( Header == typing_facts(2) -> true
    ; throw(error(domain_error(typing_facts_version, Header),
                  'Select the matching reader before interpreting typing facts')) ).

read_fact(Stream, Fact) :-
    read_term(Stream, Term, []),
    ( ground(Term), acyclic_term(Term), Term = fact(Value), once(valid(Value)) -> Fact = Value
    ; throw(error(domain_error(typing_facts_v2, Term),
                  'Correct the serializer or bump the version and add a corresponding reader')) ).

valid(case(Path)) :- atom(Path).
valid(source(Path, Diagnostics)) :- atom(Path), uint(Diagnostics).
valid(invalid_utf8(Path)) :- atom(Path).
valid(end_source).
valid(end_corpus(Cases, Sources)) :- uint(Cases), uint(Sources).
valid(signature(Id, Name, Params, Return, Effects, Failed)) :-
    uint(Id), atom(Name), maplist(param, Params), optional(Return), atoms(Effects), boolean(Failed).
valid(root(Owner, Form, Id)) :- uint(Owner), root_form(Form), uint(Id).
valid(node(Owner, Id, Form, Children, Expected, Actual, Effects)) :-
    uint(Owner), uint(Id), form(Form), maplist(uint, Children),
    optional(Expected), optional(Actual), atoms(Effects).
valid(instance(Id, Types, Rows, Return)) :-
    uint(Id), maplist(type, Types), maplist(row, Rows), type(Return).
valid(decision(Id, Target, Arity, Admitted, Evidence)) :-
    uint(Id), atom(Target), boolean(Arity), boolean(Admitted), maplist(evidence, Evidence).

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

% Boundaries and totals are checked even if the consumer ignores a fact.
fold_corpus(Stream, Step, Initial, Final, Totals) :-
    read_header(Stream),
    ( consume(Stream, Step, outside, totals(0,0,0), Totals, Initial, Final) -> true
    ; throw(error(invalid_corpus, 'Check source boundaries and counts in --corpus output')) ).

consume(Stream, Step, Scope, totals(C,S,N), Totals, State, Final) :-
    read_fact(Stream, Fact),
    ( Fact = end_corpus(C,S) ->
        Scope == outside, C > 0, S > 0, N > 0,
        read_term(Stream,Tail,[]), Tail == end_of_file, at_end_of_stream(Stream),
        Totals = totals(C,S,N), Final = State
    ; ( Fact = case(_) -> Scope == outside, Next = outside, C1 is C+1, S1 = S, N1 = N
      ; Fact = source(_,_) -> Scope == outside, Next = inside, C1 = C, S1 is S+1, N1 = N
      ; Fact = invalid_utf8(_) -> Scope == outside, Next = outside, C1 = C, S1 is S+1, N1 = N
      ; Scope == inside, C1 = C, S1 = S,
        ( Fact == end_source -> Next = outside ; Next = inside ),
        ( Fact = node(_,_,_,_,_,_,_) -> N1 is N+1 ; N1 = N ) ),
      once(call(Step,Fact,State,Updated)),
      consume(Stream,Step,Next,totals(C1,S1,N1),Totals,Updated,Final) ).
