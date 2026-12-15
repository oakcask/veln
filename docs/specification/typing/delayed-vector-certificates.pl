:- module(delayed_vector_certificates,[index_delayed_vectors/2,index_vector_rollbacks/4,check_delayed_vector/7,missing_vector_context/4]).
:- use_module('direct-calls.pl',[explicit/2,check_call/6,check_literal_argument_block/6]).
:- use_module('conditional-certificates.pl',[check_conditional/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module(library(ordsets),[ord_intersection/3]).
:- use_module('observed-types.pl',[observed_type/2,declaration_binders/3]).

% The preorder fact stream identifies the first read even when it is inside
% an unsupported expression. Do not skip that read to use a later annotation.
index_delayed_vectors(I,Facts) :-
    ( memberchk(node(_,_,vec,[],none,_,_),Facts) ->
        foldl(vector_root(I),Facts,none,_),
        ( memberchk(node(_,_,vec,[],none,none,_),Facts) -> maplist(index_refused_argument(I),Facts)
        ; true )
    ; true ).

% This index describes syntactic containment in the wire's preorder only.
% It does not prove which attempts tentatively completed a local, or which
% later observation represents the binding's first committed completion.
index_refused_argument(I,node(F,N,K,Children,_,_,_)) :- !,
    ( trie_lookup(I,refused_vector_scope(F,N),true) ->
        forall(member(C,Children),trie_update(I,refused_vector_scope(F,C),true))
    ; K == call, Children = [_|Args], \+ trie_lookup(I,pipeline_rhs(N),true),
      trie_lookup(I,decision(N),decision(_,some(_),_,false,Evidence)) ->
        sort(Args,Supplied), findall(A,member(evidence(A,_),Evidence),Recorded),
        sort(Recorded,Evidenced), ord_intersection(Supplied,Evidenced,Inspected),
        forall(member(A,Inspected),trie_update(I,refused_vector_scope(F,A),true))
    ; true ).
index_refused_argument(_,_).

% Only a certified rejection can make the first read irrelevant to completed
% state. Index one such top-level call and stop at the first intervening read
% outside it, whether or not that read provides a modeled context.
index_vector_rollbacks(Rules,I,Path,Facts) :-
    ( member(node(F,N,vec,[],none,none,_),Facts), trie_lookup(I,delayed_vector_root(F,N),_) ->
        foldl(index_vector_rollback(Rules,I,Path),Facts,scope(none,none),_)
    ; true ).

index_vector_rollback(_,_,_,signature(F,_,_,R,_,true),_,scope(body(F,R,true,none),none)) :- !.
index_vector_rollback(_,_,_,Fact,_,scope(none,none)) :-
    ( Fact = signature(_,_,_,_,_,false) ; Fact = handler_clause(_,_,_,_,_,_) ; Fact = module_initializer(_,_,_) ), !.
index_vector_rollback(_,_,_,root(F,Kind,N),scope(Body,_),scope(Body,root(F,Kind,N))) :- !.
index_vector_rollback(Rules,I,Path,Node,scope(Body,Root),scope(Body,Root)) :-
    Node = node(F,N,Kind,Children,_,_,_), Body = body(F,_,true,_), !,
    ( Root = root(F,expr,N), Kind == call, Children = [_|Args],
      \+ trie_lookup(I,defer_line(N),true),
      trie_lookup(I,decision(N),Decision),
      check_literal_argument_block(Rules,I,Path,Body,Node,Decision) ->
        forall(member(A,Args),trie_update(I,vector_rollback_scope(F,A),N))
    ; trie_lookup(I,vector_rollback_scope(F,N),Refused) ->
        forall(member(A,Children),trie_update(I,vector_rollback_scope(F,A),Refused))
    ; Refused = none ),
    ( Kind = local(Key,_) -> index_rollback_read(I,F,Key,N,Root,Refused) ; true ).
index_vector_rollback(_,_,_,_,State,State).

index_rollback_read(I,F,Key,N,Root,Refused) :-
    ( Refused \== none, trie_lookup(I,first_vector_read(F,Key),read(N,_)) ->
        trie_insert(I,vector_rollback_first(F,Key),Refused)
    ; trie_lookup(I,vector_rollback_first(F,Key),First), First \== Refused,
      \+ trie_lookup(I,vector_rollback_next(F,Key),_) ->
        trie_insert(I,vector_rollback_next(F,Key),read(N,Root))
    ; true ).

missing_vector_context(I,node(F,N,vec,[],none,none,_),Class,Reason) :-
    trie_lookup(I,delayed_vector_root(F,N),Key),
    ( trie_lookup(I,first_vector_read(F,Key),read(Read,_)),
      trie_lookup(I,refused_vector_scope(F,Read),true) ->
        Class = rules, Reason = vector_read_in_refused_argument
    ; trie_lookup(I,completed_local(F,Key),Wire), observed_type(Wire,adt(builtin,'Vec',[_])) ->
        Class = rules, Reason = vector_completion_context
    ; Class = facts, Reason = vector_completion_observation ).

vector_root(I,root(F,Kind,N),_,root(F,Kind,N)) :- !,
    trie_update(I,vector_last_root(F),N).
vector_root(I,node(F,N,vec,[],none,Actual,_),root(F,let(binding(Key,_),none),N),none) :- !,
    trie_insert(I,delayed_vector_key(F,Key),N),
    ( Actual == none -> trie_insert(I,delayed_vector_root(F,N),Key) ; true ).
vector_root(I,Node,root(F,Kind,N),none) :-
    Node = node(F,N,K,_,_,_,_), memberchk(K,[if,match]), !,
    index_vector_conditional(I,F,Node,site(Kind,N,none)).
vector_root(I,Node,_,none) :-
    Node = node(F,N,K,_,_,_,_), memberchk(K,[if,match]),
    trie_lookup(I,vector_conditional_child(F,N),Site), !,
    index_vector_conditional(I,F,Node,Site).
vector_root(I,node(F,N,branch,Children,_,_,_),_,none) :-
    trie_lookup(I,vector_branch_root(F,N),Site), !,
    ( last(Children,Tail) -> index_vector_result(I,F,Tail,Site) ; true ).
vector_root(I,Node,root(F,Kind,N),none) :-
    Node = node(F,N,K,Children,_,_,_), memberchk(K,[vec,dict]), !,
    ( inferred_collection_position(I,F,Kind),
      collection_peer(K,Children,Peer,Read,_),
      trie_lookup(I,node(Read),value(F,local(Key,_),_,_)),
      trie_lookup(I,delayed_vector_key(F,Key),_),
      \+ trie_lookup(I,defer_line(N),true) ->
        trie_insert(I,vector_collection_result(F,Read),site(Kind,Node)),
        trie_insert(I,vector_peer_candidate(F,Peer),true)
    ; true ).
vector_root(I,Call,root(F,Kind,N),none) :-
    Call = node(F,N,call,[_|Args],_,_,_), !,
    ( trie_lookup(I,defer_line(N),true) -> true
    ; trie_insert(I,vector_root_call(N),site(Kind,Call)),
      forall(nth1(Position,Args,Arg),
             index_vector_result(I,F,Arg,site(argument(Position),N,none))) ).
vector_root(I,node(F,N,vec,Ids,_,_,Effects),none,none) :-
    trie_lookup(I,vector_peer_candidate(F,N),true), !,
    trie_insert(I,vector_peer_children(F,N),peer(Ids,Effects)).
vector_root(I,node(F,N,local(Key,_),_,_,_,_),Root,none) :- !,
    ( trie_lookup(I,delayed_vector_key(F,Key),_),
      \+ trie_lookup(I,first_vector_read(F,Key),_) ->
        trie_insert(I,first_vector_read(F,Key),read(N,Root))
    ; true ).
vector_root(_,_,_,none).

% Only conditional result edges transport the root context here. The chain
% is checked as a whole; a nested result's hint is not a new input type.
index_vector_conditional(I,F,Node,site(Kind,Root,Parent)) :-
    Node = node(F,N,K,Ids,_,_,_), Site = site(Kind,Root,some(N)),
    ( trie_lookup(I,defer_line(N),true) -> true
    ; K == if, Ids = [_,Then,Else] ->
        trie_insert(I,vector_conditional(N),link(Node,Parent)),
        trie_insert(I,vector_branch_root(F,Then),Site),
        trie_insert(I,vector_branch_root(F,Else),Site)
    ; K == match, Ids = [_|Arms] ->
        trie_insert(I,vector_conditional(N),link(Node,Parent)),
        forall(member(Arm,Arms), index_vector_result(I,F,Arm,Site))
    ; true ).

index_vector_result(I,F,Read,Site) :-
    ( \+ trie_lookup(I,decompose(Read),_), \+ trie_lookup(I,defer_line(Read),true),
      trie_lookup(I,node(Read),value(F,K,_,_)) ->
        ( K = local(Key,_), trie_lookup(I,delayed_vector_key(F,Key),_) ->
            trie_insert(I,vector_conditional_result(F,Read),Site)
        ; memberchk(K,[if,match]) -> trie_insert(I,vector_conditional_child(F,Read),Site)
        ; true )
    ; true ).

check_delayed_vector(Rules,I,Path,node(F,N,vec,[],none,A,Effects),
                     body(F,Return,false,_),root(F,let(binding(Key,_),none),N),delayed_context) :-
    trie_lookup(I,signature(F),_),
    \+ trie_lookup(I,defer_line(N),true),
    trie_lookup(I,first_vector_read(F,Key),read(Read,Root)),
    \+ trie_lookup(I,defer_line(Read),true),
    vector_context(Rules,I,Root,F,Read,Return,T,Consumer),
    adt(builtin,'Vec',[_]) = T,
    type_term(T),
    once(derive(Rules,delayed_vector_context(T),_)),
    confirm_consumer(Rules,I,Path,F,Return,Consumer), !,
    ( trie_lookup(I,completed_local(F,Key),Wire), observed_type(Wire,T),
      trie_lookup(I,node(Read),value(F,local(Key,_),Hint,Actual)),
      observed_type(Hint,T), observed_type(Actual,T),
      ( A == none ; observed_type(A,T) ), Effects == [] ->
        trie_insert(I,vector_completion(Read),T)
    ; throw(error(invalid_certificate(Path,N,delayed_vector_context(Key,Read,T)),
        'Compare the completed vector with the first written context')) ).

check_delayed_vector(Rules,I,Path,node(F,N,vec,[],none,A,Effects),
                     Body,root(F,let(binding(Key,_),none),N),delayed_context) :-
    Body = body(F,Return,true,_),
    trie_lookup(I,vector_rollback_next(F,Key),read(Read,Root)),
    \+ trie_lookup(I,defer_line(N),true), \+ trie_lookup(I,defer_line(Read),true),
    rollback_context(Rules,I,Root,F,Read,Return,T,Consumer),
    T = adt(builtin,'Vec',[Element]), modeled_feature(literal(Element)),
    once(derive(Rules,delayed_vector_context(T),_)),
    confirm_rollback_consumer(Rules,I,Path,Body,Consumer), !,
    ( trie_lookup(I,completed_local(F,Key),Wire), observed_type(Wire,T),
      trie_lookup(I,node(Read),value(F,local(Key,_),Hint,Actual)),
      observed_type(Hint,T), observed_type(Actual,T),
      ( A == none ; observed_type(A,T) ), Effects == [] ->
        trie_insert(I,vector_completion(Read),T)
    ; throw(error(invalid_certificate(Path,N,delayed_vector_rollback(Key,Read,T)),
        'Compare the completed vector with the first independent written context after refusal')) ).

rollback_context(_,_,root(F,let(binding(_,_),some(Text)),Read),F,Read,_,T,annotation) :-
    explicit(Text,T).
rollback_context(Rules,I,root(F,expr,N),F,Read,_,T,invocation(Call)) :-
    trie_lookup(I,vector_root_call(N),site(expr,Call)),
    Call = node(F,N,call,[C,Read],none,_,_),
    vector_call_position(I,F,N,expr),
    trie_lookup(I,node(C),value(F,apply(Texts),_,_)),
    trie_lookup(I,decision(N),decision(_,some(D),_,_,_)),
    trie_lookup(I,signature(D),signature(_,[Param],RawReturn,_)),
    \+ trie_lookup(I,inferred_result(D),true),
    written_parameter(I,D,Param,Template),
    trie_lookup(I,binders(D),binders(Names,_)),
    explicit_parameter(Rules,Names,Texts,RawReturn,[Template],Template,T).

confirm_rollback_consumer(_,_,_,_,annotation).
confirm_rollback_consumer(Rules,I,Path,Body,invocation(Call)) :-
    check_call(Rules,I,Path,Body,Call,Status), Status == admitted.

vector_context(_,I,root(F,Kind,Read),F,Read,R,T,none) :-
    written_root(I,F,Kind,Read,R,T).
vector_context(Rules,I,none,F,Read,R,T,Consumer) :-
    trie_lookup(I,vector_conditional_result(F,Read),site(Kind,Root,Parent)),
    ( Kind = argument(Position) ->
        vector_call_context(Rules,I,F,Root,Position,R,T,Parent,Consumer)
    ; written_root(I,F,Kind,Root,R,T), Consumer = conditional(Parent,T) ).

vector_context(Rules,I,none,F,Read,_,T,collection(Node,Peer,Keys,KeyTypes,Leaves,Result,T)) :-
    trie_lookup(I,vector_collection_result(F,Read),site(Kind,Node)),
    Node = node(F,N,K,Ids,_,_,_),
    ( Kind == expr -> trie_lookup(I,vector_last_root(F),N) ; true ),
    collection_peer(K,Ids,Peer,Read,Keys),
    trie_lookup(I,vector_peer_children(F,Peer),peer(Leaves,_)), Leaves = [_|_],
    maplist(literal_input(Rules,I,F),Leaves,Types),
    once(derive(Rules,synth([],vec(Types),T,row([],[])),_)),
    maplist(literal_input(Rules,I,F),Keys,KeyTypes),
    collection_obligation(K,KeyTypes,T,Goal,Result),
    once(derive(Rules,Goal,_)).

inferred_collection_position(I,F,expr) :- trie_lookup(I,inferred_result(F),true).
inferred_collection_position(_,_,let(binding(_,_),none)).

collection_peer(vec,[Peer,Read],Peer,Read,[]).
collection_peer(dict,[First,Peer,Second,Read],Peer,Read,[First,Second]).

literal_input(Rules,I,F,N,T) :-
    trie_lookup(I,node(N),value(F,K,_,_)), modeled_feature(literal(K)),
    once(derive(Rules,synth([],literal(K),T,row([],[])),_)).

collection_obligation(vec,[],T,synth([],vec([T,T]),Result,row([],[])),Result).
collection_obligation(dict,Keys,T,synth([],dict(Keys,[T,T]),Result,row([],[])),Result).

vector_call_context(Rules,I,F,N,Position,R,T,Parent,invocation(Call,Result,Parent,T)) :-
    trie_lookup(I,vector_root_call(N),site(Kind,Call)),
    Call = node(F,N,call,[C|Args],Hint,_,_),
    call_result_context(I,F,N,Kind,R,Hint,Result),
    trie_lookup(I,decision(N),decision(_,some(D),_,_,_)),
    trie_lookup(I,signature(D),signature(_,Params,RawReturn,_)),
    \+ trie_lookup(I,inferred_result(D),true),
    same_length(Params,Args), maplist(written_parameter(I,D),Params,Templates),
    nth1(Position,Templates,Template),
    trie_lookup(I,node(C),value(F,Target,_,_)),
    declaration_context(Rules,I,D,Target,RawReturn,Templates,Template,T),
    \+ sub_term(rigid(_,_),T).

call_result_context(I,F,N,Kind,_,none,discarded) :- vector_call_position(I,F,N,Kind).
call_result_context(I,F,N,Kind,R,Hint,required(T)) :-
    Hint \== none,
    written_root(I,F,Kind,N,R,T), observed_type(Hint,T).

written_root(_,_,let(binding(_,_),some(Text)),_,_,T) :- explicit(Text,T).
written_root(I,F,expr,N,R,T) :-
    trie_lookup(I,vector_last_root(F),N),
    \+ trie_lookup(I,inferred_result(F),true),
    observed_type(R,T),
    \+ sub_term(rigid(_,_),T).

written_parameter(I,D,param(Key,_,false,Wire),T) :-
    \+ trie_lookup(I,omitted_parameter(D,Key),true), observed_type(Wire,T), type_term(T).

% A committed instance must pass the invocation check below, but it is not
% a source of context. With omitted arguments only a binder-free written
% parameter supplies context; with explicit arguments instantiate it.
declaration_context(_,I,D,name(_),_,_,T,T) :-
    ( trie_lookup(I,binders(D),Binders) -> Binders = binders([_|_],none) ; true ).
declaration_context(Rules,I,D,apply(Texts),RawReturn,Templates,Template,T) :-
    trie_lookup(I,binders(D),binders(Names,none)),
    explicit_parameter(Rules,Names,Texts,RawReturn,Templates,Template,T).

explicit_parameter(Rules,Names,Texts,RawReturn,Templates,Template,T) :-
    maplist(explicit,Texts,Args), same_length(Names,Args), observed_type(RawReturn,Return),
    declaration_binders(Names,[Return|Templates],Bs),
    modeled_feature(ordered(Bs,Args,[Template])),
    once(derive(Rules,instantiate(Bs,Args,Template,T),_)).

vector_call_position(I,F,N,expr) :- trie_lookup(I,vector_last_root(F),Last), N \== Last.
vector_call_position(_,_,_,let(binding(_,_),none)).

confirm_consumer(_,_,_,_,_,none).
confirm_consumer(Rules,I,Path,_,_,conditional(Parent,T)) :- !,
    confirm_conditional_chain(Rules,I,Path,T,Parent).
confirm_consumer(_,I,Path,F,_,collection(Node,Peer,Keys,KeyTypes,Leaves,Result,T)) :- !,
    Node = node(F,N,_,_,Hint,A,Effects), T = adt(builtin,'Vec',[Element]),
    ( collection_observation(Hint,A,Result), Effects == [],
      trie_lookup(I,vector_peer_children(F,Peer),peer(Leaves,[])),
      child_collection_observation(I,F,Peer,T),
      maplist(child_collection_observation(I,F),Keys,KeyTypes),
      forall(member(Leaf,Leaves), child_collection_observation(I,F,Leaf,Element)) -> true
    ; throw(error(invalid_certificate(Path,N,delayed_vector_collection(Result)),
        'Compare the inferred collection and its independent literal contributions')) ).
confirm_consumer(Rules,I,Path,F,Return,invocation(Call,Result,Parent,T)) :-
    check_call(Rules,I,Path,body(F,Return,false,none),Call,Status), Status == admitted,
    confirm_call_result(Rules,I,Path,Call,Result),
    confirm_conditional_chain(Rules,I,Path,T,Parent).

child_collection_observation(I,F,N,T) :-
    trie_lookup(I,node(N),value(F,_,Hint,Actual)), collection_observation(Hint,Actual,T).

collection_observation(Hint,Actual,T) :-
    ( Hint == none ; observed_type(Hint,T) ), observed_type(Actual,T).

confirm_call_result(_,_,_,_,discarded).
confirm_call_result(Rules,I,Path,node(_,N,call,_,_,A,_),required(T)) :-
    observed_type(A,U), scoped_comparable(I,U,T),
    ( once(derive_scoped(Rules,I,assignable(U,T),_)) -> true
    ; throw(error(invalid_certificate(Path,N,delayed_vector_call_result(U,T)),
        'Compare the admitted call with the written root result type')) ).

confirm_conditional_chain(_,_,_,_,none).
confirm_conditional_chain(Rules,I,Path,T,some(N)) :-
    trie_lookup(I,vector_conditional(N),link(Node,Parent)),
    Node = node(_,N,_,_,Hint,_,_),
    ( observed_type(Hint,T), check_conditional(Rules,I,Path,Node,false,contextual) ->
        confirm_conditional_chain(Rules,I,Path,T,Parent)
    ; throw(error(invalid_certificate(Path,N,delayed_vector_branch_context(T)),
        'Compare the conditional result path with its written root type')) ).
