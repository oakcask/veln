synth(bound(x,string),local(y),string,row([],[])).
check(bound(x,float),local(x),int,row([],[])).
synth(bound(x,int),local(x),int,row([ref(builtin,stdio)],[])).
synth(variadic(xs,int),local(xs),int,row([],[])).
synth(bound(x,adt(owner(a,m),'State',[])),local(x),adt(owner(b,m),'State',[]),row([],[])).
check(bound(x,record([a-int])),local(x),record([a-int,b-string]),row([],[])).
check(bound(f,fn([],none,int,row([ref(builtin,fs)],[]))),local(f),fn([],none,int,row([],[])),row([],[])).
check(variadic(xs,int),local(xs),adt(builtin,'List',[string]),row([],[])).
