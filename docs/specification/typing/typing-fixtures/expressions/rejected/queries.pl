synth(prelude,query(list_is_empty,[adt(builtin,'Vec',[int])]),bool,row([],[])).
synth(prelude,query(dict_contains,[adt(builtin,'Dict',[string,int]),int]),bool,row([],[])).
synth(prelude,query(vec_len,[adt(builtin,'Vec',[string])]),bool,row([],[])).
unary_query_call(vec_len,adt(builtin,'Vec',[int]),[2,3],true,int).
unary_query_call(vec_len,adt(builtin,'List',[int]),[2],true,int).
