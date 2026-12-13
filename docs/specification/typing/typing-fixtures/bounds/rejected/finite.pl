join(singleton(adt(owner(demo,states),'Signal',[]),'Amber'),singleton(adt(owner(demo,states),'Signal',[]),'Green'),adt(owner(demo,states),'Signal',[])).
meet(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Green']),finite_set(adt(owner(demo,states),'Signal',[]),['Green','Red']),singleton(adt(owner(demo,states),'Signal',[]),'Green')).
meet(singleton(adt(owner(demo,states),'Signal',[]),'Green'),singleton(adt(owner(demo,states),'Signal',[]),'Amber'),singleton(adt(owner(demo,states),'Signal',[]),'Amber')).
join(singleton(adt(owner(demo,states),'Signal',[]),'Amber'),
     singleton(adt(owner(demo,states),'Signal',[]),'Red'),
     adt(owner(demo,states),'Signal',[])).
