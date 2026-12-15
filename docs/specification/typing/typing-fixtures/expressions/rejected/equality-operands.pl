equality_operands(int,string).
equality_operands(int,float).
equality_operands(adt(builtin,'Option',[int]),string).
equality_operands(adt(builtin,'Option',[int]),int).
equality_operands(adt(owner(p,a),'State',[]),adt(owner(p,b),'State',[])).
equality_operands(fn([int],none,int,row([],[])),fn([int],none,int,row([],[]))).
equality_operands(record([x-int]),record([x-int,y-int])).
