:- module(arm_read_certificates,[index_parameter_roots/3,mark_arm_reads/2,remember_root/3,arm_keeps_binding/4, arm_constructor_type/6]).
:- use_module('typing-model.pl').
:- use_module('source-payloads.pl').

index_parameter_roots(I,Owner,Params) :-
    forall(member(param(Key,_,_,_),Params),trie_insert(I,binding_root(Owner,Key),key(Key))).

% Preorder visits each match before its arms and each let before later reads.
% An inner match extends only the contexts of its own arms, not its scrutinee.
mark_arm_reads(I,node(F,N,match,[Subject|Arms],_,_,_)) :- !,
    ( trie_lookup(I,arm(N),Outer) -> inherit_arm(I,N,Outer,Subject) ; Outer = [] ),
    subject_root(I,F,Subject,Root), add_root(Outer,Root,Inner),
    maplist(mark_match_arm(I,N,F,Subject,Outer,Root,Inner),Arms).
mark_arm_reads(I,node(_,N,_,Children,_,_,_)) :-
    ( trie_lookup(I,arm(N),Scope) -> maplist(inherit_arm(I,N,Scope),Children) ; true ).

mark_match_arm(I,Match,F,Subject,Outer,Root,Scope,Arm) :-
    trie_insert(I,arm(Arm),Scope),
    ( Root = key(Key), is_list(Outer), \+ memberchk(Key,Outer),
      trie_lookup(I,node(Subject),value(F,local(Key,_),_,_)),
      trie_lookup(I,arm(Match,Arm),variant(Path,Args)), maplist(irrefutable,Args) ->
        trie_insert(I,arm_variant(Arm),constructor(Key,Path,Args))
    ; true ).

inherit_arm(I,N,Scope,Child) :-
    trie_insert(I,arm(Child),Scope),
    ( trie_lookup(I,arm_variant(N),Tag) -> trie_insert(I,arm_variant(Child),Tag) ; true ).

irrefutable(wildcard).
irrefutable(binding(_,_)).

% Only a direct root's explicitly selected constructor is certified here.
% Neither a recovered arm nor an observation of the narrowed read supplies
% the tag or the payload arity. Nested arms build their own candidates.
arm_constructor_type(Rules,I,N,Key,T,U) :-
    trie_lookup(I,arm_variant(N),constructor(Key,Path,Args)),
    last(Path,V), once(derive(Rules,arm_constructor(T,V,B),_)),
    ( B = adt(builtin,Name,_), ( Path == [V] ; Path == [Name,V] ),
      once(derive(Rules,constructor_payloads(B,V,Ts),_))
    ; B = adt(owner(resolved,_),_,_), variant_payloads(Rules,I,B,Path,Ts) ),
    same_length(Args,Ts), U = singleton(B,V).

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
