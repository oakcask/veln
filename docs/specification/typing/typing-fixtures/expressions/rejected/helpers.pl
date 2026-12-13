synth(prelude,helper(int_to_string,[string]),string,row([],[])).
synth(prelude,helper(byte_count_to_int,[adt(owner(resolved,'ByteOffset'),'ByteOffset',[])]),int,row([],[])).
synth(prelude,helper(byte_count_to_int,[adt(owner(resolved,other),'ByteCount',[])]),int,row([],[])).
