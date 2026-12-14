synth(direct(1,[],int,row([ref(builtin,fs)],[])),call(1,[]),int,row([],[])).
synth(direct(1,[],int,row([ref(builtin,fs)],[])),call(1,[]),int,row([ref(builtin,fs),ref(builtin,stdio)],[])).
synth(direct(2,[int],unit,row([ref(builtin,net)],[])),call(2,[arg(int,rejected)]),unit,row([ref(builtin,net)],[])).
synth(direct(3,[int],int,row([ref(nominal,'api::Request')],[])),call(3,[arg(int,accepted)]),int,row([ref(nominal,'other::Request')],[])).
synth(direct(3,[int],int,row([ref(nominal,'api::Request')],[])),call(3,[arg(bool,accepted)]),int,row([ref(nominal,'api::Request')],[])).
