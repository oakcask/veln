synth(direct(1,[],int),call(1,[]),int,row([],[])).
check(direct(2,[int,bool],string),call(2,[arg(int,accepted),arg(bool,accepted)]),string,row([],[])).
synth(direct(1,[record([x-int])],string),call(1,[arg(record([x-int]),accepted)]),string,row([],[])).
synth(direct(1,[adt(owner(pkg,m),'Phase',[int])],int),call(1,[arg(singleton(adt(owner(pkg,m),'Phase',[int]),'B'),accepted)]),int,row([],[])).
synth(direct(1,[adt(owner(pkg,m),'Phase',[int])],int),call(1,[arg(finite_set(adt(owner(pkg,m),'Phase',[int]),['A','B']),accepted)]),int,row([],[])).
synth(direct(1,[finite_set(adt(owner(pkg,m),'Phase',[int]),['A','B'])],int),call(1,[arg(singleton(adt(owner(pkg,m),'Phase',[int]),'B'),accepted)]),int,row([],[])).
synth(direct(1,[finite_set(adt(owner(pkg,m),'Phase',[int]),['A','B','C'])],int),call(1,[arg(finite_set(adt(owner(pkg,m),'Phase',[int]),['A','B']),accepted)]),int,row([],[])).
synth(direct(1,[record([item-record([x-int])])],int),call(1,[arg(record([item-record([x-int,y-bool]),z-string]),accepted)]),int,row([],[])).
