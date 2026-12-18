:- module(handler_certificates,[index_handler_node/2,index_handler_arguments/5,check_refused_handler_argument/3,remember_handler_root/6,check_handle/6,mark_handler_body_scope/2,residual_call_effects/4]).
:- use_module('typing-model.pl').
:- use_module('observed-types.pl').
:- use_module('type-terms.pl').
:- use_module('constructor-certificates.pl',[selected_fixed_nullary/4]).
:- use_module('operator-certificates.pl',[integer_evaluation/5]).
:- use_module(library(assoc),[empty_assoc/1,get_assoc/3,put_assoc/4]).
:- use_module(library(ordsets),[ord_add_element/3]).

% Index only candidate subtrees, using the wire's preorder. All expressions
% are still counted separately by the ordinary certificate traversal.
index_handler_node(I,node(F,N,K,Children,_,Actual,Effects)) :-
    ( K = handle(_) ; trie_lookup(I,handler_child(N),true) ), !,
    trie_insert(I,handler_node(N),seen(F,K,Children,Actual,Effects)),
    ( K = local(Key,_) -> trie_update(I,handler_read(F,Key),true)
    ; tree_form(K) ->
        forall(member(C,Children),trie_update(I,handler_child(C),true))
    ; true ).
index_handler_node(_,_).

% This is an admission-only obligation. A refused argument supplies no
% value to its construction; its independent evaluation effects are separate.
index_handler_arguments(I,N,Pos,Args,Observed) :-
    forall(member(Arg,Args),trie_insert(I,handler_argument_owner(Arg),entry(N,Pos,Observed))).

check_refused_handler_argument(I,Path,Arg) :-
    ( trie_lookup(I,handler_argument_owner(Arg),entry(N,Pos,Observed)) ->
        compare_admission(Path,decision(N,entry(Pos),false,Observed))
    ; true ).

% The per-use row is retained at the call's node. A handler's own argument
% effects and declaration effects have different sites, hence do not add
% labels to this call's row. Stop at a transaction or an unknown handler.
mark_handler_body_scope(I,node(_,N,K,Children,_,_,_)) :-
    ( trie_lookup(I,defer_line(N),true) -> true
    ; K = handle(Count), Children = [Body|_],
      ( trie_lookup(I,handler_body_scope(N),Outer) -> true
      ; \+ trie_lookup(I,conditional_effect(N),true), Outer = [] ) ->
        ( Count > 0, Count =< 32,
          handler_scope_entries(I,N,0,Count,Entries,Arguments,[]),
          Children = [Body|Arguments] ->
            mark_entry_scopes(I,Entries,Outer,Removed),
            trie_insert(I,handler_body_scope(Body),Removed)
        ; true )
    ; transparent_body_edge(K), trie_lookup(I,handler_body_scope(N),Scope) ->
        forall(member(C,Children),trie_insert(I,handler_body_scope(C),Scope))
    ; true ).

transparent_body_edge(begin).
transparent_body_edge(branch).
transparent_body_edge(if).
transparent_body_edge(match).

handler_scope_entries(_,_,N,N,[],Args,Args) :- !.
handler_scope_entries(I,Handle,N,Count,[Label-Ids|Entries],Args,End) :-
    trie_lookup(I,handler_entry(Handle,N),entry(_,Label,_,_,Ids,true)), label(Label),
    append(Ids,Rest,Args),
    Next is N+1, handler_scope_entries(I,Handle,Next,Count,Entries,Rest,End).

% In entry i's arguments only strictly outer entries have been installed.
% An enclosing invocation or a more complex construction expression is not
% traversed here. The scope for ordinary calls is still the handled body only.
mark_entry_scopes(_,[],Scope,Scope).
mark_entry_scopes(I,[Label-Ids|Entries],Outer,Removed) :-
    forall((member(Id,Ids), trie_lookup(I,node(Id),value(_,perform(_,_),_,_))),
        trie_insert(I,handler_argument_scope(Id),Outer)),
    ord_add_element(Outer,Label,Next),
    mark_entry_scopes(I,Entries,Next,Removed).

residual_call_effects(Rules,Labels,Removed,Residual) :-
    bits(Labels,Labels,All), bits(Labels,Removed,Mask),
    once(derive(Rules,residual(All,Mask,Retained),_)),
    labels(Labels,Retained,Residual).

