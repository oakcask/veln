join(adt(builtin,'Option',[adt(builtin,'Option',[singleton(adt(owner(demo,states),'State',[]),'Ready')])]),
     adt(builtin,'Option',[adt(builtin,'Option',[singleton(adt(owner(demo,states),'State',[]),'Closed')])]),
     adt(builtin,'Option',[adt(builtin,'Option',[adt(owner(demo,states),'State',[])])])).
meet(adt(builtin,'Option',[adt(builtin,'Option',[singleton(adt(owner(demo,states),'State',[]),'Ready')])]),
     adt(builtin,'Option',[adt(builtin,'Option',[adt(owner(demo,states),'State',[])])]),
     adt(builtin,'Option',[adt(builtin,'Option',[singleton(adt(owner(demo,states),'State',[]),'Ready')])])).
