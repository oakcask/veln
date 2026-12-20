:- module(divisor_type_evidence, [index_divisor_evidence/2, divisor_operand_evidence/7]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

% These facts describe written types and source paths, not the compiler's
% synthesized types. Index every source once; visiting a projection must not
% scan a whole record or rederive the type of its sibling fields.
index_divisor_evidence(I,signature(F,_,Params,_,_,_)) :- !, index_parameters(I,F,Params).
index_divisor_evidence(I,handler_clause(F,_,_,Params,_,_)) :- !, index_parameters(I,F,Params).
index_divisor_evidence(I,root(F,let(binding(K,_),Annotation),Id)) :- !,
    ( Annotation == none -> Written = false ; Written = true ),
    trie_insert(I,divisor_binding(K),root(F,Id,Written)).
index_divisor_evidence(I,decompose(Id,Written,Pattern)) :- !,
    index_binding(I,Id,Written,Pattern,[]).
index_divisor_evidence(I,node(_,Id,record(Labels),Children,_,_,_)) :- !,
    ( same_length(Labels,Children) -> maplist(index_field(I,Id),Labels,Children) ; true ).
index_divisor_evidence(_, _).

index_parameters(I,F,Params) :-
    % Scope validation owns the duplicate-parameter diagnostic.
    forall(member(param(K,_,_,Type),Params),
           ( trie_lookup(I,divisor_parameter(F,K),_) -> true
           ; trie_insert(I,divisor_parameter(F,K),Type) )).

index_binding(I,Id,Written,binding(K,_),Steps) :- !,
    reverse(Steps,Path), trie_insert(I,divisor_binding(K),local(Id,Written,Path)).
index_binding(I,Id,Written,fields(Fields),Steps) :- !,
    forall(member(Label-Pattern,Fields),index_binding(I,Id,Written,Pattern,[Label|Steps])).
index_binding(_,_,_,_,_).

index_field(I,Id,Label,Child) :-
    ( trie_lookup(I,divisor_field(Id,Label),_) -> trie_update(I,divisor_field(Id,Label),ambiguous)
    ; trie_insert(I,divisor_field(Id,Label),child(Child)) ).

divisor_operand_evidence(Rules,I,Path,F,L,R,Evidence) :-
    type_evidence(Rules,I,Path,F,L,[],Left),
    type_evidence(Rules,I,Path,F,R,[],Right),
    ( Left == known(int), Right == known(int) -> Evidence = int_operands
    ; ( disqualifies_int(Left) ; disqualifies_int(Right) ) -> Evidence = blocked(Left,Right)
    ; Evidence = unknown ).

disqualifies_int(known(T)) :- T \== int.
disqualifies_int(no_result).
disqualifies_int(conflict).

% Retain four different answers: a known type, a proved ill-typed computation
% with no result, conflicting branch results, and a path outside our evidence.
% In particular, an unknown arm cannot stand in for a proved ill-typed arm.
type_evidence(Rules,I,Path,F,Id,Fields,Evidence) :-
    Key = divisor_type(F,Id,Fields),
    ( trie_lookup(I,Key,Cached) ->
        ( Cached == checking ->
            throw(error(invalid_certificate(Path,Id,cyclic_divisor_type_evidence),_))
        ; Evidence = Cached )
    ; trie_insert(I,Key,checking),
      ( once(source_type(Rules,I,Path,F,Id,Fields,Proved)) -> Evidence = Proved
      ; Evidence = unknown ),
      trie_update(I,Key,Evidence) ).

source_type(Rules,I,Path,F,Id,Fields,Evidence) :-
    trie_lookup(I,node(Id),value(F,Kind,_,_)),
    shape_type(Kind,Rules,I,Path,F,Id,Fields,Evidence).

shape_type(K,_,_,_,_,_,Fields,Evidence) :-
    modeled_feature(literal(K)), !, selected_type(K,Fields,Evidence).
shape_type(local(Key,_),Rules,I,Path,F,_,Fields,Evidence) :- !,
    ( trie_lookup(I,divisor_parameter(F,Key),Wire), \+ trie_lookup(I,omitted_parameter(F,Key),true) ->
        written_type(Wire,Fields,Evidence)
    ; trie_lookup(I,divisor_binding(Key),Binding),
      binding_root(Binding,F,Id,Written,Prefix), append(Prefix,Fields,Selected),
      ( Written == true ->
          trie_lookup(I,resolved_local_annotation(Id),Wire), written_type(Wire,Selected,Evidence)
      ; type_evidence(Rules,I,Path,F,Id,Selected,Evidence) ) ).
shape_type(name(_),_,I,_,_,Id,Fields,Evidence) :- !,
    trie_lookup(I,module_value_reference(Id),Key), trie_lookup(I,published_module_value(Key),Wire),
    written_type(Wire,Fields,Evidence).
shape_type(call,_,I,_,_,Id,Fields,Evidence) :- !,
    trie_lookup(I,decision(Id),decision(_,some(D),true,true,_)),
    \+ trie_lookup(I,local_target(Id),_), \+ trie_lookup(I,pipeline_rhs(Id),true),
    \+ trie_lookup(I,binders(D),_), \+ trie_lookup(I,inferred_result(D),true),
    trie_lookup(I,signature(D),signature(_,_,Wire,_)), written_type(Wire,Fields,Evidence).
shape_type(field(Label),Rules,I,Path,F,Id,Fields,Evidence) :- !,
    trie_lookup(I,field_base(Id),Base), type_evidence(Rules,I,Path,F,Base,[Label|Fields],Evidence).
% Whole-record evidence is for consumers such as equality. Projecting one
% field below does not require any evidence for the other fields. The empty
% brace form is not an independently typed record literal.
shape_type(record([Label|Labels]),Rules,I,Path,F,Id,[],known(record(Fields))) :- !,
    maplist(record_field_type(Rules,I,Path,F,Id),[Label|Labels],Pairs),
    keysort(Pairs,Fields).
shape_type(record(_),Rules,I,Path,F,Id,[Label|Rest],Evidence) :- !,
    trie_lookup(I,divisor_field(Id,Label),child(Child)),
    type_evidence(Rules,I,Path,F,Child,Rest,Evidence).
shape_type(K,Rules,I,Path,F,Id,Fields,Evidence) :-
    memberchk(K,[begin,branch]), !,
    trie_lookup(I,numeric_shape_children(Id),Lines),
    ( last(Lines,Tail), \+ trie_lookup(I,decompose(Tail),_), \+ trie_lookup(I,defer_line(Tail),true) ->
        type_evidence(Rules,I,Path,F,Tail,Fields,Evidence)
    ; selected_type(unit,Fields,Evidence) ).
shape_type(if,Rules,I,Path,F,Id,Fields,Evidence) :- !,
    trie_lookup(I,numeric_shape_children(Id),Children),
    if_arms(Children,Arms),
    arms_type(Arms,Rules,I,Path,F,Fields,Evidence).
shape_type(match,Rules,I,Path,F,Id,Fields,Evidence) :- !,
    trie_lookup(I,numeric_shape_children(Id),[_|Arms]), Arms = [_|_],
    arms_type(Arms,Rules,I,Path,F,Fields,Evidence).
shape_type(Op,Rules,I,Path,F,Id,Fields,Evidence) :-
    operator_inputs(I,Id,Op,Ids),
    maplist(input_evidence(Rules,I,Path,F),Ids,Inputs),
    % A conflict in an operand is not a competing result of its operator.
    ( ( memberchk(conflict,Inputs) ; memberchk(no_result,Inputs) ) -> Evidence = no_result
    ; maplist(known,Inputs,Types), modeled_feature(operator(Op,Types,ordinary)) ->
        ( once(derive_scoped(Rules,I,operator(Op,Types,ordinary,T),_)) -> selected_type(T,Fields,Evidence)
        ; Evidence = no_result )
    ; Evidence = unknown ).

record_field_type(Rules,I,Path,F,Id,Label,Label-T) :-
    trie_lookup(I,divisor_field(Id,Label),child(Child)),
    type_evidence(Rules,I,Path,F,Child,[],Evidence),
    known(Evidence,T).

binding_root(root(F,Id,Written),F,Id,Written,[]).
binding_root(local(Id,Written,Path),_,Id,Written,Path).

written_type(Wire,Fields,Evidence) :- once(observed_type(Wire,T)), selected_type(T,Fields,Evidence).
selected_type(T,[],known(T)).
selected_type(record(Fields),[Name|Rest],Evidence) :- !,
    memberchk(Name-T,Fields), selected_type(T,Rest,Evidence).
selected_type(_,[_|_],conflict).

if_arms([], [implicit_unit]).
if_arms([Else],[Else]).
if_arms([_,Then|Rest],[Then|Arms]) :- if_arms(Rest,Arms).

arms_type(Arms,Rules,I,Path,F,Fields,Evidence) :-
    maplist(arm_type(Rules,I,Path,F,Fields),Arms,Alternatives),
    ( memberchk(conflict,Alternatives) -> Evidence = conflict
    ; findall(T,member(known(T),Alternatives),Types),
      ( Types = [First|Rest], \+ maplist(==(First),Rest) -> Evidence = conflict
      ; memberchk(unknown,Alternatives) -> Evidence = unknown
      ; Types = [Type|_] -> Evidence = known(Type)
      ; Evidence = no_result ) ).

arm_type(_,_,_,_,Fields,implicit_unit,Evidence) :- !, selected_type(unit,Fields,Evidence).
arm_type(Rules,I,Path,F,Fields,Arm,Evidence) :- type_evidence(Rules,I,Path,F,Arm,Fields,Evidence).

operator_inputs(I,Id,binary(Op),[L,R]) :-
    Op \== 'PipeGreater', trie_lookup(I,numeric_shape_children(Id),[L,R]).
operator_inputs(I,Id,prefix(_),[Child]) :- trie_lookup(I,prefix_operand(Id),Child).
input_evidence(Rules,I,Path,F,Id,Type) :- type_evidence(Rules,I,Path,F,Id,[],Type).
known(known(T),T).
