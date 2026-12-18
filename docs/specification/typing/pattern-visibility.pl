:- module(pattern_visibility,[index_pattern_visibility/2, pattern_visibility/5, binding_visibility/4]).
:- use_module(library(assoc),[empty_assoc/1,get_assoc/3,put_assoc/4]).

% Reconstruct visibility from the ordered roots and expression tree, not
% from completed bindings or the body's reported success. Store only the
% answer at a pattern site; a wide pattern shares that answer across reads.
index_pattern_visibility(I,Facts) :-
    ( once((member(Fact,Facts),constructor_pattern_fact(Fact))) ->
        setup_call_cleanup(trie_new(Tree),
            ( maplist(index_syntax(Tree),Facts),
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
        once((foldl(collect_root(I,Tree),Facts,none,Last),
              walk_body(I,Tree,Last))),
        set_prolog_flag(occurs_check,Previous)).

constructor_pattern_fact(decompose(_,_,P)) :- contains_constructor(P).
constructor_pattern_fact(arm(_,_,P)) :- contains_constructor(P).

contains_constructor(variant(_,_)).
contains_constructor(fields(Fields)) :- member(_-P,Fields), contains_constructor(P).

index_syntax(T,node(F,N,Form,Children,_,_,_)) :- !,
    trie_insert(T,expr(N),expr(F,Form,Children)).
index_syntax(T,defer_layout(Container,Lines)) :- !,
    trie_insert(T,layout(Container),Lines).
index_syntax(T,root(_,let(binding(Key,Name),Annotation),N)) :- !,
    ( Annotation == none -> Annotated = false ; Annotated = true ),
    trie_insert(T,root_pattern(N),let(N,Annotated)-binding(Key,Name)).
index_syntax(_,_).

pattern_visibility(I,F,Origin,Fields,Status) :-
    ( trie_lookup(I,pattern_visibility(F,Origin,Fields),Found) -> Status = Found
    ; Status = unknown ).

binding_visibility(I,F,Key,Status) :-
    ( trie_lookup(I,pattern_binding_visibility(F,Key),Found) -> Status = Found
    ; Status = unknown ).

collect_root(I,T,signature(F,_,Params,_,_,_),Before,body(F,Params,[])) :- !,
    walk_body(I,T,Before).
collect_root(I,T,handler_clause(F,_,_,Params,_,_),Before,body(F,Params,[])) :- !,
    walk_body(I,T,Before).
collect_root(I,T,module_initializer(F,_,_),Before,body(F,[],[])) :- !,
    walk_body(I,T,Before).
collect_root(_,_,root(F,_,N),body(F,Params,Reverse),body(F,Params,[N|Reverse])) :- !.
collect_root(_,_,_,State,State).

walk_body(_,_,none).
walk_body(I,T,body(F,Params,Reverse)) :-
    parameter_scope(Params,Scope), reverse(Reverse,Roots),
    % No later pattern can rely on a scope or capture from an unchecked
    % suffix. Patterns already visited preceded the incomplete boundary.
    catch(walk_lines(context(I,T,F),none,F,Scope,Roots), missing_defer_layout, true).

parameter_scope(Params,Scope) :-
    empty_assoc(Empty), foldl(parameter_name,Params,Empty,Scope).

parameter_name(param(Key,Name,_,_),Before,After) :-
    ( valid_binding_name(Name), \+ get_assoc(Name,Before,_) ->
        put_assoc(Name,Before,binding(Key),After)
    ; After = Before ).

line_pattern(context(I,T,_),N,Pattern) :-
    ( trie_lookup(T,root_pattern(N),P) -> Pattern = P
    ; trie_lookup(I,decompose(N),let(Annotated,P)) -> Pattern = let(N,Annotated)-P
    ; Pattern = none ).

walk_lines(Context,Boundary,Container,Before,Roots) :-
    Context = context(I,T,_),
    ( trie_lookup(T,layout(Container),Lines) ->
        ( phrase(layout_roots(Lines,I,false),Roots) ->
            walk_layout(Lines,Context,Boundary,Before)
        ; throw(missing_defer_layout) )
    ; walk_plain_lines(Roots,Context,Boundary,Before) ).

% Check the witness against the flattened expression tree and the direct
% markers. Marker order alone cannot distinguish nesting from siblings.
layout_roots([],_,_) --> [].
layout_roots([line(N)|Lines],I,Deferred) --> [N],
    { direct_defer_line(I,N,Deferred) }, layout_roots(Lines,I,Deferred).
layout_roots([defer(Body)|Lines],I,Deferred) -->
    layout_roots(Body,I,true), layout_roots(Lines,I,Deferred).

direct_defer_line(I,N,true) :- trie_lookup(I,defer_line(N),true).
direct_defer_line(I,N,false) :- \+ trie_lookup(I,defer_line(N),true).

walk_plain_lines([],_,_,_).
walk_plain_lines([N|Ns],Context,Boundary,Before) :-
    Context = context(I,_,_),
    ( direct_defer_line(I,N,false) -> walk_line(Context,Boundary,N,Before,After)
    ; throw(missing_defer_layout) ),
    walk_plain_lines(Ns,Context,Boundary,After).

walk_layout([],_,_,_).
walk_layout([line(N)|Lines],Context,Boundary,Before) :-
    walk_line(Context,Boundary,N,Before,After),
    walk_layout(Lines,Context,Boundary,After).
walk_layout([defer(Body)|Lines],Context,Boundary,Before) :-
    walk_layout(Body,Context,defer(Before),Before),
    walk_layout(Lines,Context,Boundary,Before).

walk_line(Context,Boundary,N,Before,After) :-
    walk_expr(Context,Boundary,Before,N),
    line_pattern(Context,N,Pattern), bind_pattern(Context,Pattern,Before,After).

walk_expr(Context,Boundary,Scope,N) :-
    Context = context(_,T,F),
    ( trie_lookup(T,expr(N),expr(F,K,Children)), \+ trie_lookup(T,visited(N),true) ->
        trie_insert(T,visited(N),true), capture_read(Context,Boundary,Scope,K,N),
        walk_children(K,Children,Context,Boundary,Scope,N)
    ; true ).

walk_children(K,Children,C,Boundary,Scope,N) :-
    memberchk(K,[begin,branch]), !,
    walk_lines(C,Boundary,N,Scope,Children).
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
    index_branch_visibility(I,T,F,Origin,[],Pattern,Before),
    pattern_names(Pattern,Names,[]),
    % Only an admitted declaration can supply a later read. A rejected
    % spelling does not replace the previous declaration in the scope.
    foldl(publish_name(I,T,F,Origin),Names,Before,After).

% Whole constructor selection checks its names against the scope at pattern
% entry. Record siblings outside that constructor do not participate in
% that check, but can still prevent a particular binder from being published.
index_branch_visibility(I,T,F,Origin,Rev,fields(Fields),Before) :- !,
    forall(member(Label-P,Fields),
           index_branch_visibility(I,T,F,Origin,[field(Label)|Rev],P,Before)).
index_branch_visibility(I,T,F,Origin,Rev,Pattern,Before) :-
    Pattern = variant(_,_), reverse(Rev,Fields),
    trie_lookup(I,divisor_pattern_branch(Origin,Fields),Pattern), !,
    pattern_names(Pattern,Names,[]),
    foldl(check_branch_name(T,Origin),Names,state(Before,compatible),state(_,Status)),
    trie_update(I,pattern_visibility(F,Origin,Fields),Status).
index_branch_visibility(_,_,_,_,_,_,_).

check_branch_name(T,Origin,Name-Key,state(Before,Earlier),state(After,Combined)) :-
    bind_name(T,Origin,Name,Key,Before,After,Status), combine_status(Earlier,Status,Combined).

publish_name(I,T,F,Origin,Name-Key,Before,After) :-
    bind_name(T,Origin,Name,Key,Before,After,Status),
    ( trie_lookup(I,divisor_binding(Key),binding(Origin,_,branch(_))) ->
        trie_insert(I,pattern_binding_visibility(F,Key),Status)
    ; true ).

bind_name(T,Origin,Name,Key,Before,After,Status) :-
    visible_name(Before,Name,Visible),
    ( \+ valid_binding_name(Name) -> Status = incompatible, After = Before
    ; binding_status(T,Origin,Visible,Status),
      ( Status == compatible -> put_assoc(Name,Before,binding(Key),After)
      ; Status == unknown ->
          presence(Visible,Present), put_assoc(Name,Before,ambiguous(Present),After)
      ; After = Before ) ).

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
