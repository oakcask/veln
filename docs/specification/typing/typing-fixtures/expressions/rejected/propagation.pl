synth([],try(adt(owner(p,m),'Result',[int,string])),int,row([],[])).
synth([],try(adt(builtin,'Result',[int,string])),string,row([],[])).
synth(propagate(bool),try(singleton(adt(builtin,'Result',[int,string]),'Ok')),int,row([],[])).
