:- module(arm_read_certificates,[index_parameter_roots/3,mark_arm_reads/2,remember_root/3,arm_keeps_binding/4, arm_constructor_type/6, arm_field_type/7, residual_binding_type/6]).
:- use_module('typing-model.pl').
:- use_module('source-payloads.pl').
:- use_module('observed-types.pl').
:- use_module('type-terms.pl').
:- use_module(library(ordsets)).

index_parameter_roots(I,Owner,Params) :-
    forall(member(param(Key,Name,Rest,Wire),Params),
        ( trie_insert(I,binding_root(Owner,Key),key(Key)),
          ( Rest == false -> trie_insert(I,parameter_wire(Owner,Key),written(Name,Wire)) ; true ) )).

% Preorder visits each match before its arms and each let before later reads.
% An inner match extends only the contexts of its own arms, not its scrutinee.
mark_arm_reads(I,node(F,N,match,[Subject|Arms],_,_,_)) :- !,
    ( trie_lookup(I,arm(N),Scope) -> inherit_arm(I,N,Scope,Subject), Scope = scope(Outer,OuterPlaces)
    ; Outer = [], OuterPlaces = [] ),
    subject_root(I,F,Subject,Root), add_root(Outer,Root,Inner),
    add_place(I,F,Subject,Root,OuterPlaces,Places),
    maplist(mark_match_arm(I,N,F,Subject,scope(Outer,OuterPlaces),Root,scope(Inner,Places)),Arms),
    mark_residual(I,N,F,Subject,Outer,Root,Arms).
mark_arm_reads(I,node(_,N,_,Children,_,_,_)) :-
    ( trie_lookup(I,arm(N),Scope) -> maplist(inherit_arm(I,N,Scope),Children) ; true ).

mark_match_arm(I,Match,F,Subject,scope(Outer,Places),Root,Scope,Arm) :-
    trie_insert(I,arm(Arm),Scope),
    ( trie_lookup(I,arm(Match),_), Root \== unknown ->
        trie_insert(I,outer_arm(Arm),arm(Match,Root))
    ; true ),
    ( trie_lookup(I,arm(Match,Arm),Pattern) -> index_pattern_roots(I,F,Root,Pattern) ; true ),
    ( Root = key(Key), is_list(Outer), \+ memberchk(Key,Outer),
      trie_lookup(I,node(Subject),value(F,local(_,_),_,_)),
      trie_lookup(I,arm(Match,Arm),variant(Path,Args)), maplist(irrefutable,Args) ->
        trie_insert(I,arm_variant(Arm),constructor(Key,Path,Args))
    ; true ),
    ( Root = key(RootKey), is_list(Outer),
      subject_field_place(I,F,Subject,Place), Place = place(RootKey,_),
      trie_lookup(I,arm(Match,Arm),variant(FieldPath,Payload)), maplist(irrefutable,Payload),
      field_constructor_scope(RootKey,Outer,Places,Prior) ->
        trie_insert(I,arm_field(Arm),constructor(Place,FieldPath,Payload,Prior,Match))
    ; true ).

% A constructor still needs the unrefined domain of its own path. Keep
% earlier same-root places as premises rather than using the observed type
% of the nested scrutinee to guess whether that domain was narrowed.
field_constructor_scope(Key,Outer,Places,Prior) :-
    ( memberchk(Key,Outer) -> is_list(Places), Prior = Places ; Prior = [] ).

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
    ( trie_lookup(I,arm_field(N),Field) -> trie_insert(I,arm_field(Child),Field) ; true ),
    ( trie_lookup(I,arm_residual(N),Residual) -> trie_insert(I,arm_residual(Child),Residual) ; true ),
    ( trie_lookup(I,outer_arm(N),Outer) -> trie_insert(I,outer_arm(Child),Outer) ; true ).

irrefutable(wildcard).
irrefutable(binding(_,_)).

% A stable local and its transparent aliases share a constructor refinement.
% A field path has its own place and must not narrow the whole root.
% Neither the read observation nor a recovered arm supplies the tag or arity.
arm_constructor_type(Rules,I,N,Key,T,U) :-
    trie_lookup(I,node(N),value(F,local(Key,_),_,_)), known_root(I,F,Key,key(Root)),
    arm_constructor_at(Rules,I,F,N,Key,Root,T,U,8).

% A nested match can replace an outer refinement only for roots it can
% affect. Look back through distinct roots, never through an unknown one.
arm_constructor_at(Rules,I,F,N,Key,Root,T,U,Depth) :-
    ( trie_lookup(I,arm_variant(N),constructor(Root,Path,Args)) ->
        constructor_type(Rules,I,Path,Args,T,U)
    ; trie_lookup(I,arm_residual(N),residual(Arm,place(Root,[]),_,_)) ->
        residual_type(Rules,I,N,place(Root,[]),Seed,U),
        ( T == Seed
        ; T == U, trie_lookup(I,residual_binder(F,Key),Arm) )
    ; Depth > 0, trie_lookup(I,outer_arm(N),arm(Match,Subject)),
      Subject \== key(Root), Next is Depth-1,
      arm_constructor_at(Rules,I,F,Match,Key,Root,T,U,Next) ).

