synth(direct(1,[adt(builtin,'Vec',[int])],int),call(1,[arg(adt(builtin,'Vec',[string]),accepted)]),int,row([],[])).
synth(direct(1,[adt(owner(pkg,m),'Phase',[string])],int),call(1,[arg(singleton(adt(owner(pkg,m),'Phase',[int]),'B'),accepted)]),int,row([],[])).
synth(direct(1,[record([item-record([x-adt(owner(m,n),box,[int])])])],int),call(1,[arg(record([item-record([x-adt(owner(m,n),box,[bool])])]),accepted)]),int,row([],[])).
