% Wire vocabulary for typing_facts(1). Add a new version for a changed shape.
:- module(typing_facts_v1, [read_header/1, read_fact/2]).

read_header(Stream) :-
    read_term(Stream, Header, []),
    ( Header == typing_facts(1) -> true
    ; throw(error(domain_error(typing_facts_version, Header),
                  'Select the matching reader before interpreting typing facts')) ).

read_fact(Stream, Fact) :-
    read_term(Stream, Term, []),
    ( ground(Term), acyclic_term(Term), Term = fact(Value), once(valid(Value)) -> Fact = Value
    ; throw(error(domain_error(typing_facts_v1, Term),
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
param(param(Name, Rest, T)) :- atom(Name), boolean(Rest), optional(T).
row(bind(Name, Labels)) :- atom(Name), atoms(Labels).
evidence(evidence(Id,S)) :- uint(Id), memberchk(S, [accepted,rejected,recovery]).
root_form(expr).
root_form(let(Target, Annotation)) :- target(Target), annotation(Annotation).
target(pattern).
target(binding(Name)) :- atom(Name).
annotation(none).
annotation(some(T)) :- atom(T).
form(K) :- memberchk(K, [missing,hole,string,int,float,bool,unit,call,handle,decode,encode,
                         validate,try,dict,vec,match,if,begin,branch]).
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
