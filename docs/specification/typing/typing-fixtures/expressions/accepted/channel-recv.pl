recv_signature(from_receiver,adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'Receiver'),'Receiver',[int]),adt(builtin,'Option',[int])).
recv_signature(expected(string),adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'Receiver'),'Receiver',[string]),adt(builtin,'Option',[string])).
recv_admission(adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'Receiver'),'Receiver',[int]),[concurrency]).
recv_signature(expected(string),unknown_receiver,
    adt(owner(resolved,'Receiver'),'Receiver',[string]),adt(builtin,'Option',[string])).
