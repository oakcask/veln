:- module(delayed_vector_certificates,[index_delayed_vectors/2,check_delayed_vector/7]).
:- use_module('direct-calls.pl',[explicit/2]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl',[observed_type/2]).

% The preorder fact stream identifies the first read even when it is inside
% an unsupported expression. Do not skip that read to use a later annotation.
index_delayed_vectors(I,Facts) :-
    ( memberchk(node(_,_,vec,[],none,_,_),Facts) -> foldl(vector_root(I),Facts,none,_) ; true ).

vector_root(I,root(F,Kind,N),_,root(F,Kind,N)) :- !,
    trie_update(I,vector_last_root(F),N).
vector_root(I,node(F,N,vec,[],none,_,_),root(F,let(binding(Key,_),none),N),none) :- !,
    trie_insert(I,delayed_vector_key(F,Key),N).
vector_root(I,node(F,N,local(Key,_),_,_,_,_),Root,none) :- !,
    ( trie_lookup(I,delayed_vector_key(F,Key),_),
      \+ trie_lookup(I,first_vector_read(F,Key),_) ->
        trie_insert(I,first_vector_read(F,Key),read(N,Root))
    ; true ).
vector_root(_,_,_,none).

check_delayed_vector(Rules,I,Path,node(F,N,vec,[],none,A,Effects),
                     body(F,Return,false,_),root(F,let(binding(Key,_),none),N),delayed_context) :-
    trie_lookup(I,signature(F),_),
    \+ trie_lookup(I,defer_line(N),true),
    trie_lookup(I,first_vector_read(F,Key),read(Read,root(F,Use,Read))),
    \+ trie_lookup(I,defer_line(Read),true),
    vector_context(I,Use,F,Read,Return,T),
    adt(builtin,'Vec',[_]) = T,
    type_term(T),
    once(derive(Rules,delayed_vector_context(T),_)), !,
    ( trie_lookup(I,completed_local(F,Key),Wire), observed_type(Wire,T),
      trie_lookup(I,node(Read),value(F,local(Key,_),Hint,Actual)),
      observed_type(Hint,T), observed_type(Actual,T),
      ( A == none ; observed_type(A,T) ), Effects == [] -> true
    ; throw(error(invalid_certificate(Path,N,delayed_vector_context(Key,Read,T)),
        'Compare the completed vector with the first written context')) ).

vector_context(_,let(binding(_,_),some(Text)),_,_,_,T) :- explicit(Text,T).
vector_context(I,expr,F,Read,R,T) :-
    trie_lookup(I,vector_last_root(F),Read),
    \+ trie_lookup(I,inferred_result(F),true),
    observed_type(R,T),
    \+ sub_term(rigid(_,_),T).
