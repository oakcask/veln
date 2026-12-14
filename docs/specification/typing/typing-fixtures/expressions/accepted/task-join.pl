task_join_signature(adt(owner(resolved,'Task'),'Task',[record([value-int])]),
    [adt(owner(resolved,'Task'),'Task',[record([value-int])])],
    adt(builtin,'Result',[record([value-int]),adt(owner(resolved,'JoinError'),'JoinError',[])]),[concurrency]).
