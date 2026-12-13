synth([],arms([singleton(adt(owner(p,m),state,[]),a),singleton(adt(owner(p,m),state,[]),b)]),adt(owner(p,m),state,[]),row([],[])).
synth([],vec([singleton(adt(builtin,'Option',[int]),'None'),singleton(adt(builtin,'Option',[string]),'Some')]),adt(builtin,'Vec',[adt(builtin,'Option',[string])]),row([],[])).
