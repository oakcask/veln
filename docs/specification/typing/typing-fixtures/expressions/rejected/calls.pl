synth(direct(1,[],int),call(2,[]),int,row([],[])).
synth(direct(1,[int],int),call(1,[]),int,row([],[])).
synth(direct(1,[],int),call(1,[arg(int,extra)]),int,row([],[])).
synth(direct(1,[int],int),call(1,[arg(string,accepted)]),int,row([],[])).
synth(direct(1,[int],int),call(1,[arg(int,rejected)]),int,row([],[])).
check(direct(1,[],int),call(1,[]),string,row([],[])).
synth(direct(1,[adt(builtin,'Vec',[int])],int),call(1,[]),int,row([],[])).
