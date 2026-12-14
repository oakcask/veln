select_many_signature(select_many_priority,adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[int])]),
    [adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[int])])],
    adt(builtin,'Option',[record([index-int,value-int])]),[concurrency]).
select_many_signature(select_many_timeout_cancellable,adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[string])]),
    [adt(builtin,'List',[adt(owner(resolved,'Receiver'),'Receiver',[string])]),int,adt(owner(resolved,'CancelToken'),'CancelToken',[])],
    adt(builtin,'Result',[adt(builtin,'Option',[record([index-int,value-string])]),adt(owner(resolved,'SelectError'),'SelectError',[])]),[time,concurrency]).
