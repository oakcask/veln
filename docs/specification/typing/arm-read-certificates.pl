:- module(arm_read_certificates,[index_parameter_roots/3,mark_arm_reads/2,remember_root/3,arm_keeps_binding/4, arm_constructor_type/6, arm_field_type/7]).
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
    ( trie_lookup(I,arm(Match,Arm),Pattern) -> index_pattern_roots(I,F,Root,Pattern) ; true ),
    ( Root = key(Key), is_list(Outer), \+ memberchk(Key,Outer),
      trie_lookup(I,node(Subject),value(F,local(Key,_),_,_)),
      trie_lookup(I,arm(Match,Arm),variant(Path,Args)), maplist(irrefutable,Args) ->
        trie_insert(I,arm_variant(Arm),constructor(Key,Path,Args))
    ; true ),
    ( Root = key(RootKey), is_list(Outer), \+ memberchk(RootKey,Outer),
      field_path(I,F,Subject,place(RootKey,Fields)),
      trie_lookup(I,arm(Match,Arm),variant(FieldPath,Payload)), maplist(irrefutable,Payload) ->
        trie_insert(I,arm_field(Arm),constructor(place(RootKey,Fields),FieldPath,Payload))
    ; true ).

% Only a binding of the complete scrutinee inherits its stable root.
% Payload and record subpatterns introduce distinct immutable declarations.
index_pattern_roots(I,F,Root,binding(Key,_)) :- !,
    ( Root == none -> Origin = key(Key) ; Origin = Root ),
    trie_update(I,binding_root(F,Key),Origin).
index_pattern_roots(I,F,_,variant(_,Args)) :- !,
    maplist(index_pattern_roots(I,F,none),Args).
index_pattern_roots(I,F,_,fields(Fields)) :- !,
    forall(member(_-P,Fields),index_pattern_roots(I,F,none,P)).
index_pattern_roots(_,_,_,_).

inherit_arm(I,N,Scope,Child) :-
    trie_insert(I,arm(Child),Scope),
    ( trie_lookup(I,arm_variant(N),Tag) -> trie_insert(I,arm_variant(Child),Tag) ; true ),
    ( trie_lookup(I,arm_field(N),Field) -> trie_insert(I,arm_field(Child),Field) ; true ).

irrefutable(wildcard).
irrefutable(binding(_,_)).

% Only a direct root's explicitly selected constructor is certified here.
% Neither a recovered arm nor an observation of the narrowed read supplies
% the tag or the payload arity. Nested arms build their own candidates.
arm_constructor_type(Rules,I,N,Key,T,U) :-
    trie_lookup(I,arm_variant(N),constructor(Key,Path,Args)),
    constructor_type(Rules,I,Path,Args,T,U).

constructor_type(Rules,I,Path,Args,T,U) :-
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

% Only follow bounded structural field paths with a known declaration root.
field_path(I,F,N,place(Root,Fields)) :-
    field_path(I,F,N,8,Root,[],Fields), Fields = [_|_].

field_path(I,F,N,Depth,Root,After,Fields) :-
    trie_lookup(I,node(N),value(F,Kind,_,_)),
    ( Kind = local(Key,_) -> known_root(I,F,Key,key(Root)), Fields = After
    ; Kind = field(Label), Depth > 0, trie_lookup(I,field_base(N),Base),
      Remaining is Depth-1, field_path(I,F,Base,Remaining,Root,[Label|After],Fields) ).

arm_field_type(Rules,I,F,N,Failed,Declared,Type) :-
    field_path(I,F,N,Place), Place = place(Root,_),
    ( arm_keeps_root(Rules,I,N,key(Root)) -> Type = Declared
    ; Failed == false, trie_lookup(I,arm_field(N),constructor(Place,Path,Args)),
      constructor_type(Rules,I,Path,Args,Declared,Type) ).

arm_keeps_binding(Rules,I,N,Key) :-
    ( trie_lookup(I,node(N),value(F,_,_,_)) -> known_root(I,F,Key,Root) ; Root = unknown ),
    arm_keeps_root(Rules,I,N,Root).

arm_keeps_root(Rules,I,N,Root) :-
    ( trie_lookup(I,arm(N),Scope) ->
        ( Scope == [] -> once(derive(Rules,arm_unchanged([]),_))
        ; is_list(Scope), Root = key(Key),
          maplist(root_relation(Key),Scope,Relations),
          once(derive(Rules,arm_unchanged(Relations),_)) )
    ; true ).

root_relation(Key,Other,Relation) :- ( Key == Other -> Relation = same ; Relation = distinct ).