tree_form(handle(_)).
tree_form(perform(_,_)).
tree_form(call).
tree_form(begin).
tree_form(if).
tree_form(branch).
tree_form(binary(Op)) :- handler_integer_operator(Op).

handler_integer_operator('Add').
handler_integer_operator('Subtract').
handler_integer_operator('Multiply').
handler_integer_operator('Divide').
handler_integer_operator('Remainder').

% Keep only roots referenced from a modeled handler subtree. Use the
% declaration's source order, not numeric ordering of expression IDs.
remember_handler_root(Rules,I,Path,root(F,let(binding(Key,Name),none),N),
        node(F,N,K,Children,none,Actual,_),false) :-
    trie_lookup(I,handler_read(F,Key),true),
    \+ trie_lookup(I,deferred(N),true),
    root_initializer(K,I,N,Children),
    tree_form(K,Rules,I,scope(F,none,unused,Path),N,0,Children,T,_,Checks,[]), !,
    maplist(compare_admission(Path),Checks),
    ( observed_type(Actual,T) -> trie_insert(I,handler_root(F,Key),binding(Name,T))
    ; invalid(Path,N,handler_initializer(T,Actual)) ).
remember_handler_root(_,_,_,_,_,_).

root_initializer(K,_,_,[]) :- modeled_feature(literal(K)).
root_initializer(name(_),_,_,[]).
root_initializer(call,I,N,[_]) :-
    trie_lookup(I,decision(N),decision(_,some(D),_,_,_)),
    \+ trie_lookup(I,local_target(N),_),
    \+ trie_lookup(I,inferred_result(D),true).

check_handle(Rules,I,Path,node(F,N,handle(_),_,_,_,_),Failed,Status) :-
    ( Failed == false, \+ trie_lookup(I,arm(N),_), \+ trie_lookup(I,deferred(N),true) ->
        Reads = ordinary
    ; Reads = none ),
    ( enclosing_handler_scope(I,N,Failed,Removed), empty_assoc(Locals),
      tree(Rules,I,scope(F,Reads,Locals,Path),N,64,T,Retained,Checks,Nodes) ->
        handler_retained(Rules,Retained,Removed,Expected),
        maplist(compare_admission(Path),Checks),
        % The checker attributes residual effects at their producing nodes.
        % Recovery may discard the value without discarding these rows.
        findall(L,(member(Id-_,Nodes),trie_lookup(I,handler_node(Id),seen(_,_,_,_,Labels)),member(L,Labels)),All),
        sort(All,Actual),
        ( Expected == Actual -> true ; invalid(Path,N,handler_result(T,Expected,Actual)) ),
        ( member(decision(_,_,false,_),Checks) -> Status = refused
        ; maplist(compare_result(I,Path),Nodes), Status = admitted )
    ; Status = unsupported ).

handler_retained(_,Labels,[],Labels) :- !.
handler_retained(Rules,Labels,Removed,Residual) :-
    residual_call_effects(Rules,Labels,Removed,Residual).

% A selected outer handler can remove part of the inner row even when its
% own body is not modeled. An accepted ordinary argument preserves the row.
% Other effect boundaries may have discarded it during recovery.
enclosing_handler_scope(I,N,Failed,Removed) :-
    ( trie_lookup(I,conditional_effect(N),true) ->
        Failed == false, \+ trie_lookup(I,deferred(N),true),
        ( trie_lookup(I,handler_body_scope(N),Removed) -> true
        ; trie_lookup(I,committed_argument_effect(N),true), Removed = [] )
    ; Removed = [] ).

% View used in this adapter: type, pre-handler effects, and a list of
% observations to compare. Neither observed result types nor observed
% effects supply a premise of a derivation.
tree(Rules,I,Scope,N,Depth,T,Effects,Checks,[N-T|Nodes]) :-
    Scope = scope(F,_,_,Path),
    Depth > 0, Next is Depth - 1,
    trie_lookup(I,handler_node(N),seen(F,K,Children,_,_)),
    ( trie_lookup(I,defer_line(N),true) -> Here = scope(F,none,unused,Path) ; Here = Scope ),
    tree_form(K,Rules,I,Here,N,Next,Children,T,Effects,Checks,Nodes).

