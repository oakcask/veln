:- module(private_flow,[private_slots/5]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('source-joins.pl').
:- use_module('source-payloads.pl').
:- use_module('collection-certificates.pl',[columns/3]).
:- use_module('observed-types.pl').
:- use_module('function-values.pl',[callable_parameters/3]).
:- use_module('constructor-certificates.pl',[constructor_node/5,inferred_declaration/4,payload_contribution/4]).
:- use_module('direct-calls.pl',[explicit/2]).
:- use_module('operator-certificates.pl',[direct_divisor_refusal/5]).

% Each vertex has a finite set of scalar witnesses at bounded field paths.
% Recursive callers share the table, but separate sources never share IDs.
:- table flow/3, selected_producer/5, factory/4, pending_return/5.

private_slots(Rules,Index,Path,Facts,Statuses) :-
    ( needs_graph(Facts) ->
        setup_call_cleanup(trie_new(G),
            once(compare_slots(G,Rules,Index,Path,Facts,Statuses)),
            ( abolish_table_subgoals(flow(G,_,_)),
              abolish_table_subgoals(factory(G,_,_,_)),
              abolish_table_subgoals(pending_return(G,_,_,_,_)),
              abolish_table_subgoals(selected_producer(G,_,_,_,_)), trie_destroy(G) ))
    ; Statuses = [] ).

needs_graph(Facts) :- memberchk(omitted(_,_,_),Facts), !.
needs_graph(Facts) :- memberchk(local_target(_,_),Facts), memberchk(source_adt(_,_,_),Facts).

compare_slots(G,Rules,Index,Path,Facts,Statuses) :-
    flow_rules(Rules,Subset), trie_insert(G,rules,Subset),
    findall(slot(V,T),slot(Facts,Index,Path,V,T),Slots),
    maplist(mark_slot(G),Slots),
    forall(member(deferred(N),Facts),mark_deferred(G,Index,N)),
    maplist(connect(G,Index),Facts),
    maplist(seed_explicit_scalar(G,Index,Rules,Path),Facts),
    saved_callbacks(G,Index,Rules,Path,Facts),
    maplist(connect_tail(G,Index,Rules,Path),Slots),
    callback_inputs(G,Index,Rules,Facts),
    check_producers(G,Rules,Index,Path,Facts),
    maplist(compare_slot(G,Index,Rules,Path),Slots,Statuses).

% Keep large unrelated rule families out of the table keys and answers.
flow_rules(tracked(Rules,Seen),tracked(Subset,Seen)) :- flow_rules(Rules,Subset).
flow_rules(indexed(Assoc),Subset) :-
    get_assoc(transport/3,Assoc,Carriers), get_assoc(constraint/2,Assoc,Constraints),
    get_assoc(alternatives/2,Assoc,Joins), get_assoc(same_witnesses/2,Assoc,Same),
    get_assoc(refused_inputs/1,Assoc,Refusals),
    append([Carriers,Constraints,Joins,Same,Refusals],Subset).

slot(Facts,I,Path,V,T) :-
    member(omitted(F,Keys,Return),Facts),
    ( trie_lookup(I,signature(F),signature(_,Ps,R,_)),
      findall(K,(member(param(K,_,_,_),Ps),memberchk(K,Keys)),Keys) -> true
    ; invalid(Path,F,unknown_omitted_parameters(Keys)) ),
    ( member(K,Keys), memberchk(param(K,_,_,T),Ps), V = binding(K)
    ; Return == true, V = result(F), T = R ).

mark_slot(G,slot(V,_)) :- trie_insert(G,omitted(V),true).

mark_deferred(G,I,N) :-
    trie_insert(G,deferred(N),true),
    ( trie_lookup(I,node(N),value(F,_,_,_)) -> trie_update(G,has_deferred_line(F),true)
    ; true ).

connect_tail(G,I,Rules,Path,slot(V,_)) :-
    ( V = result(F), trie_lookup(G,tail(F),Tail) ->
        ( Tail = expr(N) ->
            ( trie_lookup(G,has_deferred_line(F),true), pending_return(G,I,F,N,[]) ->
                trie_insert(G,unverified_return(F),true)
            ; once(refused_match_prefix(G,I,Rules,Path,F,N)) -> exclude(G,V)
            ; edge(G,N,result,V) )
        ; Tail == other, once(derive(Rules,synth([],body(empty),T,row([],[])),_)),
          expectation(G,T,V) )
    ; true ).

% A deferred line at any depth can be an evaluation prerequisite for a
% provisional body result. Scalar flow does not check that evaluation. Set
% the boundary only if the selected tail can lead back to the omitted result:
% a discarded recursive call, or a call in an unselected field, isn't enough.
pending_return(G,I,F,N,Fields) :-
    integer(N), trie_lookup(I,decision(N),decision(_,some(D),_,_,_)),
    ( D == F
    ; D \== F, trie_lookup(G,omitted(result(D)),true), trie_lookup(G,tail(D),expr(Tail)),
      pending_return(G,I,F,Tail,Fields) ).
pending_return(G,I,F,N,Fields) :-
    trie_lookup(G,count(N),Count), between(1,Count,J), trie_lookup(G,input(N,J),from(From,Kind)),
    % Follow syntax carriers, not edges derived from call admission or use
    % context. In particular a call's selected declaration is read above.
    \+ memberchk(Kind,[wrapper,result,parameter,caller,callback(direct),callback(local)]),
    \+ (Kind == block, trie_lookup(G,deferred(From),true)),
    trie_lookup(G,rules,Rules),
    derive(Rules,transport(Kind,evidence(Next,unit,accepted),evidence(Fields,unit,accepted)),_),
    length(Next,Depth), Depth =< 8,
    pending_return(G,I,F,From,Next).

% A value test depends on the evaluation before the scrutinee's tail.
% Inspect the prefix independently of any refusal in the tail's fields.
% These witnesses cover a direct match tail: a refused non-final block line,
% or a whole-result prerequisite in a joined local's initializer.
refused_match_prefix(G,I,Rules,Path,F,N) :-
    trie_lookup(G,scrutinee(N),match(Base,Arms)),
    match_tests_value(I,N,Arms),
    refused_scrutinee_prefix(G,I,Rules,Path,F,Base).

refused_scrutinee_prefix(_,I,Rules,Path,F,Base) :-
    trie_lookup(I,node(Base),value(F,begin,_,_)),
    trie_lookup(I,numeric_shape_children(Base),Lines),
    append(_, [Line,_|_], Lines),
    \+ trie_lookup(I,defer_line(Line),true),
    direct_divisor_refusal(Rules,I,Path,F,Line).
refused_scrutinee_prefix(G,I,Rules,Path,F,Base) :-
    trie_lookup(I,node(Base),value(F,local(K,_),_,_)),
    trie_lookup(G,initializer(F,K),Init),
    trie_lookup(G,conditional(Init),[_,Then,Else]),
    member(Branch,[Then,Else]), trie_lookup(G,single_line(Branch),Selection),
    % Crossing the inner match requires evaluating its scrutinee even if an
    % arm can supply the joined local's type without testing that scrutinee.
    trie_lookup(G,scrutinee(Selection),match(Input,_)),
    direct_divisor_refusal(Rules,I,Path,F,Input).

match_tests_value(I,N,[Arm|Rest]) :-
    trie_lookup(I,arm(N,Arm),Pattern),
    \+ untested_pattern(Pattern),
    % Once a value test is known, further arms cannot change whether the
    % scrutinee prefix needs to be evaluated.
    ( pattern_tests_value(Pattern) -> true ; match_tests_value(I,N,Rest) ).

untested_pattern(wildcard).
untested_pattern(binding(_,_)).

pattern_tests_value(Pattern) :- memberchk(Pattern,[int,bool,float,string,unit]).
pattern_tests_value(variant(_,_)).
pattern_tests_value(fields(Fields)) :-
    member(_-Subpattern,Fields), pattern_tests_value(Subpattern).

% Store terminal declaration identities for unannotated simple bindings.
% Roots are in source order, and each local read names its resolved key.
callback_inputs(G,I,Rules,Facts) :-
    forall((member(root(F,let(binding(K,_),none),N),Facts),
            trie_lookup(I,node(N),value(F,Kind,_,_)),
            callback_target(G,I,F,N,Kind,D,Route), Ref =.. [Route,D],
            once(derive(Rules,callback_binding(Ref,unannotated,Terminal),_))),
           trie_insert(G,callback(F,K),Terminal)),
    forall((member(node(F,N,Kind,[],Context,_,[]),Facts),
            Context = fn(_,none,_,_), trie_lookup(G,checked_body(F),true),
            callback_target(G,I,F,N,Kind,D,Route), F \== D,
            \+ trie_lookup(I,binders(D),_),
            trie_lookup(I,signature(D),signature(_,Params,_,_)),
            \+ member(param(_,_,true,_),Params),
            observed_type(Context,Fn), Fn = fn(Inputs,none,_,_),
            modeled_feature(declared(Fn)), \+ sub_term(rigid(_,_),Fn),
            same_length(Params,Inputs)),
           maplist(callback_parameter(G,N,Route),Params,Inputs)).

callback_target(_,I,_,N,name(_),D,direct) :- trie_lookup(I,reference(N),D).
callback_target(G,_,F,_,local(K,_),D,local) :- trie_lookup(G,callback(F,K),D).

callback_parameter(G,N,Route,param(K,_,false,_),T) :-
    ( trie_lookup(G,omitted(binding(K)),_), modeled_feature(literal(T)) ->
        V = expected(N,K), trie_insert(G,seed(V),evidence([],T,accepted)),
        edge(G,V,callback(Route),binding(K))
    ; true ).

% Only follow one resolved reference at the actual tail. Each omitted
% result has at most one successor, so a reference cycle has no seed.
% The table key contains per-source handles, not the rule index.
factory(G,I,F,Fn) :-
    trie_lookup(G,tail(F),expr(N)), trie_lookup(I,reference(N),D),
    \+ trie_lookup(I,binders(D),_), \+ trie_lookup(I,value_instance(N),_),
    trie_lookup(I,signature(D),signature(_,Params,R,Labels)),
    \+ (member(param(K,_,_,_),Params),trie_lookup(G,omitted(binding(K)),_)),
    callable_parameters(Params,Ps,V),
    observed_type(fn(Ps,V,unit,effects(Labels)),fn(Inputs,Rest,unit,Row)),
    ( trie_lookup(G,omitted(result(D)),_) -> factory(G,I,D,Result)
    ; observed_type(R,Result) ),
    Fn = fn(Inputs,Rest,Result,Row), modeled_feature(declared(Fn)),
    \+ sub_term(rigid(_,_),Fn).

% An inferred expectation is written back onto the tail and its members.
% Use neither it nor the tail's synthesized type to reconstruct the result.
collection_result(G,I,Rules,F,T) :-
    trie_lookup(G,checked_body(F),true), trie_lookup(G,tail(F),expr(N)),
    trie_lookup(G,collection(N),members(Kind,Ids)), Ids = [_|_],
    maplist(independent_member(G,I,Rules,F),Ids,Ts),
    collection_expression(Kind,Ts,Expr),
    ( source_inference(I,Expr,Goal,T) -> derive(Rules,Goal,_)
    ; ordinary_columns(Expr), derive(Rules,synth([],Expr,T,row([],[])),_) ).

collection_result(G,I,Rules,F,T) :-
    trie_lookup(G,checked_body(F),true), trie_lookup(G,tail(F),expr(N)),
    nested_collection(G,I,Rules,F,N,4,T).

% Rebuild only bounded nonempty literals. The literal itself, or a written
% value of the same column, must account for every type argument.
nested_collection(G,I,Rules,F,N,Fuel,T) :-
    Fuel > 0, Next is Fuel-1,
    trie_lookup(I,node(N),value(F,Kind,_,_)),
    trie_lookup(G,collection(N),members(Kind,Ids)),
    Ids = [_|_], length(Ids,Count), Count =< 16,
    ( Kind == vec ->
        nested_column(G,I,Rules,F,Next,Ids,Element),
        T = adt(builtin,'Vec',[Element])
    ; Kind == dict, columns(Ids,Ks,Vs),
      nested_column(G,I,Rules,F,Next,Ks,Key),
      nested_column(G,I,Rules,F,Next,Vs,Value),
      T = adt(builtin,'Dict',[Key,Value]) ).

nested_column(G,I,Rules,F,Fuel,Ids,T) :-
    maplist(collection_input(G,I,Rules,F,Fuel),Ids,Inputs),
    findall(U,member(complete(U),Inputs),Types),
    collection_bound(I,Rules,Fuel,Types,T),
    collection_empties(Inputs,T,no).

collection_empties([],_,_).
collection_empties([complete(U)|Inputs],T,Prior) :-
    ( U = adt(builtin,'Dict',[_,_]) -> Seen = yes ; Seen = Prior ),
    collection_empties(Inputs,T,Seen).
collection_empties([empty('Vec')|Inputs],adt(builtin,'Vec',[T]),Prior) :-
    collection_empties(Inputs,adt(builtin,'Vec',[T]),Prior).
% The core still uses record([]) for {}. It needs an earlier concrete
% dictionary contribution; a later dictionary does not reclassify it.
collection_empties([empty('Dict')|Inputs],adt(builtin,'Dict',[K,V]),yes) :-
    collection_empties(Inputs,adt(builtin,'Dict',[K,V]),yes).

collection_input(G,I,Rules,F,Fuel,N,Input) :-
    trie_lookup(I,node(N),value(F,Form,_,Observed)), Observed \== none,
    ( trie_lookup(G,collection(N),members(vec,[])) -> Input = empty('Vec')
    ; ( trie_lookup(G,collection(N),members(dict,[]))
      ; Form == record([]) ) -> Input = empty('Dict')
    ; once(( independent_leaf(G,I,F,N,T)
           ; independent_member(G,I,Rules,F,N,T)
           ; nested_collection(G,I,Rules,F,N,Fuel,T) )),
      \+ sub_term(rigid(_,_),T), Input = complete(T) ).

collection_bound(I,Rules,Fuel,Types,T) :-
    Types = [First|Rest],
    ( source_inference(I,arms(Types),Goal,T) -> once(derive(Rules,Goal,_))
    ; modeled_feature(elements(Types)),
      once(derive(Rules,contributions(Rest,First,T),_)) -> true
    ; Fuel > 0, Next is Fuel-1,
      First = adt(builtin,Name,Args), length(Args,Arity),
      modeled_feature(immutable(Name,Arity)),
      maplist(immutable_arguments(Name,Args),Types,Rows),
      ( Arity == 1 -> maplist(single_argument,Rows,As),
        collection_bound(I,Rules,Next,As,A), T = adt(builtin,Name,[A])
      ; maplist(two_arguments,Rows,As,Bs), collection_bound(I,Rules,Next,As,A),
        collection_bound(I,Rules,Next,Bs,B), T = adt(builtin,Name,[A,B]) ) ).

immutable_arguments(Name,Shape,adt(builtin,Name,Args),Args) :- same_length(Shape,Args).
single_argument([T],T).
two_arguments([A,B],A,B).

% With a known contributed upper bound, no new structural type is needed.
% The independently written leaves do not read their occurrence hints or
% synthesized types. This does not infer a candidate for incomparable shapes.
contributed_vector(G,I,Rules,F,N,adt(builtin,'Vec',[T])) :-
    trie_lookup(G,checked_body(F),true), trie_lookup(G,tail(F),expr(N)),
    trie_lookup(G,collection(N),members(vec,Ids)),
    length(Ids,Count), Count >= 2, Count =< 8,
    maplist(independent_leaf(G,I,F),Ids,Ts),
    modeled_feature(contributed_inputs(Ts)),
    sort(Ts,Candidates), Candidates = [_,_|_],
    forall((member(A,Candidates),member(B,Candidates)),scoped_comparable(I,A,B)),
    findall(C,(member(C,Candidates),once(derive_scoped(Rules,I,contributed_bound(Ts,C),_))),[T]).

collection_expression(vec,Ts,vec(Ts)).
collection_expression(dict,Ts,dict(Ks,Vs)) :- columns(Ts,Ks,Vs).
ordinary_columns(vec(Ts)) :- modeled_feature(elements(Ts)).
ordinary_columns(dict(Ks,Vs)) :- modeled_feature(elements(Ks)), modeled_feature(elements(Vs)).

independent_member(G,I,Rules,F,N,T) :-
    trie_lookup(I,node(N),value(F,Kind,_,Wire)), observed_type(Wire,T), type_term(T),
    ( modeled_feature(literal(Kind)) -> T == Kind
    ; Kind = local(K,_) -> trie_lookup(G,written(F,K),Wire)
    ; Kind = name(Names) ->
        T = singleton(adt(owner(resolved,_),_,[]),_), variant_payloads(Rules,I,T,Names,[])
    ; Kind == call, trie_lookup(I,decision(N),decision(Name,some(D),true,true,[])),
      \+ trie_lookup(I,inferred_result(D),_), \+ trie_lookup(I,binders(D),_),
      trie_lookup(I,signature(D),signature(Name,[],Wire,_)) ).

% An omitted return does not fix any of these payloads. Read only independent
% leaves and selected declarations, never the tail's inferred expectation/type.
private_constructor_result(G,I,Rules,F,T) :-
    trie_lookup(G,checked_body(F),true), trie_lookup(G,tail(F),expr(N)),
    private_constructor(G,I,Rules,F,N,3,T).

private_constructor(G,I,Rules,F,N,Depth,T) :-
    Depth > 0, Next is Depth - 1,
    trie_lookup(G,constructor(N),[C|Args]),
    Args = [_|_], length(Args,L), L =< 8,
    trie_lookup(I,node(C),value(F,name(_),_,_)),
    trie_lookup(I,selected_constructor(N),Selected),
    \+ trie_lookup(I,decision(N),_),
    maplist(private_constructor_input(G,I,Rules,F,Next),Args,Ts),
    ( Selected = selected(resolved(Id),_,V),
      trie_lookup(I,payloads(Id,V),D), D = descriptor(Id,V,_,[],_) ->
        Base = adt(owner(resolved,Id),Id,[]),
        once(derive_scoped(Rules,I,check(source(Base,D),construct(V,Ts),Base,row([],[])),_)),
        T = singleton(Base,V)
    ; maplist(payload_contribution(I,Rules),Ts,Contributions),
      ( Selected = selected(resolved(Id),_,V),
        trie_lookup(I,payloads(Id,V),descriptor(Id,V,_,[B],Ps)), Ps = [B,B|Rest], maplist(=(B),Rest) ->
          repeated_column(I,Contributions,Column),
          once(derive(Rules,repeated_constructor(source(Id,V,[B],Ps),Column,T),_))
      ; \+ trie_lookup(G,value_context(F),true),
        nested_vector_payload(Rules,I,Selected,Contributions,T) -> true
      ; inferred_declaration(I,Selected,Declaration,_),
        once(derive(Rules,inferred_constructor(Declaration,Contributions,T),_)) ) ).

% Retain both contributions when one binder occurs directly and under Vec.
% Pair by declaration position before projecting the vector's element.
nested_vector_payload(Rules,I,selected(resolved(Id),_,V),Ts,T) :-
    trie_lookup(I,payloads(Id,V),descriptor(Id,V,_,[B],Ps)),
    Vec = adt(builtin,'Vec',[B]),
    ( Ps == [B,Vec] -> Ts = [Direct,adt(builtin,'Vec',[Element])]
    ; Ps == [Vec,B], Ts = [adt(builtin,'Vec',[Element]),Direct] ),
    repeated_column(I,[Direct,Element],Column),
    once(derive(Rules,vector_payload_constructor(source(Id,V,B),Column,T),_)).

repeated_column(I,Ts,Column) :-
    ( source_inference(I,arms(Ts),Column,_) -> true
    ; Ts = [First|Rest], modeled_feature(elements(Ts)), Column = contributions(Rest,First,_) ).

private_constructor_input(G,I,Rules,F,D,N,T) :-
    ( independent_leaf(G,I,F,N,T) -> true
    ; trie_lookup(I,node(N),value(F,name(_),_,_)),
      trie_lookup(I,selected_constructor(N),selected(resolved(Id),_,V)),
      trie_lookup(I,payloads(Id,V),Desc), Desc = descriptor(Id,V,_,[],[]),
      Base = adt(owner(resolved,Id),Id,[]),
      once(derive(Rules,synth(source(Base,Desc),construct(V,[]),T,row([],[])),_)) -> true
    ; \+ trie_lookup(G,value_context(F),true), nested_collection(G,I,Rules,F,N,4,T) -> true
    ; private_constructor(G,I,Rules,F,N,D,T) ).

% A checked, omitted result at a one-expression tail can get independent
% branch witnesses from literals or written parameters. Do not use the
% expectation written back onto the if or either constituent branch.
conditional_result(G,I,Rules,F,T) :-
    trie_lookup(G,checked_body(F),true), trie_lookup(G,tail(F),expr(N)),
    trie_lookup(I,node(N),value(F,if,_,_)), trie_lookup(G,conditional(N),[Guard,Then,Else]),
    independent_leaf(G,I,F,Guard,bool),
    branch_leaf(G,I,F,Then,A), branch_leaf(G,I,F,Else,B),
    Expr = conditional([bool],[A],B),
    ( source_inference(I,Expr,Goal,T) -> once(derive(Rules,Goal,_))
    ; modeled_feature(conditional([bool],[A,B])), once(derive(Rules,synth([],Expr,T,row([],[])),_)) ).

% An inferred branch type must not come from the finalized observation of
% its local or the enclosing slot. Bind the independently selected initializer
% only inside its own branch, and rebuild supported immutable values.
conditional_result(G,I,Rules,F,T) :-
    trie_lookup(G,checked_body(F),true), trie_lookup(G,tail(F),expr(N)),
    trie_lookup(G,conditional(N),[Guard,Then,Else]),
    independent_leaf(G,I,F,Guard,bool),
    scoped_branch_value(G,I,Rules,F,Then,A), scoped_branch_value(G,I,Rules,F,Else,B),
    branch_bound(Rules,I,A,B,T).

scoped_branch_value(G,I,Rules,F,Branch,T) :-
    trie_lookup(G,branch_lines(Branch),Lines),
    ( Lines = [N] -> Env = none
    ; Lines = [Init,N], trie_lookup(I,decompose(Init),let(false,binding(K,_))),
      \+ trie_lookup(G,deferred(Init),true),
      branch_value(G,I,Rules,F,none,4,Init,U), Env = bound(K,U) ),
    \+ trie_lookup(G,deferred(N),true), \+ trie_lookup(I,decompose(N),_),
    branch_value(G,I,Rules,F,Env,4,N,T).

branch_value(G,I,Rules,F,Env,Fuel,N,T) :-
    Fuel > 0, Next is Fuel-1,
    ( independent_leaf(G,I,F,N,T) -> true
    ; Env = bound(Key,T), trie_lookup(I,node(N),value(F,local(Key,_),_,_)) -> true
    ; trie_lookup(G,collection(N),members(vec,[Item])) ->
        branch_value(G,I,Rules,F,Env,Next,Item,U),
        once(derive(Rules,synth([],vec([U]),T,row([],[])),_))
    ; trie_lookup(G,constructor(N),[_,Arg]),
      trie_lookup(I,selected_constructor(N),selected(builtin,'Option','Some')) ->
        branch_value(G,I,Rules,F,Env,Next,Arg,Input),
        payload_contribution(I,Rules,Input,U),
        once(derive(Rules,inferred_constructor(builtin('Some'),[U],T),_))
    ; trie_lookup(I,node(N),value(F,name(_),_,_)),
      trie_lookup(I,selected_constructor(N),selected(resolved(Id),_,V)),
      trie_lookup(I,payloads(Id,V),D), D = descriptor(Id,V,_,[],[]),
      Base = adt(owner(resolved,Id),Id,[]),
      once(derive(Rules,synth(source(Base,D),construct(V,[]),T,row([],[])),_)) ).

branch_bound(Rules,I,A,B,T) :-
    ( A == B -> T = A
    ; A = adt(builtin,'Vec',[X]), B = adt(builtin,'Vec',[Y]) ->
        branch_bound(Rules,I,X,Y,U),
        once(derive(Rules,synth([],vec([U]),T,row([],[])),_))
    ; A = singleton(adt(builtin,'Option',[X]),'Some'),
      B = singleton(adt(builtin,'Option',[Y]),'Some') ->
        branch_bound(Rules,I,X,Y,U),
        once(derive(Rules,inferred_constructor(builtin('Some'),[U],T),_))
    ; source_inference(I,arms([A,B]),Goal,T), once(derive(Rules,Goal,_)) ).

branch_leaf(G,I,F,Branch,T) :-
    trie_lookup(G,single_line(Branch),N),
    \+ trie_lookup(I,defer_line(N),true), \+ trie_lookup(I,decompose(N),_),
    independent_leaf(G,I,F,N,T).

independent_leaf(G,I,F,N,T) :-
    trie_lookup(I,node(N),value(F,Kind,_,_)),
    ( modeled_feature(literal(Kind)) -> T = Kind
    ; Kind = local(K,_), trie_lookup(G,written(F,K),Type), observed_type(Type,T),
      type_term(T), \+ sub_term(rigid(_,_),T) ).

compare_slot(G,_,_,_,slot(result(F),_),unsupported) :-
    trie_lookup(G,unverified_return(F),true), !.
compare_slot(G,_,_,Path,slot(V,Observed),supported) :-
    trie_lookup(G,aggregate(V),Expected), !,
    ( observed_type(Observed,Expected) -> true
    ; invalid(Path,V,private_aggregate(Expected,Observed)) ).
compare_slot(G,I,Rules,Path,slot(result(F),Observed),supported) :-
    collection_result(G,I,Rules,F,T), !,
    ( observed_type(Observed,T) -> true
    ; invalid(Path,result(F),private_collection(T,Observed)) ).
compare_slot(G,I,Rules,Path,slot(result(F),Observed),supported) :-
    contributed_vector(G,I,Rules,F,N,T), !,
    trie_lookup(I,node(N),value(F,vec,_,Tail)),
    ( observed_type(Observed,T), observed_type(Tail,T) -> true
    ; invalid(Path,result(F),private_contributed_vector(T,Observed,Tail)) ).
compare_slot(G,I,Rules,Path,slot(result(F),Observed),supported) :-
    private_constructor_result(G,I,Rules,F,T), !,
    ( observed_type(Observed,T) -> true
    ; invalid(Path,result(F),private_constructor(T,Observed)) ).
compare_slot(G,I,Rules,Path,slot(result(F),Observed),supported) :-
    conditional_result(G,I,Rules,F,T), !,
    ( observed_type(Observed,T) -> true
    ; invalid(Path,result(F),private_conditional(T,Observed)) ).
% A failed if may retain one arm's recovery type. A scalar seed from the
% other arm is not by itself evidence for the entire omitted result.
compare_slot(G,I,_,_,slot(result(F),_),unsupported) :-
    \+ trie_lookup(G,checked_body(F),true),
    \+ trie_lookup(G,seed(result(F)),evidence([],_,accepted)),
    \+ trie_lookup(G,refused(result(F)),true),
    trie_lookup(G,tail(F),expr(N)),
    trie_lookup(I,node(N),value(F,if,_,_)), !.
compare_slot(G,I,Rules,Path,slot(V,Observed),Status) :-
    V = result(F), factory(G,I,F,Fn), !,
    trie_lookup(G,tail(F),expr(N)), trie_lookup(I,reference(N),D),
    ( derive(Rules,factory_result(D,Fn,Expected),_), observed_type(Observed,Expected) -> Status = supported
    ; invalid(Path,V,private_callable(Fn,Observed)) ).
compare_slot(G,_,_,Path,slot(V,Observed),Status) :-
    findall(T,flow(G,V,evidence([],T,accepted)),Types),
    ( Types = [Expected] ->
        ( Observed == Expected -> Status = supported
        ; invalid(Path,V,private_type(Expected,Observed)) )
    ; Types == [], trie_lookup(G,refused(V),true) ->
        ( Observed == none -> Status = excluded
        ; invalid(Path,V,rejected_only(Observed)) )
    ; Types == [] -> Status = unsupported
    ; Status = conflicting ).

invalid(Path,V,Detail) :-
    throw(error(invalid_certificate(Path,V,Detail),
        'Compare selected evidence with the private inference rules in types.md before relying on this signature')).

flow(G,V,E) :- trie_lookup(G,seed(V),E).
flow(G,V,E) :-
    trie_lookup(G,count(V),N), between(1,N,J), trie_lookup(G,input(V,J),from(U,Kind)),
    flow(G,U,Input), trie_lookup(G,rules,Rules),
    derive(Rules,transport(Kind,Input,E),_), modeled_feature(E).

edge(G,U,Kind,V) :-
    % Extending one popular parameter must not copy its earlier callers.
    ( trie_lookup(G,count(V),Old) -> J is Old+1 ; J = 1 ),
    trie_update(G,count(V),J), trie_insert(G,input(V,J),from(U,Kind)).

connect(G,I,Fact) :-
    ( Fact = signature(F,_,Ps,R,_,Failed) ->
        ( Failed == false -> trie_insert(G,checked_body(F),true) ; true ),
        forall((member(param(K,_,false,T),Ps), \+ trie_lookup(G,omitted(binding(K)),_)),
               trie_insert(G,written(F,K),T)),
        declared(G,result(F),R), forall(member(param(K,_,false,T),Ps),declared(G,binding(K),T))
    % Ignore the deferred operand as a value, not its position in the body.
    ; Fact = reference(_,F), trie_lookup(G,omitted(result(F)),_) ->
        trie_update(G,value_context(F),true)
    ; Fact = root(F,_,N), trie_lookup(G,deferred(N),true) ->
        trie_update(G,tail(F),other)
    ; Fact = root(F,Kind,N) ->
        ( Kind == expr -> trie_update(G,tail(F),expr(N))
        ; trie_update(G,tail(F),other),
          ( Kind = let(binding(K,_),none) ->
              trie_insert(G,initializer(F,K),N), edge(G,N,alias,binding(K))
          ; Kind = let(binding(K,_),some(_)),
            trie_lookup(I,node(N),value(F,_,adt(builtin,Owner,_),_)),
            memberchk(Owner,['Option','List','Result']) ->
              edge(G,N,alias,binding(K))
          ; true ) )
    ; Fact = decompose(N,false,P) -> bind(G,N,destructure,P)
    ; Fact = node(_,N,call,Cs,_,Actual,Row), trie_lookup(I,selected_constructor(N),_) ->
        ( Row == [] -> trie_insert(G,constructor(N),Cs) ; true ),
        ( Actual = singleton(adt(builtin,Owner,_),Variant),
          constructor_node(I,Fact,adt(builtin,Owner,_),Variant,Args),
          payloads(Owner,Variant,Keys), same_length(Keys,Args) ->
            maplist(pack(G,N),Keys,Args)
        ; node(G,I,N,call,Cs,Actual) )
    ; Fact = node(_,N,Kind,Ids,_,_,[]), memberchk(Kind,[vec,dict]) ->
        trie_insert(G,collection(N),members(Kind,Ids))
    ; Fact = node(_,N,if,[C,Then,Else],_,_,_) ->
        trie_insert(G,conditional(N),[C,Then,Else]), branches(G,N,[C,Then,Else])
    ; Fact = node(_,N,branch,Lines,_,_,Effects) ->
        ( Effects == [], ( Lines = [_] ; Lines = [_,_] ) -> trie_insert(G,branch_lines(N),Lines)
        ; true ),
        ( Lines = [Expr] -> trie_insert(G,single_line(N),Expr) ; true ),
        node(G,I,N,branch,Lines,none)
    ; Fact = node(_,N,try,[Operand],_,_,_) -> edge(G,Operand,try,N)
    ; Fact = node(_,N,Form,Cs,_,Actual,_) -> node(G,I,N,Form,Cs,Actual)
    ; true ).

payloads('Option','Some',[some]).
payloads('List','Cons',[head,tail]).
payloads('Result','Ok',[ok]).
payloads('Result','Err',[err]).

pack(G,N,K,A) :-
    ( memberchk(K,[ok,err]) -> Kind = K ; Kind = pack(K) ), edge(G,A,Kind,N).

declared(G,V,T) :-
    ( modeled_feature(literal(T)), \+ trie_lookup(G,omitted(V),_) ->
        trie_insert(G,seed(V),evidence([],T,accepted))
    ; true ).

node(G,I,N,Form,Cs,A) :-
    ( modeled_feature(literal(Form)) -> trie_insert(G,seed(N),evidence([],Form,accepted))
    ; Form = local(K,_) -> edge(G,binding(K),alias,N)
    ; Form = record(Names), same_length(Names,Cs), sort(Names,Unique), same_length(Names,Unique) ->
        maplist(field(G,N),Names,Cs)
    ; Form = field(K), Cs = [Base] -> edge(G,Base,select(K),N)
    ; memberchk(Form,[begin,branch]), last(Cs,Tail), \+ trie_lookup(I,decompose(Tail),_) ->
        edge(G,Tail,block,N)
    ; Form == if, length(Cs,L), L mod 2 =:= 1 -> branches(G,N,Cs)
    ; Form == match, Cs = [Base|Arms] ->
        trie_insert(G,scrutinee(N),match(Base,Arms)), maplist(arm(G,I,Base,N),Arms)
    ; Form == call, Cs = [Callee|Args],
      trie_lookup(I,decision(N),decision(Name,some(F),Arity,Admitted,_)) ->
        ( Admitted == false ->
            ( modeled_feature(literal(A)) -> trie_insert(G,seed(N),evidence([],A,rejected)) ; true )
        ; Arity == true, trie_lookup(I,node(Callee),value(_,name([Name]),_,_)),
          \+ trie_lookup(I,binders(F),_),
          trie_lookup(I,signature(F),signature(Name,Params,_,_)), same_length(Params,Args),
          \+ member(param(_,_,true,_),Params) ->
            maplist(argument(G),Args,Params), edge(G,result(F),wrapper,N)
        ; true )
    ; true ).

argument(G,A,param(K,_,_,_)) :-
    ( trie_lookup(G,omitted(binding(K)),_) -> edge(G,A,parameter,binding(K)) ; true ).
field(G,N,K,Child) :- edge(G,Child,member(K),N).
branches(G,N,[Else]) :- edge(G,Else,conditional,N).
branches(G,N,[_,Then|Rest]) :- edge(G,Then,conditional,N), branches(G,N,Rest).
arm(G,I,Base,N,Arm) :-
    edge(G,Arm,arm,N),
    ( trie_lookup(I,arm(N,Arm),P) -> bind(G,Base,match_binding,P) ; true ).

bind(G,From,Kind,P) :-
    ( P = binding(K,_) -> edge(G,From,Kind,binding(K))
    ; P = fields(Fields) -> maplist(subpattern(G,From,Kind),Fields)
    ; P = variant(Names,Args), ( Names = [V] ; Names = [Owner,V] ),
      payloads(Owner,V,Keys), same_length(Args,Keys) ->
        maplist(unpack(G,From,Kind),Keys,Args)
    ; true ).
unpack(G,From,Kind,K,P) :-
    Selected = payload(From,K), edge(G,From,unpack(K),Selected), bind(G,Selected,Kind,P).
subpattern(G,From,Kind,K-P) :-
    Selected = selected(From,K), edge(G,From,select(K),Selected), bind(G,Selected,Kind,P).

% A written explicit application can supply a scalar without reading the
% caller's expected type, the callee's selected type arguments or the
% eventual private slot. The input leaves below cannot reach this seed.
seed_explicit_scalar(G,I,Rules,Path,Fact) :-
    ( Fact = node(F,N,call,[C|Ids],_,Actual,[]),
      trie_lookup(I,node(C),value(F,apply(Written),_,_)),
      trie_lookup(I,decision(N),decision(Name,some(D),Arity,Admitted,Evidence)),
      trie_lookup(I,applied(C),NameNode), trie_lookup(I,node(NameNode),value(F,name([Name]),_,_)),
      trie_lookup(I,binders(D),binders(Names,none)), Names = [_|_], same_length(Names,Written),
      \+ trie_lookup(G,omitted(result(D)),_),
      trie_lookup(I,signature(D),signature(Name,Params,R,[])),
      maplist(written_parameter(G),Params,Raw),
      maplist(observed_type,[R|Raw],Templates), declaration_binders(Names,Templates,Bs),
      maplist(explicit,Written,Ts), maplist(modeled_scalar,Ts),
      maplist(explicit_input(G,I,F),Ids,Args),
      once(derive(Rules,explicit_scalar(Bs,Ts,Templates,Args,T),_)), modeled_scalar(T) ->
        ( Arity == true, Admitted == true, maplist(accepted_input,Ids,Evidence),
          trie_lookup(I,instance(C),instance(Ts,[],T)), Actual == T -> expectation(G,T,N)
        ; invalid(Path,N,private_explicit_scalar(Ts,T,Actual)) )
    ; true ).

written_parameter(G,param(K,_,false,T),T) :- \+ trie_lookup(G,omitted(binding(K)),_).
modeled_scalar(T) :- modeled_feature(literal(T)).
accepted_input(N,evidence(N,accepted)).

explicit_input(G,I,F,N,arg(T,accepted)) :-
    trie_lookup(I,node(N),value(F,K,_,_)),
    ( modeled_scalar(K) -> T = K
    ; K = local(Key,_), trie_lookup(G,written(F,Key),T), modeled_scalar(T) ).

% A missing commitment is observable independently of both the local
% admission of the producer and the consuming invocation's evidence bit.
check_producers(G,Rules,I,Path,Facts) :-
    forall((member(node(_,N,call,[C|_],_,T,_),Facts), modeled_feature(literal(T)),
            trie_lookup(I,node(C),value(_,apply([_|_]),_,_)),
            trie_lookup(I,decision(N),decision(_,some(D),true,true,_)),
            trie_lookup(I,binders(D),binders([_|_],none)),
            \+ trie_lookup(I,instance(C),_)),
        ( once(derive(Rules,producer(uncommitted,T,E),_)),
          trie_insert(G,uncommitted(N),E), trie_update(G,has_producer,true) )),
    forall((member(Fact,Facts), joint_source(I,Fact,N,D),
            trie_lookup(I,binders(D),binders([_|_],some(_)))),
        trie_insert(G,uncommitted(N),evidence([],joint(D),rejected))),
    maplist(index_use(G),Facts),
    callback_publication(G,I,Rules,Path,Facts),
    check_joint_sinks(G,Rules,I,Facts),
    ( trie_lookup(G,has_producer,true) ->
        forall((member(node(_,N,call,[C,A],_,_,_),Facts),
                trie_lookup(I,decision(N),decision(Name,some(F),true,Ok,Args)),
                trie_lookup(I,node(C),value(_,name([Name]),_,_)),
                trie_lookup(I,signature(F),signature(Name,[param(K,_,false,_)],_,_)),
                trie_lookup(G,omitted(binding(K)),_),
                selected_producer(G,A,[],32,E), E = evidence([],Type,rejected), modeled_feature(literal(Type))),
            ( Args == [evidence(A,rejected)], Ok == false -> trie_insert(G,refused_call(C),E)
            ; invalid(Path,N,uncommitted_argument(A,Args,Ok)) )),
        maplist(caller_context(G,I),Facts)
    ; true ),
    forall(identity(G,I,Facts,F,K,Name),check_identity(G,Rules,I,Path,F,K,Name)).

% A unit-only sink supplies no constraint of its own. Check the entire set
% of discarded uses before assigning a context to any blocked wrapper.
check_joint_sinks(G,Rules,I,Facts) :-
    forall((member(omitted(F,[K],false),Facts),
            trie_lookup(I,signature(F),signature(Name,[param(K,_,false,_)],unit,[])),
            trie_lookup(G,only(F),expr-Body), trie_lookup(I,node(Body),value(F,unit,_,_)),
            trie_lookup(G,uses(Name),Count),
            findall(C,(between(1,Count,J),trie_lookup(G,ref(Name,J),C)),Refs),
            maplist(sink_argument(G,I,F),Refs,Args)),
           check_sink(G,I,Rules,K,Args)).

check_sink(G,I,Rules,K,Args) :-
    ( maplist(sink_input(G,I),Args,Inputs),
      partition(blocked_wrapper,Inputs,Blocked,Clean), Blocked = [_|_],
      derive(Rules,joint_context(Clean,T),_) ->
        maplist(blocked_wrapper,Blocked,Slots),
        ( T == none -> maplist(exclude(G),[binding(K)|Slots])
        ; maplist(expectation(G,T),[binding(K)|Slots]) )
    ; aggregate_caller(G,I,Rules,Args,F,T) ->
        ( T == none -> maplist(exclude(G),[binding(K),result(F)])
        ; trie_insert(G,aggregate(binding(K)),T), trie_insert(G,aggregate(result(F)),T) )
    ; true ).

% One blocked wrapper and at most one independent caller. Do not use
% expectations or the inferred type of either argument as a witness.
aggregate_caller(G,I,Rules,Args,F,T) :-
    ( Args = [_] ; Args = [_,_] ), select(A,Args,Other),
    unique_wrapper(G,I,A,F,N),
    aggregate_members(G,I,N,Shape,Ids), modeled_feature(aggregate(Shape,Ids)),
    maplist(member_evidence(G),Ids,Es), maplist(clean_members(G,I,Shape),Other,Cs),
    derive(Rules,aggregate_context(Shape,Es,Cs,T),_).

member_evidence(G,N,E) :-
    selected_input(G,N,Input),
    ( Input = evidence([],joint(_),rejected) -> E = blocked
    ; Input = evidence([],_,accepted), E = Input ).

clean_members(G,I,Shape,N,Es) :-
    aggregate_members(G,I,N,Shape,Ids), maplist(independent_literal(G),Ids,Es).

aggregate_members(G,_,N,Shape,Ids) :- trie_lookup(G,collection(N),members(Shape,Ids)).
aggregate_members(G,I,N,Shape,Ids) :-
    trie_lookup(G,callee(N),C), \+ trie_lookup(I,decision(N),_),
    trie_lookup(G,invocation(C),call(F,N,Ids,_)),
    trie_lookup(I,node(C),value(F,name([V]),_,_)),
    trie_lookup(I,node(N),value(F,call,_,singleton(Base,V))),
    aggregate_shape(I,Base,V,Shape).

% The singleton identifies the constructor, not its inferred arguments.
% Only payloads in exact declaration order can determine these arguments.
aggregate_shape(_,adt(builtin,'Option',[_]),'Some',some).
aggregate_shape(I,adt(resolved(Id),_,[_,_]),V,variant(Id,V)) :-
    trie_lookup(I,payloads(Id,V),descriptor(Id,V,_,Bs,Bs)).

% A written unit return also permits a unit-valued tail. Unlike an
% identity result, that context cannot constrain the omitted input.
sink_argument(G,I,F,C,A) :- discarded(G,I,F,C,A).
sink_argument(G,I,F,C,A) :-
    trie_lookup(G,invocation(C),call(Owner,N,[A],unit)),
    trie_lookup(I,decision(N),decision(_,some(F),true,_,_)),
    trie_lookup(G,tail(Owner),expr(N)), trie_lookup(G,root(N),Owner).

blocked_wrapper(blocked(_)).
blocked_wrapper(blocked(V),V).

sink_input(G,_,A,E) :- independent_literal(G,A,E).
sink_input(G,I,A,Input) :-
    unique_wrapper(G,I,A,F,N),
    selected_input(G,N,E),
    ( E = evidence([],joint(_),rejected) -> Input = blocked(result(F))
    ; E = evidence([],_,accepted), Input = E ).

unique_wrapper(G,I,A,F,N) :-
    trie_lookup(G,callee(A),C), trie_lookup(G,invocation(C),call(_,A,[],_)),
    trie_lookup(I,decision(A),decision(Name,some(F),true,true,[])),
    trie_lookup(G,uses(Name),1), trie_lookup(G,ref(Name,1),C),
    trie_lookup(G,omitted(result(F)),true), \+ trie_lookup(I,binders(F),_),
    trie_lookup(I,signature(F),signature(Name,[],_,_)), trie_lookup(G,tail(F),expr(N)).

% Keep the rejected marker distinct from a scalar recovery type. Neither
% the wrapper's inferred return nor the call's expected type is a premise.
joint_source(I,node(_,N,name(_),[],_,_,_),N,D) :-
    trie_lookup(I,reference(N),D), \+ trie_lookup(I,value_instance(N),_).
joint_source(I,node(_,N,call,[C],_,_,_),N,D) :-
    trie_lookup(I,node(C),value(_,apply([_|_]),_,_)),
    trie_lookup(I,decision(N),decision(_,some(D),true,true,[])),
    \+ trie_lookup(I,instance(C),_).

% Only pull a written return through a closed chain ending in a refused
% producer. An arbitrary callee could have independent, incompatible body
% evidence. Neither the observed call context nor a published slot is a seed.
caller_context(G,I,Fact) :-
    ( Fact = signature(F,_,_,_,_,_), trie_lookup(G,seed(result(F)),_),
      trie_lookup(G,tail(F),expr(N)), wrapper_chain(G,I,N,32,Slots,_) ->
        caller_edges(G,result(F),Slots)
    ; true ).

caller_edges(_,_,[]).
caller_edges(G,From,[V|Rest]) :-
    edge(G,From,caller,V), caller_edges(G,V,Rest).

% Require a proof for every arm, with no fallback to a single rejected input.
% Table shared subpaths so a chain of diamonds does not duplicate all paths.
selected_producer(G,N,Fields,Fuel,E) :-
    ( Fields == [], trie_lookup(G,uncommitted(N),E) -> true
    ; Fields == [], integer(N), independent_literal(G,N,E) -> true
    ; Fuel > 0, Left is Fuel-1,
      trie_lookup(G,count(N),Count), trie_lookup(G,input(N,1),from(_,First)),
      ( memberchk(First,[conditional,arm]) ->
          numlist(1,Count,Positions),
          maplist(selected_arm(G,N,Fields,Left,First),Positions,Inputs),
          trie_lookup(G,rules,Rules), derive(Rules,alternatives(Inputs,E),_)
      ; between(1,Count,J), trie_lookup(G,input(N,J),from(U,Kind)),
        % Run transport backwards to identify the selected input. Parameter
        % and result edges would let an invocation justify its own input.
        \+ memberchk(Kind,[parameter,result,wrapper,caller]),
        trie_lookup(G,rules,Rules),
        derive(Rules,transport(Kind,evidence(Next,T,Status),evidence(Fields,T,Status)),_),
        length(Next,Depth), Depth =< 8,
        E = evidence([],T,Status), selected_producer(G,U,Next,Left,E) ) ).

selected_arm(G,N,Fields,Left,Kind,J,E) :-
    trie_lookup(G,input(N,J),from(U,Kind)), selected_producer(G,U,Fields,Left,E).

identity(G,I,Facts,F,K,Name) :-
    member(omitted(F,[K],true),Facts),
    trie_lookup(I,signature(F),signature(Name,[param(K,_,false,_)],_,_)),
    trie_lookup(G,only(F),expr-Only),
    trie_lookup(I,node(Only),value(F,local(K,_),_,_)).

% Require a closed set of uses. A reference in any other position, including
% a contextual tail, leaves the negative comparison unsupported.
index_use(G,Fact) :-
    ( Fact = node(_,C,name([Name]),_,_,_,_) ->
        ( trie_lookup(G,uses(Name),Old) -> J is Old+1 ; J = 1 ),
        trie_update(G,uses(Name),J), trie_insert(G,ref(Name,J),C)
    ; Fact = node(_,N,begin,[Init,Call],_,_,_) ->
        trie_insert(G,callback_block(N),block(Init,Call))
    ; Fact = node(Owner,N,call,[C|As],Context,_,Effects) ->
        trie_insert(G,invocation_effects(N),Effects),
        trie_insert(G,invocation(C),call(Owner,N,As,Context)), trie_insert(G,callee(N),C)
    ; Fact = root(F,Kind,N) ->
        ( trie_lookup(G,only(F),_) -> trie_update(G,only(F),multiple)
        ; trie_insert(G,only(F),Kind-N) ),
        ( Kind == expr -> trie_insert(G,root(N),F) ; true )
    ; true ).

check_identity(G,Rules,I,Path,F,K,Name) :-
    ( trie_lookup(G,uses(Name),Count),
      findall(C,(between(1,Count,J),trie_lookup(G,ref(Name,J),C)),Refs),
      maplist(discarded(G,I,F),Refs,Args) ->
        ( maplist(refused(G),Refs,Inputs), once(derive(Rules,refused_inputs(Inputs),_)) ->
            maplist(exclude(G),[binding(K),result(F)])
        ; maplist(selected_input(G),Args,Inputs),
          exclude(rejected_input,Inputs,[Clean|Rest]),
          once(derive(Rules,constraint(Clean,_),_)),
          once(derive(Rules,same_witnesses(Rest,Clean),_)) ->
            maplist(check_input(G,I,Path),Refs,Inputs)
        ; partition(literal_argument(G),Args,Others,[A]), wrapper_chain(G,I,A,32,Slots,E),
          maplist(independent_literal(G),Others,Callers),
          once(derive(Rules,wrapper_result(E,Callers,T),_)) ->
            ( T == none -> maplist(exclude(G),[binding(K),result(F)|Slots])
            ; maplist(expectation(G,T),Slots) )
        ; true )
    ; true ).

% Derive clean selections without following the consumer's admission edge.
% Only compare if every discarded use is known and the clean types agree.
selected_input(G,A,E) :- selected_producer(G,A,[],32,E).
rejected_input(evidence([],_,rejected)).

check_input(_,_,_,_,evidence([],_,rejected)).
check_input(G,I,Path,C,evidence([],_,accepted)) :-
    trie_lookup(G,invocation(C),call(_,N,[A],_)),
    trie_lookup(I,decision(N),decision(_,_,true,Ok,Args)),
    ( Ok == true, Args == [evidence(A,accepted)] -> true
    ; invalid(Path,N,independent_argument(A,Args,Ok)) ).

refused(G,C,E) :- trie_lookup(G,refused_call(C),E).
exclude(G,V) :- trie_insert(G,refused(V),true).
expectation(G,T,V) :- trie_insert(G,seed(V),evidence([],T,accepted)).

literal_argument(G,A) :- independent_literal(G,A,_).
independent_literal(G,A,E) :-
    trie_lookup(G,seed(A),E), E = evidence([],_,accepted).

discarded(G,I,F,C,A) :-
    trie_lookup(G,invocation(C),call(Owner,N,[A],none)),
    trie_lookup(I,decision(N),decision(_,some(F),true,_,_)),
    trie_lookup(G,root(N),Owner), trie_lookup(G,tail(Owner),expr(Tail)), Tail \== N.

% Follow declaration identities, not observed types. Requiring one reference
% rules out a second, possibly contextual use of any intermediate result.
wrapper_chain(G,I,N,Fuel,[result(F)|Slots],E) :-
    Fuel > 0, trie_lookup(G,callee(N),C),
    trie_lookup(G,invocation(C),call(_,N,[],_)),
    trie_lookup(I,decision(N),decision(Name,some(F),true,true,[])),
    trie_lookup(G,uses(Name),1), trie_lookup(G,ref(Name,1),C),
    trie_lookup(G,omitted(result(F)),true),
    trie_lookup(I,signature(F),signature(Name,[],_,_)), \+ trie_lookup(I,binders(F),_),
    trie_lookup(G,only(F),expr-Body),
    ( trie_lookup(G,uncommitted(Body),E) -> Slots = []
    ; Left is Fuel-1, wrapper_chain(G,I,Body,Left,Slots,E) ).

% Only selection edges: an invocation cannot establish its own receiver.
% A constructor with a known tag retains each declaration position even
% if another payload failed. This graph is independent of scalar flow.
saved_callbacks(G,I,Rules,Path,Facts) :-
    ( memberchk(local_target(_,_),Facts), memberchk(source_adt(_,_,_),Facts) ->
        maplist(saved_edge(G,I,Rules),Facts),
        forall((member(node(F,N,call,[C],_,_,Labels),Facts),
                trie_lookup(I,local_target(C),K),
                trie_lookup(I,decision(N),decision(_,none,true,true,[])),
                trie_lookup(I,node(C),value(F,name([_]),_,_)),
                saved_source(G,I,binding(K),[],32,none,Fn,State),
                derive(Rules,saved_invocation(State,Fn,Expected),_)),
            ( observed_row(Labels,Expected) -> true
            ; invalid(Path,N,saved_effects(State,Expected,Labels)) ))
    ; true ).

saved_edge(G,I,Rules,Fact) :-
    ( Fact = root(_,let(binding(K,_),some(_)),N) -> trie_insert(G,saved(binding(K)),N)
    ; Fact = node(F,N,call,[C|As],_,Wire,_), Wire = singleton(adt(resolved(_),_,[]),_),
      \+ trie_lookup(I,decision(N),_), trie_lookup(I,node(C),value(F,name(Names),_,_)),
      observed_type(Wire,T), variant_payloads(Rules,I,T,Names,Ts), same_length(As,Ts) ->
        trie_insert(G,constructed(N),constructor(T,Ts,As))
    ; Fact = node(_,N,match,[Base|Arms],_,_,_) ->
        forall((member(A,Arms),trie_lookup(I,arm(N,A),P)),saved_pattern(G,Base,P))
    ; Fact = decompose(N,false,P) -> saved_pattern(G,N,P)
    ; true ).

saved_pattern(G,N,variant(Names,Ps)) :- !,
    forall(nth0(J,Ps,binding(K,_)),trie_insert(G,selection(binding(K)),at(N,Names,J))).
saved_pattern(_,_,_).

saved_source(G,I,N,Fields,Fuel,Type,Fn,State) :-
    Fuel > 0, Left is Fuel-1,
    ( Fields == [], trie_lookup(G,selection(N),at(Base,Names,J)), Type == none ->
        saved_source(G,I,Base,[],Left,position(Names,J),Fn,State)
    ; Fields == [], trie_lookup(G,constructed(N),constructor(T,Ts,As)), Type = position(Names,J) ->
        T = singleton(adt(_,Id,_),V), memberchk(Names,[[V],[Id,V]]),
        nth0(J,As,A), nth0(J,Ts,Fn), Fn = fn([],none,_,_),
        saved_source(G,I,A,[],Left,selected,Fn,State)
    ; Fields == [], Type == selected, integer(N), trie_lookup(I,reference(N),D) ->
        \+ trie_lookup(I,value_instance(N),_),
        ( trie_lookup(I,binders(D),binders([_|_],some(_))) -> State = rejected
        ; \+ trie_lookup(I,binders(D),_), trie_lookup(I,signature(D),signature(_,[],R,Labels)),
          observed_type(fn([],none,R,effects(Labels)),Fn), State = accepted )
    ; trie_lookup(G,saved(N),Init) -> saved_source(G,I,Init,Fields,Left,Type,Fn,State)
    ; trie_lookup(G,count(N),Count), between(1,Count,J), trie_lookup(G,input(N,J),from(From,Kind)),
      memberchk(Kind,[alias,block,member(_),select(_),match_binding,destructure]),
      trie_lookup(G,rules,Rules), derive(Rules,transport(Kind,evidence(Next,X,S),evidence(Fields,X,S)),_),
      saved_source(G,I,From,Next,Left,Type,Fn,State) ).

% A joint identity call with one closed block argument. Select the callback
% by declaration and binding, never from the observed result of the call.
callback_publication(G,I,Rules,Path,Facts) :-
    forall((member(root(_,let(binding(_,_),Written),Use),Facts),
            unique_wrapper(G,I,Use,F,N), trie_lookup(G,callee(N),C),
            trie_lookup(G,invocation(C),call(F,N,[A],_)),
            trie_lookup(I,node(C),value(F,apply([Text]),_,_)),
            direct_calls:explicit(Text,T), modeled_feature(literal(T)),
            trie_lookup(I,decision(N),decision(_,some(D),Arity,Ok,Args)),
            trie_lookup(I,binders(D),binders([B],some(_))),
            trie_lookup(I,signature(D),signature(_,[param(_,_,false,V)],V,Effects)), V = rigid(_,B),
            trie_lookup(G,callback_block(A),block(Init,Call)),
            callback_instance(G,I,Init,Call,T,Actual,Allowed),
            publication_hint(Written,Hint),
            ( Actual == Allowed -> Match = exact ; Match = incompatible ),
            derive(Rules,publish_callback(Match,T,Hint,Status,Result),_)),
        ( ( Arity == true, Args == [evidence(A,Status)],
            publication_decision(G,I,N,C,Status,Ok,T,Effects),
            trie_lookup(G,invocation_effects(Call),[Allowed]) -> true
          ; invalid(Path,N,callback_decision(Status,T)) ),
          ( Result == none -> exclude(G,result(F)) ; expectation(G,Result,result(F)) ) )).

publication_hint(none,none).
publication_hint(some(Name),some(T)) :- direct_calls:explicit(Name,T), modeled_feature(literal(T)).

callback_instance(G,I,Init,Call,T,L,P) :-
    trie_lookup(I,decompose(Init),let(Has,binding(K,_))),
    trie_lookup(I,reference(Init),D), \+ trie_lookup(I,binders(D),_),
    \+ trie_lookup(I,inferred_result(D),true),
    trie_lookup(I,signature(D),signature(_,[],T,[L])),
    trie_lookup(G,callee(Call),C), trie_lookup(I,local_target(C),K),
    trie_lookup(I,decision(Call),decision(_,none,true,true,[])),
    ( Has == false -> P = L
    ; Has == true, trie_lookup(I,resolved_local_annotation(Init),fn([],none,T,effects([P]))) ),
    nominal_callback_label(L), nominal_callback_label(P).

% Only the closed singleton nominal rows in this judgement. Compare the
% full keys; the final name segment cannot distinguish declaration owners.
nominal_callback_label(Label) :-
    Label \== '', \+ sub_atom(Label,0,3,_,'...'), \+ observed_row([Label],_).

publication_decision(G,I,N,C,accepted,true,T,Effects) :-
    trie_lookup(I,instance(C),instance([T],[bind('$explicit_call_row',[])],T)),
    trie_lookup(G,invocation_effects(N),Effects), trie_lookup(I,node(N),value(_,call,_,T)).
publication_decision(G,I,N,C,rejected,false,_,_) :-
    \+ trie_lookup(I,instance(C),_), trie_lookup(G,invocation_effects(N),[]).
