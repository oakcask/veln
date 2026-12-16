% These outcomes concern signature derivation, not initializer or callback admission.
provider_state_types(some(int),value(bool),int,adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[int]),[concurrency]).
provider_state_types(none,value(string),string,adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[string]),[concurrency]).
provider_state_types(none,variant(adt(builtin,'Option',[int])),adt(builtin,'Option',[int]),adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[adt(builtin,'Option',[int])]),[concurrency]).
provider_update_types(adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[int]),bool,fn([int,bool],none,record([result-string,state-bool]),row([],[])),[adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[int]),bool,fn([int,bool],none,record([result-string,state-int]),row([],[]))],string,[concurrency]).
