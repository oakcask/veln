assignable(adt(owner(demo,states),'Producer',[singleton(adt(owner(demo,states),'State',[]),'Ready')]),adt(owner(demo,states),'Producer',[adt(owner(demo,states),'State',[])])).
assignable(adt(owner(demo,states),'Consumer',[adt(owner(demo,states),'State',[])]),adt(owner(demo,states),'Consumer',[singleton(adt(owner(demo,states),'State',[]),'Ready')])).
assignable(adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Ready')]),adt(owner(demo,states),'Ignored',[singleton(adt(owner(demo,states),'State',[]),'Closed')])).
assignable(adt(owner(demo,states),'Twice',[singleton(adt(owner(demo,states),'State',[]),'Ready')]),adt(owner(demo,states),'Twice',[adt(owner(demo,states),'State',[])])).
exact(adt(owner(demo,states),'Fixed',[singleton(adt(owner(demo,states),'State',[]),'Ready')]),adt(owner(demo,states),'Fixed',[singleton(adt(owner(demo,states),'State',[]),'Ready')])).
variance('Fixed',invariant).
compare_arg(invariant,singleton(adt(owner(demo,states),'State',[]),'Ready'),
                      singleton(adt(owner(demo,states),'State',[]),'Ready')).
