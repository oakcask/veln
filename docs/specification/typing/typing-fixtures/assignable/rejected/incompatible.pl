assignable(int, string).
assignable(adt(builtin, 'Option', [int]), adt(builtin, 'Option', [string])).
assignable(adt(builtin, 'Option', [adt(owner(demo, states), 'State', [])]),
           adt(builtin, 'Option', [singleton(adt(owner(demo, states), 'State', []), 'Ready')])).
assignable(singleton(adt(owner(demo, states), 'State', []), 'Ready'),
           singleton(adt(owner(demo, states), 'State', []), 'Closed')).
