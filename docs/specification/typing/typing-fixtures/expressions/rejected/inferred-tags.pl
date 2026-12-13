synth([],vec([singleton(adt(builtin,'Option',[int]),'None'),singleton(adt(builtin,'Option',[int]),'Some')]),adt(builtin,'Vec',[singleton(adt(builtin,'Option',[int]),'None')]),row([],[])).
synth([],arms([singleton(adt(builtin,'List',[string]),'Nil'),singleton(adt(builtin,'List',[string]),'Nil')]),adt(builtin,'List',[string]),row([],[])).
synth([],dict([singleton(adt(builtin,'Option',[int]),'None'),singleton(adt(builtin,'Option',[int]),'Some')],[int,int]),adt(builtin,'Dict',[adt(builtin,'Option',[int]),string]),row([],[])).
