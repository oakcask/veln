synth(direct(1,[],int),call(1,[]),int,row([],[])).
check(direct(2,[int,bool],string),call(2,[arg(int,accepted),arg(bool,accepted)]),string,row([],[])).
synth(direct(1,[record([x-int])],string),call(1,[arg(record([x-int]),accepted)]),string,row([],[])).
