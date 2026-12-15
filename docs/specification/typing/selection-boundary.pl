:- module(selection_boundary,[blocked_call/5,blocked_value/4]).

% These predicates consume the exact resolver outcome. They do not resolve
% a spelling or infer failure from missing types. A selection supersedes a
% failure event at the same use.
blocked_call(I,F,Call,Callee,Reason) :-
    target_name(I,F,Callee,Name),
    blocked_use(I,Callee,Name,call_target,Reason),
    \+ call_has_selection(I,Call).

blocked_value(I,F,Expr,Reason) :-
    target_name(I,F,Expr,Name),
    blocked_use(I,Expr,Name,value,Reason).

% The resolver can diagnose either the name or its explicit type application.
target_name(I,F,Id,Name) :-
    trie_lookup(I,node(Id),value(F,Kind,_,_)),
    ( Kind = name(_) -> Name = Id
    ; Kind = apply(_), trie_lookup(I,applied(Id),Name),
      trie_lookup(I,node(Name),value(F,name(_),_,_)) ).

blocked_use(I,Expr,Name,Namespace,Reason) :-
    ( event(I,Expr,Namespace,Reason) ; Expr \== Name, event(I,Name,Namespace,Reason) ), !,
    \+ selected_use(I,Expr), \+ selected_use(I,Name).

event(I,Id,Namespace,Reason) :-
    ( trie_lookup(I,blocked_selection(Id,Namespace,unresolved),true) -> Reason = unresolved_selection
    ; trie_lookup(I,blocked_selection(Id,Namespace,ambiguous),true) -> Reason = ambiguous_selection ).

call_has_selection(I,Id) :-
    ( trie_lookup(I,decision(Id),decision(_,Origin,_,_,_)), Origin \== none
    ; trie_lookup(I,pipeline_decision(Id),decision(_,Origin,_,_,_)), Origin \== none
    ; trie_lookup(I,selected_constructor(Id),_) ), !.

selected_use(I,Id) :-
    ( trie_lookup(I,reference(Id),_)
    ; trie_lookup(I,module_value_reference(Id),_)
    ; trie_lookup(I,selected_constructor(Id),_)
    ; trie_lookup(I,local_target(Id),_)
    ; trie_lookup(I,helper(Id),_)
    ; trie_lookup(I,value_instance(Id),_)
    ; trie_lookup(I,selected_fixed_alias(Id),_)
    ; trie_lookup(I,selected_scheme_alias(Id),_)
    ; trie_lookup(I,selected_constructor_alias(Id),_)
    ; trie_lookup(I,scheme_alias_initializer(Id),_)
    ; trie_lookup(I,instance(Id),_) ), !.
