assignable(fn([adt(owner(demo,states),'State',[])],none,singleton(adt(owner(demo,states),'State',[]),'Ready'),row([],[])),
           fn([singleton(adt(owner(demo,states),'State',[]),'Ready')],none,adt(owner(demo,states),'State',[]),row([],[]))).
assignable(fn([],some(adt(owner(demo,states),'State',[])),singleton(adt(owner(demo,states),'State',[]),'Closed'),row([],[])),
           fn([],some(singleton(adt(owner(demo,states),'State',[]),'Closed')),adt(owner(demo,states),'State',[]),row([],[]))).
