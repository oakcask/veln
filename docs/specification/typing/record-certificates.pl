:- module(record_certificates, [check_selection/6, check_initializer/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').
:- use_module('arm-read-certificates.pl', [arm_field_type/7]).

check_selection(Rules,Index,Path,node(F,Id,field(Name),Children,_,Actual,Effects),Failed,Status) :-
    ( Children = [Base], trie_lookup(Index,node(Base),value(F,_,_,Wire)) ->
        ( Wire = record(Ws), observed_type(Wire,T), type_term(T) ->
            ( trie_lookup(Index,arm(Id),_), memberchk(Name-Field,Ws), refinable(Field) ->
                ( once(derive(Rules,synth(T,field(Name),Declared,row([],[])),_)),
                  arm_field_type(Rules,Index,F,Id,Failed,Declared,Result) ->
                    selection(Rules,record([Name-Result]),Name,Actual,Failed,Status0)
                ; Status0 = unsupported )
            ; selection(Rules,T,Name,Actual,Failed,Status0) ),
            ( Effects == [], Status0 \== invalid -> Status = Status0
            ; invalid(Path,Id,field(Name,T,Actual,Effects)) )
        ; Status = unsupported )
    ; invalid(Path,Id,base(Children)) ).

selection(Rules,T,Name,Actual,Failed,Status) :-
    ( Actual == none ->
        ( derive(Rules,synth(T,field(Name),_,row([],[])),_) -> Status = missing
        ; Failed == true -> Status = absent_field
        ; Status = invalid )
    ; observed_type(Actual,Type), type_term(Type),
      outcome(Rules,synth(T,field(Name),Type,row([],[])),accepted) -> Status = synthesized
    ; Status = invalid ).

invalid(Path,Id,Detail) :-
    throw(error(invalid_certificate(Path,Id,Detail),
        'Compare the field labels, child types and observed result with Inference rules before relying on this record')).

check_initializer(Rules,Index,Path,node(F,Id,record(Names),Ids,Expected,Actual,Effects),Failed,Status) :-
    sort(Names,Unique),
    ( memberchk('',Names) -> Status = unsupported
    ; \+ same_length(Names,Unique) -> Status = unsupported
    ; maplist(child(Index,F),Ids,Names,Children) ->
        ( parent(Expected,Context) ->
            ( Effects == [], maplist(project(Context),Children), initializer(Rules,Children,Context,Actual,Failed,Result) -> Status = Result
            ; invalid(Path,Id,initializer(Names,Expected,Actual,Effects)) )
        ; Status = unsupported )
    ; invalid(Path,Id,children(Names,Ids)) ).

child(Index,F,Id,Name,child(Name,Expected,A)) :-
    trie_lookup(Index,node(Id),value(F,_,Expected,A)).
parent(none,free).
parent(record(Fields),record(Fs)) :- observed_type(record(Fields),record(Fs)), type_term(record(Fs)).

project(free,_).
project(record(Fs),child(K,E,_)) :-
    ( memberchk(K-T,Fs) -> observed_type(E,T) ; E == none ).

member_type(child(K,_,A),K-T) :- observed_type(A,T).

initializer(Rules,Children,Context,Actual,Failed,Result) :-
    ( Actual == none -> Result = missing
    ; maplist(member_type,Children,Pairs), keysort(Pairs,Fs), type_term(record(Fs)) ->
        observed_type(Actual,Type), type_term(Type),
        record_result(Rules,Context,Fs,Type,Failed,Result)
    ; Result = unsupported ).

record_result(Rules,free,Fs,T,_,synthesized) :-
    outcome(Rules,synth([],fields(Fs),T,row([],[])),accepted).
record_result(Rules,record(Required),Fs,T,Failed,Result) :-
    outcome(Rules,check([],fields(Fs),record(Required),row([],[])),Decision),
    ( Decision == accepted -> T == record(Required), Result = contextual
    ; Decision == rejected -> Failed == true, Result = invalid_record
    ; Result = unsupported ).
