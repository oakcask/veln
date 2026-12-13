:- module(private_flow,[private_slots/5]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').

% Each vertex has a finite set of scalar witnesses at bounded field paths.
% Recursive callers share the table, but separate sources never share IDs.
:- table flow/3.

private_slots(Rules,Index,Path,Facts,Statuses) :-
    ( memberchk(omitted(_,_,_),Facts) ->
        setup_call_cleanup(trie_new(G),
            once(compare_slots(G,Rules,Index,Path,Facts,Statuses)),
            ( abolish_table_subgoals(flow(G,_,_)), trie_destroy(G) ))
    ; Statuses = [] ).

compare_slots(G,Rules,Index,Path,Facts,Statuses) :-
    flow_rules(Rules,Subset), trie_insert(G,rules,Subset),
    findall(slot(V,T),slot(Facts,Index,Path,V,T),Slots),
    maplist(mark_slot(G),Slots),
    maplist(connect(G,Index),Facts),
    maplist(connect_tail(G),Slots),
    maplist(compare_slot(G,Path),Slots,Statuses).

% Keep large unrelated rule families out of the table keys and answers.
flow_rules(tracked(Rules,Seen),tracked(Subset,Seen)) :- flow_rules(Rules,Subset).
flow_rules(indexed(Assoc),Subset) :-
    get_assoc(transport/3,Assoc,Carriers), get_assoc(constraint/2,Assoc,Constraints),
    append(Carriers,Constraints,Subset).

slot(Facts,I,Path,V,T) :-
    member(omitted(F,Keys,Return),Facts),
    ( trie_lookup(I,signature(F),signature(_,Ps,R,_)),
      findall(K,(member(param(K,_,_,_),Ps),memberchk(K,Keys)),Keys) -> true
    ; invalid(Path,F,unknown_omitted_parameters(Keys)) ),
    ( member(K,Keys), memberchk(param(K,_,_,T),Ps), V = binding(K)
    ; Return == true, V = result(F), T = R ).

mark_slot(G,slot(V,_)) :- trie_insert(G,omitted(V),true).

connect_tail(G,slot(V,_)) :-
    ( V = result(F), trie_lookup(G,tail(F),expr(N)) -> edge(G,N,result,V) ; true ).

compare_slot(G,Path,slot(V,Observed),Status) :-
    findall(T,flow(G,V,evidence([],T,accepted)),Types),
    ( Types = [Expected] ->
        ( Observed == Expected -> Status = supported
        ; invalid(Path,V,private_type(Expected,Observed)) )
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
    ( Fact = signature(F,_,Ps,R,_,_) ->
        declared(G,result(F),R), forall(member(param(K,_,false,T),Ps),declared(G,binding(K),T))
    ; Fact = root(F,Kind,N) ->
        ( Kind == expr -> trie_update(G,tail(F),expr(N))
        ; trie_update(G,tail(F),other),
          ( Kind = let(binding(K,_),none) -> edge(G,N,alias,binding(K)) ; true ) )
    ; Fact = decompose(N,false,P) -> bind(G,N,destructure,P)
    ; Fact = node(_,N,Form,Cs,_,Actual,_) -> node(G,I,N,Form,Cs,Actual)
    ; true ).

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
    ; Form == match, Cs = [Base|Arms] -> maplist(arm(G,I,Base,N),Arms)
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
    ; true ).
subpattern(G,From,Kind,K-P) :-
    Selected = selected(From,K), edge(G,From,select(K),Selected), bind(G,Selected,Kind,P).
