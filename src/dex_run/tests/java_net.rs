use super::super::*;
use super::helpers::*;

// cite: libcore URL.java#getProtocol, getHost, getPort, getPath, getQuery, getFile, getRef, getUserInfo, getAuthority, getDefaultPort
#[test]
fn builtin_url_accessors_parse_the_spec() {
    let program = DexProgram::new(Vec::new());
    let constructor = builtin_method("Ljava/net/URL;", "<init>", "V", &["Ljava/lang/String;"]);
    let url = program.allocate_object("Ljava/net/URL;".to_owned());
    assert_eq!(
        program.invoke_builtin_method(
            &constructor,
            Some(&test_invocation(vec![
                url.clone(),
                DexValue::String(std::rc::Rc::from(
                    "https://user@example.com:8443/path?q=1#frag"
                ))
            ]))
        ),
        Some(DexExecutionResult::Void)
    );

    let accessor =
        |name: &str, return_type: &str| builtin_method("Ljava/net/URL;", name, return_type, &[]);
    for (name, expected) in [
        ("getProtocol", "https"),
        ("getHost", "example.com"),
        ("getPath", "/path"),
        ("getQuery", "q=1"),
        ("getFile", "/path?q=1"),
        ("getRef", "frag"),
        ("getUserInfo", "user"),
        ("getAuthority", "user@example.com:8443"),
    ] {
        assert_eq!(
            program.invoke_builtin_method(
                &accessor(name, "Ljava/lang/String;"),
                Some(&test_invocation(vec![url.clone()]))
            ),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(expected)
            )))
        );
    }
    assert_eq!(
        program.invoke_builtin_method(
            &accessor("getPort", "I"),
            Some(&test_invocation(vec![url.clone()]))
        ),
        Some(DexExecutionResult::Int(8443))
    );
    assert_eq!(
        program.invoke_builtin_method(
            &accessor("getDefaultPort", "I"),
            Some(&test_invocation(vec![url]))
        ),
        Some(DexExecutionResult::Int(443))
    );
}