% The final arm binds the independently derived residual, not the full
% scrutinee and not the retained type of the later read.
residual_binding_type(Rules,I,F,Arm,Key,T) :-
    trie_lookup(I,residual_binder(F,Key),Arm),
    residual_type(Rules,I,Arm,place(_,[]),_,T).

% Seed the feasible domain from the written root parameter rather than
% the observed scrutinee. Only an entire local may use the alias path here.
mark_residual(I,M,F,S,Outer,key(Key),Arms) :-
    ( is_list(Outer), \+ memberchk(Key,Outer),
      trie_lookup(I,parameter_wire(F,Key),written(_,Wire)),
      residual_parameter_path(I,F,S,Key,Fields),
      Arms = [_,_|_], length(Arms,N), N =< 16,
      append(Prefix,[Last],Arms), trie_lookup(I,arm(M,Last),P), irrefutable(P),
      maplist(preceding_constructor(I,M),Prefix,Prior) ->
        trie_insert(I,arm_residual(Last),residual(Last,place(Key,Fields),Wire,Prior)),
        ( P = binding(Binder,_) ->
            ( Fields == [] -> trie_insert(I,residual_binder(F,Binder),Last)
            ; trie_insert(I,field_alias(F,Binder),place(Key,Fields)) )
        ; true )
    ; true ).
mark_residual(_,_,_,_,_,Root,_) :- Root \= key(_).

residual_parameter_path(I,F,N,Key,Fields) :-
    ( trie_lookup(I,node(N),value(F,local(Selected,_),_,_)) ->
        known_root(I,F,Selected,key(Key)), Fields = []
    ; direct_parameter_path(I,F,N,8,Key,Fields) ).

% Keep field-path seeding restricted to a direct parameter path.
direct_parameter_path(I,F,N,Depth,Key,Fields) :-
    trie_lookup(I,node(N),value(F,K,_,_)),
    ( K = local(Key,_) -> Fields = []
    ; K = field(Label), Depth > 0, trie_lookup(I,field_base(N),P),
      Remaining is Depth-1, direct_parameter_path(I,F,P,Remaining,Key,Prefix),
      append(Prefix,[Label],Fields) ).

preceding_constructor(I,M,N,constructor(Path,Args)) :-
    trie_lookup(I,arm(M,N),variant(Path,Args)), maplist(irrefutable,Args).

residual_type(Rules,I,N,Place,T,U) :-
    trie_lookup(I,arm_residual(N),residual(_,Place,Wire,Prior)),
    Place = place(_,Fields), observed_type(Wire,Root), type_term(Root),
    parameter_projection(Rules,Fields,Root,T),
    base_domain(Rules,I,T,Base,Tags,Feasible),
    maplist(covered_tag(Rules,I,T,Base),Prior,Covered),
    sort(Covered,Unique), same_length(Covered,Unique), ord_subset(Unique,Feasible),
    % Preserve the declaration universe order for canonical finite unions.
    maplist(tag_bit(Feasible),Tags,Available), maplist(tag_bit(Unique),Tags,Removed),
    once(derive(Rules,arm_residual(Base,Tags,Available,Removed,U),_)).

parameter_projection(_,[],T,T).
parameter_projection(Rules,[K|Ks],T,U) :-
    once(derive(Rules,synth(T,field(K),S,row([],[])),_)), parameter_projection(Rules,Ks,S,U).

base_domain(Rules,I,T,B,Tags,Domain) :-
    ( T = adt(_,_,_) -> B = T, Domain = Tags
    ; T = singleton(B,V) -> Domain = [V]
    ; T = finite_set(B,Domain) ),
    ( B = adt(builtin,_,_) -> once(derive(Rules,binary_tags(B,X,Y),_)), sort([X,Y],Tags)
    ; B = adt(owner(resolved,Id),Id,Args), trie_lookup(I,source_adt(Id),universe(Arity,Tags)),
      length(Args,Arity), length(Tags,N), N =< 32 ),
    ord_subset(Domain,Tags).

covered_tag(Rules,I,T,B,constructor(Path,Args),Tag) :-
    constructor_type(Rules,I,Path,Args,T,singleton(B,Tag)).

tag_bit(Tags,Tag,Bit) :- ( ord_memberchk(Tag,Tags) -> Bit = yes ; Bit = no ).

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

