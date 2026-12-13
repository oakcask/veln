check([],literal(string),int,row([],[])).
check([],literal(int),float,row([],[])).
synth([],literal(bool),unit,row([],[])).
synth([],literal(int),int,row([ref(builtin,stdio)],[])).
