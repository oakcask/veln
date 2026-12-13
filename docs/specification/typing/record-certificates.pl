:- module(record_certificates, [check_selection/6]).
:- use_module('typing-model.pl').
:- use_module('type-terms.pl').
:- use_module('observed-types.pl').

check_selection(Rules,Index,Path,node(F,Id,field(Name),Children,_,Actual,Effects),Failed,Status) :-
    ( Children = [Base], trie_lookup(Index,node(Base),value(F,_,_,Wire)) ->
        ( Wire = record(_), observed_type(Wire,T), type_term(T) ->
            ( trie_lookup(Index,arm(Id),_), T = record(Fs), memberchk(Name-Declared,Fs),
              refinable(Declared) -> Status0 = unsupported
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
        'Compare the field label, base record and observed result with Inference rules before relying on the projection')).