% Keep the exact bounded places as well as the coarse root set. An
% unresolved subject cannot attest that a path is independent of it.
add_place(_,_,_,none,Outer,Outer) :- !.
add_place(I,F,N,key(Key),Outer,Inner) :- is_list(Outer), !,
    ( field_path(I,F,N,Place) -> true ; Place = place(Key,[]) ),
    ( memberchk(Place,Outer) -> Inner = Outer
    ; length(Outer,Count), Count < 8 -> Inner = [Place|Outer]
    ; Inner = unknown ).
add_place(_,_,_,_,_,unknown).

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
        ( Kind = local(Other,_) ->
            known_root(I,F,Other,Origin),
            ( trie_lookup(I,field_alias(F,Other),Place) -> trie_update(I,field_alias(F,Key),Place) ; true )
        ; Kind = name(_) -> Origin = unknown
        ; Origin = key(Key) ),
        trie_update(I,binding_root(F,Key),Origin)
    ; true ).

known_root(I,F,Key,Root) :-
    ( trie_lookup(I,binding_root(F,Key),Known) -> Root = Known ; Root = unknown ).

% A catch-all of a direct field path and its plain local aliases denote
% that field's whole value. It is not an alias of any sibling field.
subject_field_place(I,F,N,Place) :-
    ( trie_lookup(I,node(N),value(F,local(Key,_),_,_)) -> trie_lookup(I,field_alias(F,Key),Place)
    ; field_path(I,F,N,Place) ).

% Only follow bounded structural field paths with a known declaration root.
field_path(I,F,N,place(Root,Fields)) :-
    field_path(I,F,N,8,Root,[],Fields), Fields = [_|_].

field_path(I,F,N,Depth,Root,After,Fields) :-
    trie_lookup(I,node(N),value(F,Kind,_,_)),
    ( Kind = local(Key,_) -> known_root(I,F,Key,key(Root)), Fields = After
    ; Kind = field(Label), Depth > 0, trie_lookup(I,field_base(N),Base),
      Remaining is Depth-1, field_path(I,F,Base,Remaining,Root,[Label|After],Fields) ).

arm_field_type(Rules,I,F,N,_,Declared,Type) :-
    temporary_field_path(I,F,N,8), !,
    once(derive(Rules,arm_temporary_field(Declared,Type),_)).
arm_field_type(Rules,I,F,N,Failed,Declared,Type) :-
    field_path(I,F,N,Place), Place = place(Root,_),
    ( arm_keeps_root(Rules,I,N,key(Root)) -> Type = Declared
    ; Failed == false,
      ( arm_keeps_place(Rules,I,N,Place) -> Type = Declared
      ; trie_lookup(I,arm_field(N),constructor(Place,Path,Args,Prior,Match)),
        constructor_seed(Rules,I,Match,Place,Prior,Declared,Seed) ->
          constructor_type(Rules,I,Path,Args,Seed,Type)
      ; residual_type(Rules,I,N,Place,Declared,Type) ) ).

constructor_seed(Rules,I,Match,Place,Prior,Declared,Seed) :-
    ( disjoint_from(Rules,Place,Prior) -> Seed = Declared
    ; selectchk(Place,Prior,Rest), disjoint_from(Rules,Place,Rest),
      residual_type(Rules,I,Match,Place,Declared,Seed) ).

arm_keeps_place(Rules,I,N,Place) :-
    trie_lookup(I,arm(N),scope(_,Places)), is_list(Places),
    disjoint_from(Rules,Place,Places).

disjoint_from(Rules,place(Root,Fields),Places) :-
    forall(member(place(Root,Other),Places),
           once(derive(Rules,disjoint_field_paths(Fields,Other),_))).

% Re-evaluating a computed base cannot identify an arm's stable place.
% Do not infer this from a missing binding key: names may be module roots.
temporary_field_path(I,F,N,Depth) :-
    trie_lookup(I,node(N),value(F,Kind,_,_)),
    ( Kind = field(_), Depth > 0, trie_lookup(I,field_base(N),Base) ->
        Remaining is Depth-1, temporary_field_path(I,F,Base,Remaining)
    ; memberchk(Kind,[call,record(_),binary('PipeGreater')]) ).

arm_keeps_binding(Rules,I,N,Key) :-
    ( trie_lookup(I,node(N),value(F,_,_,_)) -> known_root(I,F,Key,Root) ; Root = unknown ),
    arm_keeps_root(Rules,I,N,Root).

arm_keeps_root(Rules,I,N,Root) :-
    ( trie_lookup(I,arm(N),scope(Scope,_)) ->
        ( Scope == [] -> once(derive(Rules,arm_unchanged([]),_))
        ; is_list(Scope), Root = key(Key),
          maplist(root_relation(Key),Scope,Relations),
          once(derive(Rules,arm_unchanged(Relations),_)) )
    ; true ).

root_relation(Key,Other,Relation) :- ( Key == Other -> Relation = same ; Relation = distinct ).
