synth([],body(empty),int,row([],[])).
synth([],body(value(bool)),unit,row([],[])).
synth([],body(value(int)),int,row([ref(builtin,fs)],[])).
