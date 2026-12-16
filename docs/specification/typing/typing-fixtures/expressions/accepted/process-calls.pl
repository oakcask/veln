runtime_signature([process,args],[],adt(builtin,'Vec',[string]),[process]).
runtime_signature([process,env],[string],adt(builtin,'Option',[string]),[process]).
runtime_signature([process,cwd],[],adt(builtin,'Result',[adt(builtin,'Path',[]),adt(owner(resolved,'ProcessError'),'ProcessError',[])]),[process]).
runtime_signature([process,exit],[int],unit,[process]).
