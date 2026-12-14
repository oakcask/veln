contributed_bound([record([id-int]),record([id-int,label-string])],record([id-int,label-string])).
contributed_bound([record([id-int]),record([label-string])],record([])).
contributed_bound([fn([record([id-int])],none,int,row([],[])),fn([record([label-string])],none,int,row([],[]))],fn([record([id-int,label-string])],none,int,row([],[]))).
