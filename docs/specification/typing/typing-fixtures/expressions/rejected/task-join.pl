task_join_signature(adt(owner(other,task),'Task',[int]),
    [adt(owner(other,task),'Task',[int])],
    adt(builtin,'Result',[int,adt(owner(resolved,'JoinError'),'JoinError',[])]),[concurrency]).
