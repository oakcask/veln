% These outcomes concern signature derivation, not initializer or callback admission.
provider_state_types(some(int),value(bool),bool,adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[bool]),[concurrency]).
provider_state_types(none,value(string),string,adt(owner(resolved,'other::State'),'other::State',[string]),[concurrency]).
provider_state_types(none,value(string),string,adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[string]),[]).
provider_update_types(adt(owner(resolved,'other::State'),'other::State',[int]),bool,fn([int,bool],none,record([result-string,state-int]),row([],[])),[adt(owner(resolved,'other::State'),'other::State',[int]),bool,fn([int,bool],none,record([result-string,state-int]),row([],[]))],string,[concurrency]).
provider_update_types(adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[int]),bool,fn([int,bool],none,record([result-string,state-int]),row([ref(builtin,stdio)],[])),[adt(owner(resolved,'std::io_provider::State'),'std::io_provider::State',[int]),bool,fn([int,bool],none,record([result-string,state-int]),row([ref(builtin,stdio)],[]))],string,[concurrency]).
