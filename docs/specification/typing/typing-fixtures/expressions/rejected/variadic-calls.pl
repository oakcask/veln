synth(direct(2,[int,rest(string)],int),call(2,[]),int,row([],[])).
synth(direct(2,[int,rest(string)],int),call(2,[arg(string,accepted)]),int,row([],[])).
synth(direct(2,[int,rest(string)],int),call(2,[arg(int,accepted),arg(string,accepted),arg(bool,accepted)]),int,row([],[])).
synth(direct(1,[rest(int)],unit),call(1,[arg(int,rejected)]),unit,row([],[])).
