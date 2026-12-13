synth(direct(1,[fn([],none,int,row([ref(builtin,fs),ref(builtin,stdio)],[]))],int),call(1,[arg(fn([],none,int,row([ref(builtin,stdio)],[])),accepted)]),int,row([],[])).
synth(direct(1,[fn([record([x-int,y-bool])],none,int,row([],[]))],int),call(1,[arg(fn([record([x-int])],none,int,row([],[])),accepted)]),int,row([],[])).
synth(direct(1,[fn([],some(record([x-int,y-bool])),int,row([],[]))],int),call(1,[arg(fn([],some(record([x-int])),int,row([],[])),accepted)]),int,row([],[])).
synth(direct(1,[fn([],none,record([x-int]),row([],[]))],int),call(1,[arg(fn([],none,record([x-int,y-bool]),row([],[])),accepted)]),int,row([],[])).
synth(direct(1,[fn([fn([],none,int,row([],[]))],none,int,row([],[]))],int),call(1,[arg(fn([fn([],none,int,row([ref(builtin,stdio)],[]))],none,int,row([],[])),accepted)]),int,row([],[])).
synth(direct(1,[fn([fn([record([])],none,int,row([],[]))],none,int,row([],[]))],int),call(1,[arg(fn([fn([record([x-int])],none,int,row([],[]))],none,int,row([],[])),accepted)]),int,row([],[])).
