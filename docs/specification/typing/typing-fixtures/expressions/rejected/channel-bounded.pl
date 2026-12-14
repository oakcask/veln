bounded_signature(int,[int],record([
    rx-adt(owner(resolved,'Receiver'),'Receiver',[string]),
    tx-adt(owner(resolved,'Sender'),'Sender',[int])]),[concurrency]).
bounded_signature(int,[float],record([
    rx-adt(owner(resolved,'Receiver'),'Receiver',[int]),
    tx-adt(owner(resolved,'Sender'),'Sender',[int])]),[concurrency]).
