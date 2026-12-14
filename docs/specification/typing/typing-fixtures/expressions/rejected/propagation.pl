synth([],try(adt(owner(p,m),'Result',[int,string])),int,row([],[])).
synth([],try(adt(builtin,'Result',[int,string])),string,row([],[])).
synth(propagate(bool),try(singleton(adt(builtin,'Result',[int,string]),'Ok')),int,row([],[])).
synth(propagate(record([x-int])),try(singleton(adt(builtin,'Result',[int,record([])]),'Ok')),int,row([],[])).
synth(propagate(adt(owner(p,m),state,[])),try(adt(builtin,'Result',[int,adt(owner(p,n),state,[])])),int,row([],[])).
propagation_scope(ordinary,forbidden).
propagation_scope(deferred,permitted).
synth([],try(bool),bool,row([],[])).
