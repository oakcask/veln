synth(prelude,helper(int_to_string,[int]),string,row([],[])).
synth(prelude,helper(byte_count,[int]),adt(builtin,'Result',[adt(owner(resolved,'ByteCount'),'ByteCount',[]),string]),row([],[])).
synth(prelude,helper(byte_chunk_len,[adt(owner(resolved,'ByteChunk'),'ByteChunk',[])]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[]),row([],[])).
synth(prelude,helper(byte_view_len,[adt(owner(resolved,'ByteView'),'ByteView',[])]),
      adt(owner(resolved,'ByteCount'),'ByteCount',[]),row([],[])).
