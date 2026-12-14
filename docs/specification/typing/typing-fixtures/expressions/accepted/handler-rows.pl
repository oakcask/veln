handler_arguments([int],[arg(int,accepted)]).
% The first entry removes the second entry's retained dependency.
handle_result([entry([yes,no],[no,no],[no,no]),entry([no,yes],[no,no],[yes,no])],body(int,[no,yes]),int,[no,no]).
% An entry cannot remove its own argument effects.
handle_result([entry([yes],[yes],[no])],body(int,[no]),int,[yes]).
