:- module(match_prerequisites,[match_prerequisite/6]).
:- use_module('type-terms.pl').
:- use_module('typing-model.pl').
:- use_module('operator-certificates.pl',[direct_divisor_refusal/5,integer_evaluation/5]).

% Check only the value tests preceding the first catch-all. The paths refer
% to selected fields and tags, not to the observed types of any arm or local.
match_prerequisite(Rules,I,Path,F,N,Status) :-
    Context = context(Rules,I,Path,F),
    ( trie_lookup(I,numeric_shape_children(N),[Base|Arms]) ->
        tests(Context,N,Base,Arms,Status)
    ; Status = unsupported ).

tests(_,_,_,[],clear).
tests(C,N,Base,[Arm|Arms],Status) :-
    C = context(_,I,_,_),
    ( trie_lookup(I,arm(N,Arm),P) ->
        ( ( P == wildcard ; P = binding(_,_) ) -> Status = clear
        ; findall(Steps,pattern_test(P,Steps),Paths),
          maplist(evaluation(C,Base),Paths,Results),
          combine(Results,Here),
          ( Here == refused -> Status = refused
          ; tests(C,N,Base,Arms,Rest), combine([Here,Rest],Status) ) )
    ; Status = unsupported ).

pattern_test(P,[]) :- memberchk(P,[int,bool,float,string,unit]).
pattern_test(fields(Fields),[field(K)|Steps]) :-
    member(K-P,Fields), pattern_test(P,Steps).
pattern_test(variant(_,_),[tag]).
pattern_test(variant(Names,Args),[payload(Names,Arity,J)|Steps]) :-
    nth0(J,Args,P), pattern_test(P,Steps), length(Args,Arity).

% `[]` requires the complete expression; a projection leaves unrelated
% siblings alone. Cache by resolved node and path, shared across all arms.
evaluation(C,N,Steps,Status) :-
    C = context(_,I,_,F),
    Key = match_evaluation(F,N,Steps),
    ( \+ length_at_most(Steps,8) -> Status = unsupported
    ; trie_lookup(I,Key,Cached) ->
        ( Cached == checking -> Status = unsupported ; Status = Cached )
    ; trie_insert(I,Key,checking),
      ( trie_lookup(I,node(N),value(F,K,_,_)),
        eval_shape(K,C,N,Steps,Result) -> Status = Result
      ; Status = unsupported ),
      trie_update(I,Key,Status) ).

length_at_most([],_).
length_at_most([_|Rest],N) :- N > 0, Next is N-1, length_at_most(Rest,Next).

combine(Results,Status) :-
    ( memberchk(refused,Results) -> Status = refused
    ; memberchk(unsupported,Results) -> Status = unsupported
    ; Status = clear ).

child(C,Steps,N,Status) :- evaluation(C,N,Steps,Status).

eval_shape(K,_,_,[],clear) :- modeled_feature(literal(K)).
eval_shape(local(Key,_),C,_,Steps,Status) :-
    C = context(_,I,_,F),
    ( trie_lookup(I,divisor_binding(Key),binding(let(Init,_),Prefix,none)) ->
        append(Prefix,Steps,Selected), evaluation(C,Init,Selected,Status)
    ; trie_lookup(I,divisor_parameter(F,Key),Type), Type \== none,
      \+ trie_lookup(I,omitted_parameter(F,Key),true) -> Status = clear
    ; Status = unsupported ).
eval_shape(field(K),C,N,Steps,Status) :-
    C = context(_,I,_,_), trie_lookup(I,field_base(N),Base),
    evaluation(C,Base,[field(K)|Steps],Status).
eval_shape(record(_),C,N,[field(K)|Steps],Status) :-
    C = context(_,I,_,_), trie_lookup(I,literal_field(N,K),child(Child)),
    evaluation(C,Child,Steps,Status).
eval_shape(K,C,N,Steps,Status) :-
    memberchk(K,[begin,branch]),
    C = context(_,I,_,_), trie_lookup(I,numeric_shape_children(N),Lines),
    ( append(Prefix,[Tail],Lines), \+ trie_lookup(I,decompose(Tail),_),
      \+ trie_lookup(I,defer_line(Tail),true) ->
        maplist(prefix_line(C),Prefix,Results), evaluation(C,Tail,Steps,TailStatus),
        combine([TailStatus|Results],Status)
    ; Steps == [], maplist(prefix_line(C),Lines,Results), combine(Results,Status) ).
eval_shape(if,C,N,Steps,Status) :-
    C = context(_,I,_,_), trie_lookup(I,numeric_shape_children(N),Children),
    conditional_evaluation(C,Steps,Children,Status).
eval_shape(match,C,N,Steps,Status) :-
    C = context(_,I,_,_), trie_lookup(I,numeric_shape_children(N),[Base|Arms]),
    % Unlike an arm's type, evaluation of a match result also needs its
    % scrutinee, even when the first arm does not perform a test.
    evaluation(C,Base,[],Input), maplist(child(C,Steps),Arms,Results),
    combine([Input|Results],Status).
eval_shape(call,context(_,I,_,_),N,[tag],clear) :-
    trie_lookup(I,selected_constructor(N),_).
eval_shape(call,C,N,[payload(Names,Arity,J)|Steps],Status) :-
    C = context(_,I,_,_), trie_lookup(I,selected_constructor(N),selected(_,Owner,Tag)),
    ( Names == [Tag] ; Names == [Owner,Tag] ),
    trie_lookup(I,constructor_arguments(N),Args), length(Args,Arity), nth0(J,Args,Child),
    evaluation(C,Child,Steps,Status).
eval_shape(name(_),context(_,I,_,_),N,[tag],clear) :-
    trie_lookup(I,selected_constructor(N),_).
eval_shape(prefix(_),C,N,[],Status) :-
    C = context(_,I,_,_), trie_lookup(I,prefix_operand(N),Operand),
    evaluation(C,Operand,[],Status).
eval_shape(binary(Op),C,N,[],Status) :-
    C = context(Rules,I,Path,F),
    trie_lookup(I,numeric_shape_children(N),[Left,Right]),
    ( modeled_feature(divisor(Op,dynamic)) ->
        Ref = source_integer(F,Right), integer_evaluation(Rules,I,Path,Ref,Value),
        ( Value == value(0), direct_divisor_refusal(Rules,I,Path,F,N) -> Own = refused
        ; Value \== missing, once(derive_scoped(Rules,I,divisor_admission(Op,Ref),_)) -> Own = clear
        ; Own = unsupported )
    ; once(derive(Rules,operator_family(Op,_),_)) -> Own = clear
    ; Own = unsupported ),
    maplist(child(C,[]),[Left,Right],Results), combine([Own|Results],Status).

prefix_line(C,N,Status) :-
    C = context(_,I,_,_),
    ( trie_lookup(I,defer_line(N),true) -> Status = unsupported
    ; evaluation(C,N,[],Status) ).

conditional_evaluation(C,Steps,[Last],Status) :- evaluation(C,Last,Steps,Status).
conditional_evaluation(C,Steps,[Guard,Then|Rest],Status) :-
    evaluation(C,Guard,[],G), evaluation(C,Then,Steps,T),
    conditional_evaluation(C,Steps,Rest,R), combine([G,T,R],Status).
