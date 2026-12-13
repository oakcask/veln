assignable(singleton(adt(owner(demo, states), 'State', []), 'Ready'),
           adt(owner(demo, states), 'State', [])).
assignable(adt(builtin, 'Option', [singleton(adt(owner(demo, states), 'State', []), 'Closed')]),
           adt(builtin, 'Option', [adt(owner(demo, states), 'State', [])])).
