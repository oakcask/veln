recv_signature(from_receiver,adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'Receiver'),'Receiver',[int]),adt(builtin,'Option',[string])).
recv_admission(adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'Receiver'),'Receiver',[string]),[concurrency]).
recv_admission(adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'example::Receiver'),'example::Receiver',[int]),[concurrency]).
recv_signature(from_receiver,adt(owner(resolved,'Receiver'),'Receiver',[int]),
    adt(owner(resolved,'Receiver'),'Receiver',[string]),adt(builtin,'Option',[string])).
