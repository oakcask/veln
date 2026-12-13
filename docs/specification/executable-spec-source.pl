:- module(executable_spec_source, [read_spec_terms/3]).

% Read the unexpanded source as data. Each specification declares the only
% directives it permits; even those directives are never run by the reader.
read_spec_terms(Path, AllowedDirectives, Terms) :-
    setup_call_cleanup(open(Path, read, Stream, [encoding(utf8)]),
        read_terms(Stream, AllowedDirectives, Terms), close(Stream)).

read_terms(Stream, Allowed, Terms) :-
    read_term(Stream, Term, [syntax_errors(error), term_position(Position),
                             quasi_quotations(Quotations)]),
    stream_position_data(line_count, Position, Line),
    ( Quotations \== [] -> throw(error(unsupported_spec_quotation(Line), _))
    ; Term == end_of_file, at_end_of_stream(Stream) -> Terms = []
    ; nonvar(Term), Term = (:- Directive) ->
        ( member(Pattern, Allowed), subsumes_term(Pattern, Directive) -> true
        ; throw(error(unsupported_spec_directive(Line, Directive), _)) ),
        read_terms(Stream, Allowed, Terms)
    ; source_head(Term, Head),
      ( callable(Head), functor(Head, Name, _), memberchk(Name, [term_expansion, goal_expansion])
      -> throw(error(unsupported_spec_expansion(Line, Name), _))
      ; Terms = [line(Line, Term) | Rest], read_terms(Stream, Allowed, Rest) )
    ).

source_head(Term, Head) :-
    ( var(Term) -> Head = Term
    ; Term = (Head :- _) -> true
    ; Term = (Head --> _) -> true
    ; Head = Term ).
