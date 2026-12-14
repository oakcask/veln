arm_residual(adt(owner(demo,states),'Signal',[]),['Amber','Green','Red'],[yes,yes,yes],[yes,no,no],singleton(adt(owner(demo,states),'Signal',[]),'Green')).
arm_residual(adt(owner(demo,states),'Signal',[]),['Amber','Green','Red'],[no,yes,yes],[yes,no,no],finite_set(adt(owner(demo,states),'Signal',[]),['Green','Red'])).
arm_residual(adt(owner(demo,states),'Signal',[]),['Amber','Green','Red'],[yes,no,no],[yes,no,no],singleton(adt(owner(demo,states),'Signal',[]),'Amber')).
