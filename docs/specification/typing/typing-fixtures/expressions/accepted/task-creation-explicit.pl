% These outcomes concern signature derivation, not job or context assignment.
task_explicit_signature(spawn,[string],fn([],none,int,row([],[])),[fn([],none,string,row([],[]))],adt(owner(resolved,'Task'),'Task',[string])).
task_explicit_signature(spawn_with,[bool],fn([int],none,string,row([],[])),[fn([int],none,bool,row([],[])),int],adt(owner(resolved,'Task'),'Task',[bool])).
task_explicit_signature(spawn_with,[bool,string],fn([int],none,string,row([ref(builtin,db)],[])),[fn([string],none,bool,row([ref(builtin,db)],[])),string],adt(owner(resolved,'Task'),'Task',[bool])).
