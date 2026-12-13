synth(direct(1,[rest(int)],unit),call(1,[]),unit,row([],[])).
synth(direct(2,[int,rest(string)],int),call(2,[arg(int,accepted)]),int,row([],[])).
check(direct(2,[int,rest(string)],int),call(2,[arg(int,accepted),arg(string,accepted),arg(string,accepted)]),int,row([],[])).
synth(direct(1,[rest(adt(builtin,'Vec',[int]))],unit),call(1,[]),unit,row([],[])).
