synth([],fields([a-string,b-int]),record([a-string,b-int]),row([],[])).
check([],fields([a-string,b-int]),record([b-int]),row([],[])).
check([],fields([item-record([x-int,y-bool]),z-string]),record([item-record([x-int])]),row([],[])).
