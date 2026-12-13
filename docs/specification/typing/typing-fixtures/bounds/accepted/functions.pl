join(fn([adt(owner(demo,states),'State',[])],none,singleton(adt(owner(demo,states),'State',[]),'Ready'),row([],[])),
     fn([singleton(adt(owner(demo,states),'State',[]),'Ready')],none,singleton(adt(owner(demo,states),'State',[]),'Closed'),row([],[])),
     fn([singleton(adt(owner(demo,states),'State',[]),'Ready')],none,adt(owner(demo,states),'State',[]),row([],[]))).
