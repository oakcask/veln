join(singleton(adt(owner(demo,states),'Signal',[]),'Amber'),singleton(adt(owner(demo,states),'Signal',[]),'Green'),finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Green'])).
join(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Green']),finite_set(adt(owner(demo,states),'Signal',[]),['Green','Red']),adt(owner(demo,states),'Signal',[])).
meet(finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Green']),singleton(adt(owner(demo,states),'Signal',[]),'Green'),singleton(adt(owner(demo,states),'Signal',[]),'Green')).
join(singleton(adt(owner(demo,states),'Signal',[]),'Amber'),
     singleton(adt(owner(demo,states),'Signal',[]),'Red'),
     finite_set(adt(owner(demo,states),'Signal',[]),['Amber','Red'])).
