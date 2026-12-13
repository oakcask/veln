synth([],fields([a-string,b-int]),record([b-int]),row([],[])).
check([],fields([y-int]),record([x-int]),row([],[])).
check([],fields([x-bool]),record([x-int]),row([],[])).
check([],fields([item-record([y-int])]),record([item-record([x-int])]),row([],[])).
check([],fields([item-record([x-bool])]),record([item-record([x-int])]),row([],[])).
