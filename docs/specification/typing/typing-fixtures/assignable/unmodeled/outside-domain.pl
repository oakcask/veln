assignable(record([value-int]), record([value-int])).
assignable(adt(owner(demo, states), 'Option', [int]), adt(builtin, 'Option', [int])).
assignable(adt(builtin, 'Option', [bool]), adt(builtin, 'Option', [bool])).
variance('Unresolved',invariant).
compare_arg(invariant,adt(owner(other,states),'State',[]),adt(owner(other,states),'State',[])).
