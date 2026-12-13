synth([],try(adt(builtin,'Result',[int,string])),int,row([],[])).
synth(propagate(string),try(singleton(adt(builtin,'Result',[bool,string]),'Err')),bool,row([],[])).
synth(propagate(int),try(finite_set(adt(builtin,'Result',[unit,int]),['Err','Ok'])),unit,row([],[])).
synth(propagate(int),try(singleton(adt(builtin,'Result',[singleton(adt(builtin,'Option',[int]),'None'),int]),'Ok')),singleton(adt(builtin,'Option',[int]),'None'),row([],[])).
synth(propagate(record([])),try(adt(builtin,'Result',[int,record([x-int])])),int,row([],[])).
synth(propagate(adt(owner(p,m),state,[])),try(adt(builtin,'Result',[int,singleton(adt(owner(p,m),state,[]),ready)])),int,row([],[])).
propagation_scope(ordinary,permitted).
propagation_scope(deferred,forbidden).