tree_form(K,Rules,_,_,_,_,[],T,[],[],[]) :-
    modeled_feature(literal(K)),
    once(derive(Rules,synth([],literal(K),T,row([],[])),_)).
tree_form(name(_),Rules,I,_,N,_,[],T,[],[],[]) :-
    selected_fixed_nullary(Rules,I,N,T).
% A proven earlier initializer or a written non-variadic parameter
% supplies the type independently of the read's hint and result. The
% traversal never enters a match or carries these bindings into cleanup.
tree_form(local(Key,Name),Rules,I,scope(F,ordinary,Locals,_),_,_,[],T,[],[],[]) :-
    ( get_assoc(Key,Locals,binding(Name,T)) -> true
    ; trie_lookup(I,handler_root(F,Key),binding(Name,T)) -> true
    ; \+ trie_lookup(I,omitted_parameter(F,Key),true),
      trie_lookup(I,parameter_wire(F,Key),written(Name,Wire)), observed_type(Wire,T) ),
    modeled_feature(local(T)),
    once(derive(Rules,synth(bound(Key,T),local(Key),T,row([],[])),_)).
tree_form(perform(_,Name),Rules,I,Scope,N,Depth,Ids,T,Effects,Checks,Nodes) :-
    trie_lookup(I,performed(N),operation(Effect,Name,Observed)),
    trie_lookup(I,operation_signature(Effect,Name),signature(Raw,Result)),
    maplist(observed_type,Raw,Ps), observed_type(Result,T),
    inputs(Rules,I,Scope,Depth,Ids,As,ArgEffects,Prior,Nodes),
    modeled_feature(scoped_direct(I,Ps,T,As)), label(Effect),
    once(derive_scoped(Rules,I,synth(operation(Effect,Name,Ps,T),perform(Name,As),T,row([ref(nominal,Effect)],[])),_)),
    sort([Effect|ArgEffects],Effects),
    Checks = [decision(N,operation,true,Observed)|Prior].
tree_form(call,Rules,I,Scope,N,Depth,[C|Ids],T,Effects,Checks,Nodes) :-
    Scope = scope(F,_,_,_),
    trie_lookup(I,decision(N),decision(_,some(D),_,Observed,_)),
    \+ trie_lookup(I,binders(D),_),
    trie_lookup(I,node(C),value(F,name([_|_]),_,_)),
    trie_lookup(I,signature(D),signature(_,Params,Result,Labels)),
    maplist(fixed_parameter,Params,Ps), observed_type(Result,T), maplist(label,Labels),
    inputs(Rules,I,Scope,Depth,Ids,As,ArgEffects,Prior,Nodes),
    modeled_feature(scoped_direct(I,Ps,T,As)),
    once(derive_scoped(Rules,I,fixed_arguments(Ps,As),_)),
    append(Labels,ArgEffects,Total), sort(Total,Effects),
    Checks = [decision(N,call,true,Observed)|Prior].
% Use the independently derived operand types; the observed operation
% result is not evidence that a value was admitted. The integer evaluator
% uses token values and resolved tree shapes, not the refusal observation.
tree_form(binary(Op),Rules,I,Scope,N,Depth,Ids,int,Effects,Checks,Nodes) :-
    handler_integer_operator(Op), Ids = [_,Right],
    inputs(Rules,I,Scope,Depth,Ids,[arg(int,accepted),arg(int,accepted)],Effects,Prior,Nodes),
    once(derive(Rules,operator(binary(Op),[int,int],ordinary,int),_)),
    handler_divisor_check(Op,Rules,I,Scope,N,Right,Prior,Checks).
tree_form(Kind,Rules,I,F,_,Depth,Ids,T,Effects,Checks,Nodes) :-
    memberchk(Kind,[begin,branch]),
    length(Ids,Count), Count =< 32,
    block_lines(Rules,I,F,Depth,Ids,Lines,All,Checks,Nodes),
    sort(All,Universe), length(Universe,Width), Width =< 16,
    bits(Universe,[],Zero), maplist(block_bits(Universe),Lines,Steps),
    once(derive(Rules,handler_block(Zero,Steps,T,Retained),_)),
    labels(Universe,Retained,Effects).
