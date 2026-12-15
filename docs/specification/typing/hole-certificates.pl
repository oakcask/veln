:- module(hole_certificates,[index_hole_roots/2,check_hole/7]).
:- use_module('direct-calls.pl',[explicit/2]).
:- use_module('constructor-certificates.pl',[selected_payload_types/8]).
:- use_module('typing-model.pl').
:- use_module('observed-types.pl',[observed_type/2]).
:- use_module('type-terms.pl',[type_term/1]).

% A root is not necessarily a tail. Root order includes deferred body
% lines, which can rule out the previous expression as the final line.
index_hole_roots(I,Facts) :-
    ( memberchk(node(_,_,hole,_,_,_,_),Facts) ->
        maplist(index_root(I),Facts), maplist(index_parent(I),Facts)
    ; true ).

index_root(I,root(F,Kind,N)) :- !,
    trie_update(I,last_root(F),N), trie_insert(I,written_root(F,N),Kind).
index_root(_,_).

index_parent(I,node(F,N,K,Children,_,_,_)) :- !,
    ( K == call, Children = [C|Args], \+ trie_lookup(I,pipeline_rhs(N),true) ->
        length(Args,Arity),
        forall(nth1(Position,Args,Arg), index_edge(I,F,Arg,argument(N,C,Position,Arity)))
    ; K = record(Keys), Keys = [_|_], same_length(Keys,Children),
      sort(Keys,Unique), same_length(Unique,Keys) ->
        maplist(index_field(I,F,N),Keys,Children)
    ; K == if, Children = [_,_|_] ->
        length(Children,Arity),
        ( 0 is Arity mod 2 -> Ends = required(unit) ; Ends = result(N) ),
        index_branches(I,F,Children,Ends)
    ; K == match, Children = [_|Arms] ->
        maplist(index_result(I,F,N),Arms)
    ; memberchk(K,[begin,branch]), last(Children,Tail),
      \+ trie_lookup(I,decompose(Tail),_) ->
        index_result(I,F,N,Tail)
    ; true ).
index_parent(_,_).

index_branches(_,_,[],_).
index_branches(I,F,[Last],Ends) :- index_edge(I,F,Last,Ends).
index_branches(I,F,[C,B|Rest],Ends) :-
    index_edge(I,F,C,required(bool)), index_edge(I,F,B,Ends), index_branches(I,F,Rest,Ends).
index_result(I,F,N,Child) :- index_edge(I,F,Child,result(N)).
index_field(I,F,N,Label,Child) :- index_edge(I,F,Child,field(N,Label)).

index_edge(I,F,N,Edge) :-
    ( trie_lookup(I,node(N),value(F,K,_,_)), functor(K,Form,_),
      memberchk(Form,[hole,call,record,if,match,begin,branch]) ->
        trie_insert(I,hole_parent(N),Edge)
    ; true ).

check_hole(Rules,I,Path,node(F,N,hole,_,Expected,Actual,Effects),Body,_,Status) :-
    ( Body = body(F,Return,false,_), hole_input(Rules,I,F,N,Return,Input),
      once(derive(Rules,hole_context(Input,Type),_)) ->
        ( same_context(Expected,Type), same_context(Actual,Type), Effects == [] -> Status = contextual
        ; throw(error(invalid_certificate(Path,N,hole_type(Type,Expected,Actual,Effects)),
                     'Compare the hole expectation with its enclosing declared context')) )
    ; Status = unsupported ).

same_context(none,none).
same_context(Wire,T) :- observed_type(Wire,T).

hole_input(Rules,I,F,N,Return,Input) :-
    \+ trie_lookup(I,defer_line(N),true),
    ( trie_lookup(I,written_root(F,N),Kind) -> written_input(I,Kind,F,N,Return,Input)
    ; trie_lookup(I,hole_parent(N),Edge), edge_input(Rules,I,F,Return,Edge,Input) ).

written_input(I,expr,F,N,Return,Input) :-
    trie_lookup(I,last_root(F),Last),
    ( N \== Last -> Input = discarded
    ; \+ trie_lookup(I,inferred_result(F),true),
      observed_type(Return,T), type_term(T), Input = required(T) ).
written_input(_,let(binding(_,_),some(Text)),_,_,_,required(T)) :- explicit(Text,T).

edge_input(_,_,_,_,required(T),required(T)).
edge_input(Rules,I,F,R,result(Parent),required(T)) :-
    hole_input(Rules,I,F,Parent,R,required(T)).
edge_input(Rules,I,F,R,field(Parent,Field),required(T)) :-
    hole_input(Rules,I,F,Parent,R,required(record(Fs))), memberchk(Field-T,Fs).
% Selection supplies context even when a direct argument is refused. For a
% constructor, project only from the independent enclosing requirement.
edge_input(Rules,I,F,R,argument(Parent,C,Position,Arity),required(T)) :-
    ( trie_lookup(I,decision(Parent),decision(_,some(Key),true,_,_)) ->
        \+ trie_lookup(I,binders(Key),_), \+ trie_lookup(I,local_target(Parent),_),
        trie_lookup(I,signature(Key),signature(_,Params,_,_)), length(Params,Arity),
        nth1(Position,Params,param(P,_,false,Wire)),
        \+ trie_lookup(I,omitted_parameter(Key,P),true), observed_type(Wire,T), type_term(T)
    ; hole_input(Rules,I,F,Parent,R,required(Base)),
      selected_payload_types(Rules,I,F,Parent,C,Base,Arity,Types), nth1(Position,Types,T) ).
