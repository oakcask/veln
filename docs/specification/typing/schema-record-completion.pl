:- module(schema_record_completion,
          [index_schema_record_completion/2,check_schema_record_completion/7]).
:- use_module('observed-types.pl',[observed_type/2]).
:- use_module('schema-certificates.pl',[check_schema/6]).
:- use_module('type-terms.pl',[type_term/1]).
:- use_module('typing-model.pl',[derive/3]).
:- use_module(library(pairs),[pairs_keys/2]).

index_schema_record_completion(I,Facts) :-
    ( memberchk(schema_operation(_,_,neutral_encode(_),_),Facts),
      memberchk(node(_,_,vec,[],_,_,_),Facts) ->
        foldl(index_completion(I),Facts,none,_)
    ; true ).

% Keep the first read even when it does not have a supported context. A
% later encode must not explain a type that an earlier use could fix.
index_completion(_,root(F,Kind,N),_,root(F,Kind,N)) :- !.
index_completion(I,Node,Root,none) :-
    Node = node(F,N,K,Children,_,_,_), !,
    ( K = record([_|_]) ->
        trie_insert(I,schema_record_node(N),Node),
        ( Root = root(F,let(binding(Key,_),none),N),
          \+ trie_lookup(I,defer_line(N),true) ->
            trie_insert(I,schema_record_candidate(F,Key),N)
        ; true )
    ; K == vec, Children == [] -> trie_insert(I,schema_record_node(N),Node)
    ; K == encode, Children = [Read],
      Root = root(F,let(binding(_,_),none),N),
      \+ trie_lookup(I,defer_line(N),true) ->
        trie_insert(I,schema_record_encode(F,Read),Node)
    ; K = local(Key,_), trie_lookup(I,schema_record_candidate(F,Key),_),
      \+ trie_lookup(I,schema_record_first_read(F,Key),_) ->
        trie_insert(I,schema_record_first_read(F,Key),Node)
    ; true ).
index_completion(_,_,_,none).

% The shape is an input from selection. Neither the observed type on the
% operand nor the eventual completed local is used to type the initializer.
check_schema_record_completion(Rules,I,Path,Node,body(F,_,false,_),Root,delayed_context) :-
    Node = node(F,N,Kind,_,_,_,_),
    ( trie_lookup(I,schema_record_checked(N),true) -> true
    ; Kind = record([_|_]), Root = root(F,let(binding(Key,_),none),N),
      trie_lookup(I,schema_record_candidate(F,Key),N), trie_lookup(I,signature(F),_),
      trie_lookup(I,schema_record_first_read(F,Key),ReadNode), ReadNode = node(F,Read,_,_,_,_,_),
      trie_lookup(I,schema_record_encode(F,Read),Encode), Encode = node(F,E,_,_,_,_,_),
      trie_lookup(I,schema_operation(E),resolved(_,neutral_encode(Wire),_)),
      observed_type(Wire,Shape), type_term(Shape),
      check_record_tree(Rules,I,F,N,Shape,Members,[]), !,
      confirm_record_completion(Rules,I,Path,F,N,Key,Shape,ReadNode,Encode,Members)
    ).

% Require all fields to have witnesses. Do not derive a type for a mixed
% record by taking unmodeled sibling types from the completed local.
check_record_tree(Rules,I,F,N,T,[member(N,Hint,Actual,Effects,T)|Ms],Tail) :-
    trie_lookup(I,schema_record_node(N),node(F,N,K,Children,Hint,Actual,Effects)),
    ( K == vec, Children == [], T = adt(builtin,'Vec',[_]) ->
        once(derive(Rules,delayed_vector_context(T),_)), Ms = Tail
    ; K = record(Labels), T = record(Fields), Labels = [_|_],
      pairs_keys(Fields,Keys), msort(Labels,Keys),
      check_record_fields(Rules,I,F,Labels,Children,Fields,Ms,Tail),
      once(derive(Rules,check([],fields(Fields),T,row([],[])),_)) ).

check_record_fields(_,_,_,[],[],_,Ms,Ms).
check_record_fields(Rules,I,F,[K|Ks],[N|Ns],Fields,Ms,Tail) :-
    memberchk(K-T,Fields), check_record_tree(Rules,I,F,N,T,Ms,Rest),
    check_record_fields(Rules,I,F,Ks,Ns,Fields,Rest,Tail).

confirm_record_completion(Rules,I,Path,F,N,Key,T,ReadNode,Encode,Members) :-
    ReadNode = node(F,Read,local(Key,_),[],Hint,Actual,Effects),
    ( trie_lookup(I,completed_local(F,Key),Completed), observed_type(Completed,T),
      observed_type(Hint,T), observed_type(Actual,T), Effects == [] -> true
    ; invalid(Path,N,schema_record_completion(Key,T)) ),
    forall(member(member(Id,H,A,Labels,Type),Members),
        ( H == none, ( A == none ; observed_type(A,Type) ), Labels == [] ->
            trie_insert(I,schema_record_checked(Id),true)
        ; invalid(Path,Id,schema_record_initializer(Type,H,A,Labels)) )),
    ( Encode = node(F,_,encode,[Read],none,_,[]),
      check_schema(Rules,I,Path,Encode,false,admitted) -> true
    ; invalid(Path,N,schema_record_encode(Key,T)) ),
    trie_insert(I,schema_record_completion(Read),T).

invalid(Path,N,Detail) :-
    throw(error(invalid_certificate(Path,N,Detail),
        'Compare the completed record and its empty fields with the first neutral schema encode')).
