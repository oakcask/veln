:- module(arm_read_certificates,[index_parameter_roots/3,mark_arm_reads/2,remember_root/3,arm_keeps_binding/4]).
:- use_module('typing-model.pl').

index_parameter_roots(I,Owner,Params) :-
    forall(member(param(Key,_,_,_),Params),trie_insert(I,binding_root(Owner,Key),key(Key))).

% Preorder visits each match before its arms and each let before later reads.
% An inner match extends only the contexts of its own arms, not its scrutinee.
mark_arm_reads(I,node(F,N,match,[Subject|Arms],_,_,_)) :- !,
    ( trie_lookup(I,arm(N),Outer) -> mark_arm(I,Outer,Subject) ; Outer = [] ),
    subject_root(I,F,Subject,Root), add_root(Outer,Root,Inner),
    maplist(mark_arm(I,Inner),Arms).
mark_arm_reads(I,node(_,N,_,Children,_,_,_)) :-
    ( trie_lookup(I,arm(N),Scope) -> maplist(mark_arm(I,Scope),Children) ; true ).

mark_arm(I,Scope,N) :- trie_insert(I,arm(N),Scope).

% Keep the cost of copying a scope bounded even for deeply nested matches.
% Saturating to unknown disables certificates but never proves independence.
add_root(Outer,none,Outer) :- !.
add_root(Outer,key(Key),Inner) :- is_list(Outer), !,
    ( memberchk(Key,Outer) -> Inner = Outer
    ; length(Outer,N), N < 8 -> Inner = [Key|Outer]
    ; Inner = unknown ).
add_root(_,_,unknown).

subject_root(I,F,N,Root) :-
    ( trie_lookup(I,node(N),value(F,Kind,_,_)) ->
        ( Kind = field(_) ->
            ( trie_lookup(I,field_base(N),Base) -> subject_root(I,F,Base,Root)
            ; Root = unknown )
        ; Kind = local(Key,_) -> known_root(I,F,Key,Root)
        ; Kind = name(_) -> Root = unknown
        ; Root = none )
    ; Root = unknown ).

remember_root(I,Root,node(F,N,Kind,_,_,_,_)) :-
    ( ( Root = root(F,let(binding(Key,_),_),N)
      ; trie_lookup(I,decompose(N),let(_,binding(Key,_))) ) ->
        ( Kind = local(Other,_) -> known_root(I,F,Other,Origin)
        ; Kind = name(_) -> Origin = unknown
        ; Origin = key(Key) ),
        trie_update(I,binding_root(F,Key),Origin)
    ; true ).

known_root(I,F,Key,Root) :-
    ( trie_lookup(I,binding_root(F,Key),Known) -> Root = Known ; Root = unknown ).

arm_keeps_binding(Rules,I,N,Key) :-
    ( trie_lookup(I,arm(N),Scope) ->
        ( Scope == [] -> once(derive(Rules,arm_unchanged([]),_))
        ; is_list(Scope), trie_lookup(I,node(N),value(F,_,_,_)),
          known_root(I,F,Key,key(Root)),
          maplist(root_relation(Root),Scope,Relations),
          once(derive(Rules,arm_unchanged(Relations),_)) )
    ; true ).

root_relation(Key,Other,Relation) :- ( Key == Other -> Relation = same ; Relation = distinct ).
