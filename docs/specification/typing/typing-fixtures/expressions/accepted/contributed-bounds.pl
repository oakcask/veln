contributed_bound([record([id-int]),record([id-int,label-string])],record([id-int])).
contributed_bound([record([id-int,label-string]),record([id-int])],record([id-int])).
contributed_bound([fn([record([id-int])],none,int,row([],[])),fn([record([id-int,label-string])],none,int,row([],[]))],fn([record([id-int,label-string])],none,int,row([],[]))).
