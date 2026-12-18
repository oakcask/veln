:- module(pattern_visibility,[index_pattern_visibility/2, pattern_visibility/4]).
:- use_module(library(assoc),[empty_assoc/1,get_assoc/3,put_assoc/4]).

% Reconstruct visibility from the ordered roots and expression tree, not
% from completed bindings or the body's reported success. Store only the
% answer at a pattern site; a wide pattern shares that answer across reads.
index_pattern_visibility(I,Facts) :-
    ( once((member(Fact,Facts),constructor_pattern_fact(Fact))) ->
        setup_call_cleanup(trie_new(Tree),
            ( foldl(index_syntax(Tree),Facts,0,_),
              walk_source(I,Tree,Facts) ),
            trie_destroy(Tree))
    ; true ).

% The source reader requires ground, acyclic facts. This walk only builds
% acyclic scope records from those facts and persistent assoc insertions.
% Occurs checking traverses the full assoc on every carried scope binding,
% making the source walk quadratic; keep the opt-out local to this walk.
walk_source(I,Tree,Facts) :-
    current_prolog_flag(occurs_check,Previous),
    setup_call_cleanup(set_prolog_flag(occurs_check,false),
        once(foldl(walk_root(I,Tree),Facts,none,_)),
        set_prolog_flag(occurs_check,Previous)).

constructor_pattern_fact(decompose(_,_,P)) :- contains_constructor(P).
constructor_pattern_fact(arm(_,_,P)) :- contains_constructor(P).

contains_constructor(variant(_,_)).
contains_constructor(fields(Fields)) :- member(_-P,Fields), contains_constructor(P).

index_syntax(T,node(F,N,Form,Children,_,_,_),Order,Order) :- !,
    trie_insert(T,expr(N),expr(F,Form,Children)).
index_syntax(T,deferred(N),Order,Next) :- !,
    trie_insert(T,defer_marker(N),Order), Next is Order+1.
index_syntax(T,Fact,Order,Next) :-
    ( Fact = decompose(N,_,_) ; Fact = root(_,let(binding(_,_),_),N) ), !,
    trie_insert(T,pattern_marker(N),Order), Next is Order+1.
index_syntax(_,_,Order,Order).

pattern_visibility(I,F,Origin,Status) :-
    ( trie_lookup(I,pattern_visibility(F,Origin),Found) -> Status = Found
    ; Status = unknown ).

walk_root(_,_,signature(F,_,Params,_,_,_),_,body(F,Scope,none)) :- !,
    parameter_scope(Params,Scope).
walk_root(_,_,handler_clause(F,_,_,Params,_,_),_,body(F,Scope,none)) :- !,
    parameter_scope(Params,Scope).
walk_root(_,_,module_initializer(F,_,_),_,body(F,Scope,none)) :- !,
    empty_assoc(Scope).
walk_root(I,T,root(F,Form,N),body(F,Scope,Run),body(F,After,NextRun)) :- !,
    ( Form = let(binding(Key,Name),Annotation) ->
        ( Annotation == none -> Annotated = false ; Annotated = true ),
        Pattern = let(N,Annotated)-binding(Key,Name)
    ; line_pattern(I,N,Pattern) ),
    walk_line(context(I,T,F),none,N,Pattern,Scope,After,Run,NextRun).
walk_root(_,_,_,State,State).

parameter_scope(Params,Scope) :-
    empty_assoc(Empty), foldl(parameter_name,Params,Empty,Scope).

parameter_name(param(Key,Name,_,_),Before,After) :-
    ( valid_binding_name(Name), \+ get_assoc(Name,Before,_) ->
        put_assoc(Name,Before,binding(Key),After)
    ; After = Before ).

line_pattern(I,N,Pattern) :-
    ( trie_lookup(I,decompose(N),let(Annotated,P)) -> Pattern = let(N,Annotated)-P
    ; Pattern = none ).

walk_lines([],_,_,_,_).
walk_lines([N|Ns],Context,Boundary,Before,Run) :-
    Context = context(I,_,_), line_pattern(I,N,Pattern),
    walk_line(Context,Boundary,N,Pattern,Before,After,Run,NextRun),
    walk_lines(Ns,Context,Boundary,After,NextRun).

walk_line(Context,Boundary,N,Pattern,Before,After,Run,NextRun) :-
    Context = context(_,T,_),
    ( trie_lookup(T,defer_marker(N),Marker) ->
        deferred_scope(Run,Marker,Before,Active,Previous),
        walk_expr(Context,defer(Before),Active,N),
        bind_pattern(Context,Pattern,Active,Inside),
        ( trie_lookup(T,pattern_marker(N),Here) -> Last = Here ; Last = Previous ),
        NextRun = run(Marker,Last,Inside), After = Before
    ; walk_expr(Context,Boundary,Before,N),
      bind_pattern(Context,Pattern,Before,After), NextRun = none ).

% A defer's direct-root markers precede every declaration in that defer.
% A new defer's markers follow any declaration in the preceding defer.
% A run without declarations has the same visible names in either case.
deferred_scope(run(Prior,Last,Inside),Marker,_,Inside,Last) :-
    Prior < Marker, Marker < Last, !.
deferred_scope(_,_,Outer,Outer,0).

