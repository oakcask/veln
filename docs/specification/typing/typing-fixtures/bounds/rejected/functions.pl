join(fn([singleton(adt(owner(demo,states),'State',[]),'Closed')],none,singleton(adt(owner(demo,states),'State',[]),'Ready'),row([],[])),
     fn([singleton(adt(owner(demo,states),'State',[]),'Ready')],none,singleton(adt(owner(demo,states),'State',[]),'Closed'),row([],[])),
     fn([adt(owner(demo,states),'State',[])],none,adt(owner(demo,states),'State',[]),row([],[]))).