% Explicit two-way branches. Both arms and the condition contribute to the
% static row, irrespective of which arm is chosen at runtime.
tree_form(if,Rules,I,Scope,N,Depth,[Cond,Then,Else],T,Effects,Checks,Nodes) :-
    Scope = scope(F,_,_,_),
    trie_lookup(I,node(Then),value(F,branch,_,_)),
    trie_lookup(I,node(Else),value(F,branch,_,_)),
    tree(Rules,I,Scope,Cond,Depth,C,CE,CC,CN),
    tree(Rules,I,Scope,Then,Depth,A,AE,AC,AN),
    tree(Rules,I,Scope,Else,Depth,B,BE,BC,BN),
    append([CE,AE,BE],All), sort(All,Universe), length(Universe,W), W =< 16,
    bits(Universe,CE,CB), bits(Universe,AE,AB), bits(Universe,BE,BB),
    trie_lookup(I,node(N),value(F,if,Expected,_)),
    conditional_hint(Expected,A,B),
    once(derive(Rules,handler_conditional(body(C,CB),body(A,AB),body(B,BB),T,Retained),_)),
    labels(Universe,Retained,Effects),
    append([CC,AC,BC],Checks), append([CN,AN,BN],Nodes).

tree_form(handle(Count),Rules,I,F,N,Depth,[Body|Args],T,Effects,Checks,Nodes) :-
    Count > 0,
    entries(Rules,I,F,N,Depth,0,Count,Entries,Args,EntryChecks,ArgNodes),
    tree(Rules,I,F,Body,Depth,Inner,BodyEffects,BodyChecks,BodyNodes),
    % One finite label universe per handler. Effect identities are selected
    % before typing; no same-spelling comparison of written paths is needed.
    maplist(entry_labels,Entries,Labels), append([BodyEffects|Labels],All), sort(All,Universe),
    bits(Universe,BodyEffects,BodyBits), maplist(entry_bits(Universe),Entries,Steps),
    once(derive(Rules,handle_result(Steps,body(Inner,BodyBits),T,Retained),_)),
    labels(Universe,Retained,Effects),
    append(EntryChecks,BodyChecks,Checks), append(BodyNodes,ArgNodes,Nodes).

handler_divisor_check(Op,Rules,I,scope(F,_,_,Path),N,Right,Prior,Checks) :-
    ( modeled_feature(divisor(Op,dynamic)) ->
        Ref = source_integer(F,Right),
        integer_evaluation(Rules,I,Path,Ref,Evaluation), Evaluation \== missing,
        ( once(derive_scoped(Rules,I,divisor_admission(Op,Ref),_)) -> Admit = true
        ; once(derive_scoped(Rules,I,divisor_refusal(Op,Ref),_)), Admit = false ),
        ( trie_lookup(I,refused_divisor(Right),Op) -> Observed = false ; Observed = true ),
        Checks = [decision(N,divisor(Op),Admit,Observed)|Prior]
    ; Checks = Prior ).

% A complete expected type can change conditional synthesis. This fragment
% uses context-free synthesis or an expectation identical to both branches.
conditional_hint(none,_,_).
conditional_hint(Wire,T,T) :- Wire \== none, observed_type(Wire,T).

entries(_,_,_,_,_,Count,Count,[],[],[],[]).
entries(Rules,I,F,N,Depth,Pos,Count,[entry(Mask,A,Declared)|Entries],Ids,Checks,Nodes) :-
    Pos < Count, Next is Pos+1,
    trie_lookup(I,handler_entry(N,Pos),entry(_,E,Raw,D,ArgIds,Observed)),
    append(ArgIds,Rest,Ids), label(E), maplist(label,D), maplist(observed_type,Raw,Ps),
    inputs(Rules,I,F,Depth,ArgIds,As,A,ArgChecks,ArgNodes,construction),
    modeled_feature(scoped_direct(I,Ps,unit,As)),
    ( once(derive_scoped(Rules,I,handler_arguments(Ps,As),_)) -> Admit = true ; Admit = false ),
    % A refused declared input removes the mask and declaration row.
    % Surplus arguments still participate in admission and evaluation effects.
    ( refused_required_argument(Ps,As) -> Mask = [], Declared = []
    ; Mask = [E], Declared = D ),
    entries(Rules,I,F,N,Depth,Next,Count,Entries,Rest,OtherChecks,OtherNodes),
    append([decision(N,entry(Pos),Admit,Observed)|ArgChecks],OtherChecks,Checks),
    append(ArgNodes,OtherNodes,Nodes).