walk_expr(Context,Boundary,Scope,N) :-
    Context = context(_,T,F),
    ( trie_lookup(T,expr(N),expr(F,K,Children)), \+ trie_lookup(T,visited(N),true) ->
        trie_insert(T,visited(N),true), capture_read(Context,Boundary,Scope,K,N),
        walk_children(K,Children,Context,Boundary,Scope,N)
    ; true ).

walk_children(K,Children,C,Boundary,Scope,_) :-
    memberchk(K,[begin,branch]), !,
    walk_lines(Children,C,Boundary,Scope,none).
walk_children(match,[Input|Arms],C,Boundary,Scope,N) :- !,
    walk_expr(C,Boundary,Scope,Input),
    maplist(walk_arm(C,Boundary,Scope,N),Arms).
walk_children(_,Children,C,Boundary,Scope,_) :-
    maplist(walk_expr(C,Boundary,Scope),Children).

walk_arm(Context,Boundary,Scope,Match,Arm) :-
    Context = context(I,_,_),
    ( trie_lookup(I,arm(Match,Arm),P) ->
        bind_pattern(Context,subject(Match,Arm)-P,Scope,Inside),
        walk_expr(Context,Boundary,Inside,Arm)
    ; true ).

% A retained local selection identifies the actual referenced declaration.
% A bare spelling without a selection cannot prove a capture, but may be
% missing a selection observation (e.g. recovery from a failed call).
capture_read(context(I,T,_),defer(Entry),Scope,Form,N) :-
    ( Form = local(Key,Name) -> Selection = selected(Key)
    ; Form = name([Name]) ->
        ( trie_lookup(I,local_target(N),Key) -> Selection = selected(Key)
        ; Selection = unobserved ) ),
    visible_name(Entry,Name,AtEntry), visible_name(Scope,Name,AtRead),
    capture_status(AtEntry,AtRead,Selection,Captured,Status), !,
    ( trie_lookup(T,capture(Captured),captured) -> true
    ; trie_update(T,capture(Captured),Status) ).
capture_read(_,_,_,_,_).

capture_status(binding(Key),binding(Key),selected(Key),Key,captured).
capture_status(binding(Key),ambiguous(_),selected(Key),Key,captured).
capture_status(binding(Key),binding(Key),unobserved,Key,possible).
capture_status(binding(Key),ambiguous(_),unobserved,Key,possible).

bind_pattern(_,none,Scope,Scope).
bind_pattern(context(I,T,F),Origin-Pattern,Before,After) :-
    pattern_names(Pattern,Names,[]),
    % Every sibling must be legal. A rejected binder does not replace the
    % previous lexical declaration for later statements or for an arm body.
    foldl(bind_name(T,Origin),Names,state(Before,compatible),state(After,Status)),
    trie_update(I,pattern_visibility(F,Origin),Status).

bind_name(T,Origin,Name-Key,state(Before,Earlier),state(After,Combined)) :-
    visible_name(Before,Name,Visible),
    ( \+ valid_binding_name(Name) -> Status = incompatible, After = Before
    ; binding_status(T,Origin,Visible,Status),
      ( Status == compatible -> put_assoc(Name,Before,binding(Key),After)
      ; Status == unknown ->
          presence(Visible,Present), put_assoc(Name,Before,ambiguous(Present),After)
      ; After = Before ) ),
    combine_status(Earlier,Status,Combined).

visible_name(Scope,Name,Visible) :-
    ( get_assoc(Name,Scope,Found) -> Visible = Found
    % Whether the implicit call-site binding exists is not on this wire.
    ; Name == callsite -> Visible = ambiguous(maybe)
    ; Visible = absent ).

presence(binding(_),yes).
presence(ambiguous(Present),Present).
presence(absent,maybe).

binding_status(_,_,absent,compatible).
binding_status(_,subject(_,_),binding(_),incompatible).
binding_status(_,subject(_,_),ambiguous(yes),incompatible).
binding_status(T,let(_,_),binding(Key),Status) :-
    ( trie_lookup(T,capture(Key),captured) -> Status = compatible
    ; trie_lookup(T,capture(Key),possible) -> Status = unknown
    ; Status = incompatible ).
binding_status(_,_,ambiguous(Present),unknown) :-
    memberchk(Present,[yes,maybe]).

combine_status(incompatible,_,incompatible) :- !.
combine_status(_,incompatible,incompatible) :- !.
combine_status(unknown,_,unknown) :- !.
combine_status(compatible,Status,Status).

pattern_names(binding(Key,Name),[Name-Key|Rest],Rest) :- !.
pattern_names(fields(Fields),Names,Rest) :- !, field_names(Fields,Names,Rest).
pattern_names(variant(_,Args),Names,Rest) :- !, argument_names(Args,Names,Rest).
pattern_names(_,Names,Names).

field_names([],Names,Names).
field_names([_-P|Ps],Names,Rest) :- pattern_names(P,Names,Next), field_names(Ps,Next,Rest).

argument_names([],Names,Names).
argument_names([P|Ps],Names,Rest) :- pattern_names(P,Names,Next), argument_names(Ps,Next,Rest).

valid_binding_name(Name) :-
    sub_atom(Name,0,1,_,First), char_type(First,ascii), char_type(First,lower).
