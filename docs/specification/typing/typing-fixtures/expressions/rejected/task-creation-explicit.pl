% These outcomes concern signature derivation, not job or context assignment.
task_explicit_signature(spawn,[string,int],fn([],none,int,row([],[])),[fn([],none,string,row([],[]))],adt(owner(resolved,'Task'),'Task',[string])).
task_explicit_signature(spawn_with,[bool,string],fn([int],none,string,row([ref(builtin,db)],[])),[fn([int],none,bool,row([ref(builtin,db)],[])),int],adt(owner(resolved,'Task'),'Task',[bool])).