refused_required_argument([_|_],[arg(_,rejected)|_]) :- !.
refused_required_argument([_|Ps],[_|As]) :- refused_required_argument(Ps,As).

inputs(Rules,I,F,Depth,Ids,As,Effects,Checks,Nodes) :-
    inputs(Rules,I,F,Depth,Ids,As,Effects,Checks,Nodes,ordinary).

inputs(_,_,_,_,[],[],[],[],[],_).
inputs(Rules,I,F,Depth,[N|Ids],[arg(T,Status)|As],Effects,Checks,Nodes,Mode) :-
    tree(Rules,I,F,N,Depth,T,Here,Local,Own),
    argument_status(Mode,Local,Status),
    inputs(Rules,I,F,Depth,Ids,As,There,Other,Rest,Mode),
    append(Here,There,Total), sort(Total,Effects),
    append(Local,Other,Checks), append(Own,Rest,Nodes).

% A rejected ordinary invocation can itself change the row attribution.
% Only follow a divisor refusal through modeled construction arguments,
% not through other recovery boundaries such as failed nested handlers.
argument_status(Mode,Checks,Status) :-
    ( \+ memberchk(decision(_,_,false,_),Checks) -> Status = accepted
    ; Mode == construction,
      forall(member(decision(_,Kind,false,_),Checks),divisor_decision(Kind)), Status = rejected ).

divisor_decision(divisor(_)).

% Direct defer and declaration markers are distinct from inherited scopes.
% Defer roots are flattened in source order, but all their effects still
% contribute to the enclosing begin. Only the outer line's value is ignored.
block_lines(_,_,_,_,[],[],[],[],[]).
block_lines(Rules,I,F,Depth,[N|Ids],[line(Mode,T,Here)|Lines],Effects,Checks,Nodes) :-
    tree(Rules,I,F,N,Depth,T,Here,Local,Own),
    ( trie_lookup(I,defer_line(N),true) -> Mode = statement, Next = F
    ; trie_lookup(I,decompose(N),Declaration) ->
        Declaration = let(false,binding(Key,Name)), Mode = statement,
        remember_block_binding(F,Key,Name,T,Next)
    ; Mode = expr, Next = F ),
    block_lines(Rules,I,Next,Depth,Ids,Lines,There,Other,Rest),
    append(Here,There,Effects), append(Local,Other,Checks), append(Own,Rest,Nodes).

% Advance only this block's lexical scope. Sibling branches start with the
% same incoming scope, and deferred roots never seed or read these bindings.
remember_block_binding(scope(F,ordinary,Locals,Path),Key,Name,T,scope(F,ordinary,Next,Path)) :- !,
    put_assoc(Key,Locals,binding(Name,T),Next).
remember_block_binding(Scope,_,_,_,Scope).

block_bits(U,line(Mode,T,Labels),line(Mode,T,Bits)) :- bits(U,Labels,Bits).

fixed_parameter(param(_,_,false,W),T) :- observed_type(W,T).
label(L) :- atom(L), \+ sub_atom(L,0,3,_,'...').
entry_labels(entry(Mask,A,D),Labels) :- append([Mask,A,D],Labels).
entry_bits(U,entry(Mask,A,D),entry(Removed,Args,Declared)) :-
    bits(U,Mask,Removed), bits(U,A,Args), bits(U,D,Declared).
bits(U,L,Bs) :- maplist(bit(L),U,Bs).
bit(Labels,L,B) :- ( memberchk(L,Labels) -> B = yes ; B = no ).
labels([],[],[]).
labels([L|Ls],[yes|Bs],[L|Es]) :- labels(Ls,Bs,Es).
labels([_|Ls],[no|Bs],Es) :- labels(Ls,Bs,Es).

compare_admission(Path,decision(N,K,Expected,Actual)) :-
    ( Expected == Actual -> true ; invalid(Path,N,handler_admission(K,Expected,Actual)) ).
compare_result(I,Path,N-T) :-
    trie_lookup(I,handler_node(N),seen(_,_,_,Actual,_)),
    ( observed_type(Actual,T) -> true ; invalid(Path,N,handler_type(T,Actual)) ).

invalid(Path,N,Fact) :- throw(error(invalid_certificate(Path,N,Fact),
    'Check the selected handler, context types and ordered retained effects against effects.md')).
