handler_arguments([int],[]).
handler_arguments([int],[arg(bool,accepted)]).
% An inner entry cannot discharge an effect retained by an earlier outer entry.
handle_result([entry([no,yes],[no,no],[yes,no]),entry([yes,no],[no,no],[no,no])],body(int,[no,yes]),int,[no,no]).
handle_result([entry([yes],[no],[no])],body(int,[yes]),bool,[no]).
