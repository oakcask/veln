% The documented one-byte helper has no little-endian alias.
synth(prelude,helper(byte_read_u8_le,[adt(owner(resolved,'ByteView'),'ByteView',[])]),
      adt(builtin,'Result',[int,string]),row([],[])).
