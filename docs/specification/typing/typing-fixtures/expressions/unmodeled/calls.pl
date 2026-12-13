synth(direct(1,[adt(owner(pkg,m),'Phase',[string])],int),call(1,[arg(singleton(adt(owner(pkg,m),'Phase',[int]),'B'),accepted)]),int,row([],[])).
synth(direct(1,[record([item-record([x-adt(owner(m,n),box,[int])])])],int),call(1,[arg(record([item-record([x-adt(owner(m,n),box,[bool])])]),accepted)]),int,row([],[])).
synth(direct(1,[adt(owner(user,m),'Vec',[record([x-int])])],int),call(1,[arg(adt(owner(user,m),'Vec',[record([x-int,y-bool])]),accepted)]),int,row([],[])).
