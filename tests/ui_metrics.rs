use twikit::ui_metrics::solve_ui_metrics;

#[test]
fn solves_simple_return_object_without_runtime() {
    let result = solve_ui_metrics("function abcde() { return ({'rf':{}, 's':'ok'}); }")
        .expect("simple ui_metrics object");

    assert_eq!(result, r#"{"rf":{}, "s":"ok"}"#);
}

#[test]
fn solves_minified_obfuscated_function_pattern() {
    let script = r#"
        var ignored=1;function abcde(){var qwert=false,asdfg={};asdfg.rf={};asdfg.s=(!qwert||qwert)==qwert?"bad":"ok";return asdfg;}
    "#;

    let result = solve_ui_metrics(script).expect("minified ui_metrics function");

    assert_eq!(result, r#"{"rf":{},"s":"ok"}"#);
}

#[test]
fn falls_back_to_js_runtime_when_regex_cannot_extract_object() {
    let script = r#"
        function abcde() {
            var root = document.createElement("div");
            var child = document.createElement("span");
            root.appendChild(child);
            var payload = {};
            payload.rf = {};
            payload.s = root.children[0].tagName + ":" + document.getElementsByTagName("body").length;
            return payload;
        }
    "#;

    let result = solve_ui_metrics(script).expect("runtime-solved ui_metrics function");

    assert_eq!(result, r#"{"rf":{},"s":"span:1"}"#);
}
