synth(bound(x,int),local(x),int,row([],[])).
check(bound(y,bool),local(y),bool,row([],[])).
synth(variadic(xs,int),local(xs),adt(builtin,'List',[int]),row([],[])).
synth(bound(x,record([a-rigid(ref(owner(m,n),f),'T')])),local(x),record([a-rigid(ref(owner(m,n),f),'T')]),row([],[])).
check(bound(x,record([a-int,b-string])),local(x),record([a-int]),row([],[])).
check(bound(f,fn([],none,int,row([],[]))),local(f),fn([],none,int,row([ref(builtin,fs)],[])),row([],[])).
check(variadic(xs,int),local(xs),adt(builtin,'List',[int]),row([],[])).
