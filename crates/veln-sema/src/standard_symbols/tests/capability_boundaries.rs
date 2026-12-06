use super::*;

#[test]
fn public_network_lookup_is_removed_but_private_system_adapter_remains() {
    assert_eq!(qualified_symbol(&path("net", "connect")), None);
    assert!(compiler_adapter_symbol("net_system_connect").is_some());
    assert_eq!(prelude_symbol("net_system_connect"), None);
}

#[test]
fn observation_host_adapters_are_reserved_for_standard_package_source() {
    for name in [
        "observation_json_line",
        "observation_export_write",
        "observation_export_identity",
    ] {
        assert!(compiler_adapter_symbol(name).is_some());
        assert_eq!(prelude_symbol(name), None);
    }
}

#[test]
fn cancellation_descriptors_publish_only_the_owner_authority_surface() {
    let time = QUALIFIED_SYMBOLS
        .iter()
        .filter(|symbol| symbol.module == Some("time"))
        .map(|symbol| symbol.name)
        .collect::<BTreeSet<_>>();
    for current in [
        "cancel_owner",
        "cancel_token_from",
        "cancel",
        "is_cancelled",
    ] {
        assert!(time.contains(current));
    }
    for removed in ["cancel_token", "cancel_owned", "is_cancelled_owner"] {
        assert!(!time.contains(removed));
        assert_eq!(qualified_symbol(&path("time", removed)), None);
    }
    let routes = crate::source_less_lookup::production_source_less_lookup_routes_for_test()
        .expect("valid source-less routes");
    for removed in [
        "time::cancel_token",
        "time::cancel_owned",
        "time::is_cancelled_owner",
    ] {
        assert!(!routes.iter().any(|route| route.lookup_key == removed));
    }
}
