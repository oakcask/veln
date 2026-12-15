task_cancel_signature(adt(owner(resolved,'Task'),'Task',[int]),[adt(owner(resolved,'Task'),'Task',[string])],unit,[concurrency]).
task_cancel_signature(adt(owner(example,tasks),'Task',[int]),[adt(owner(example,tasks),'Task',[int])],unit,[concurrency]).
runtime_signature([task,join_error_is_cancelled],[int],bool,[concurrency]).
runtime_signature([task,join_error_is_cancelled],[adt(owner(resolved,'JoinError'),'JoinError',[])],bool,[]).
