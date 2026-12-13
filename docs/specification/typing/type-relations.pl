% Types, Compatibility and limits: assignable(Actual, Expected).
% These are rule data, not clauses to consult.
rule(assign_refl, assignable(T, T), []).

rule(assign_state_widen,
     assignable(singleton(adt(owner(demo, states), 'State', []), _Variant),
                adt(owner(demo, states), 'State', [])), []).

rule(assign_option,
     assignable(adt(builtin, 'Option', [A]), adt(builtin, 'Option', [B])),
     [assignable(A, B)]).
