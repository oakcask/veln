synth(bound(x,int),local(x),int,row([],[])).
check(bound(y,bool),local(y),bool,row([],[])).
synth(variadic(xs,int),local(xs),adt(builtin,'List',[int]),row([],[])).
synth(bound(x,record([a-rigid(ref(owner(m,n),f),'T')])),local(x),record([a-rigid(ref(owner(m,n),f),'T')]),row([],[])).
