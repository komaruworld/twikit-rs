//! Minimal DOM mocks and ui_metrics extraction helpers.

use boa_engine::{Context, Source};
use regex::Regex;

use crate::error::{Error, Result};

/// Mock element.
#[derive(Debug, Clone, Default)]
pub struct MockElement {
    /// Tag name.
    pub tag_name: String,
    /// Attributes.
    pub attributes: std::collections::BTreeMap<String, String>,
    /// Children.
    pub children: Vec<MockElement>,
}

impl MockElement {
    /// Append child.
    #[allow(non_snake_case)]
    pub fn appendChild(&mut self, child: MockElement) {
        self.children.push(child);
    }
    /// Remove self.
    pub fn remove(&mut self) {}
    /// Remove child.
    #[allow(non_snake_case)]
    pub fn removeChild(&mut self, _child: MockElement) {}
    /// Last child.
    #[allow(non_snake_case)]
    pub fn lastElementChild(&self) -> Option<&MockElement> {
        self.children.last()
    }
    /// Set attribute.
    #[allow(non_snake_case)]
    pub fn setAttribute(&mut self, name: &str, value: &str) {
        self.attributes.insert(name.into(), value.into());
    }
    /// Children.
    pub fn children(&self) -> &[MockElement] {
        &self.children
    }
}

/// Mock document.
#[derive(Debug, Clone, Default)]
pub struct MockDocument {
    /// Elements.
    pub elements: Vec<MockElement>,
}

impl MockDocument {
    /// Create element.
    #[allow(non_snake_case)]
    pub fn createElement(&self, tag_name: &str) -> MockElement {
        MockElement {
            tag_name: tag_name.into(),
            ..Default::default()
        }
    }
    /// Filter elements.
    pub fn _filter_elements(&self) -> Vec<MockElement> {
        self.elements.clone()
    }
    /// Get by tag.
    #[allow(non_snake_case)]
    pub fn getElementsByTagName(&self, tag_name: &str) -> Vec<MockElement> {
        self.elements
            .iter()
            .filter(|e| e.tag_name == tag_name)
            .cloned()
            .collect()
    }
}

/// Solve ui_metrics JavaScript into the value expected by onboarding.
///
/// Python twikit executes the obfuscated function through js2py. The Rust path
/// keeps cheap extraction for stable object shapes, then falls back to Boa for
/// obfuscated payloads that need real JavaScript execution.
pub fn solve_ui_metrics(ui_metrics: &str) -> Result<String> {
    let trimmed = ui_metrics.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    if looks_like_object(trimmed) {
        return Ok(normalize_quotes(trimmed));
    }

    if let Some(start) = find_return_object_start(trimmed) {
        if let Some(value) = extract_balanced_object(&trimmed[start..]) {
            return Ok(normalize_quotes(value));
        }
    }

    let function_pattern =
        Regex::new(r"(?s)function\s+[A-Za-z_$][A-Za-z0-9_$]*\s*\([^)]*\)\s*(\{.*\})")
            .expect("valid ui_metrics function regex");
    if let Some(captures) = function_pattern.captures(trimmed) {
        if let Some(body) = captures.get(1) {
            if let Some(start) = find_return_object_start(body.as_str()) {
                if let Some(value) = extract_balanced_object(&body.as_str()[start..]) {
                    return Ok(normalize_quotes(value));
                }
            }
        }
    }

    execute_ui_metrics(trimmed)
}

fn looks_like_object(input: &str) -> bool {
    input.starts_with('{') && input.ends_with('}')
}

fn normalize_quotes(input: &str) -> String {
    input.replace('\'', "\"")
}

fn find_return_object_start(input: &str) -> Option<usize> {
    let return_pos = input.find("return")?;
    let after_return = &input[return_pos + "return".len()..];
    let brace_offset = after_return.find('{')?;
    Some(return_pos + "return".len() + brace_offset)
}

fn extract_balanced_object(input: &str) -> Option<&str> {
    let mut depth = 0usize;
    let mut in_string: Option<char> = None;
    let mut escaped = false;

    for (idx, ch) in input.char_indices() {
        if let Some(quote) = in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                in_string = None;
            }
            continue;
        }

        match ch {
            '\'' | '"' => in_string = Some(ch),
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(&input[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn execute_ui_metrics(ui_metrics: &str) -> Result<String> {
    let inner_function = extract_function_body(ui_metrics).ok_or_else(|| {
        Error::Interactive("No function pattern found in ui_metrics input".into())
    })?;
    let inner_function = normalize_obfuscated_equality(inner_function);
    let script = format!(
        r#"
            const document = {{
                element_seq: [],
                createElement(tagName) {{
                    const element = {{
                        tagName,
                        document: this,
                        parentNode: null,
                        appendChild(child) {{
                            child.parentNode = this;
                            return child;
                        }},
                        remove() {{
                            const index = this.document.element_seq.indexOf(this);
                            if (index >= 0) {{
                                this.document.element_seq.splice(index, 1);
                            }}
                        }},
                        removeChild(child) {{
                            child.remove();
                            return child;
                        }},
                        setAttribute(_name, _value) {{}},
                        get children() {{
                            return this.document.element_seq.filter((element) => element.parentNode === this);
                        }},
                        get lastElementChild() {{
                            return this.children[this.children.length - 1];
                        }}
                    }};
                    this.element_seq.push(element);
                    return element;
                }},
                _filter_elements(callback) {{
                    return this.element_seq.filter(callback);
                }},
                getElementsByTagName(tagName) {{
                    return this._filter_elements((element) => element.tagName === tagName);
                }}
            }};
            document.createElement("body");
            function main() {inner_function}
            JSON.stringify(main());
        "#
    );

    let mut context = Context::default();
    let value = context
        .eval(Source::from_bytes(script.as_bytes()))
        .map_err(|err| {
            Error::Interactive(format!("ui_metrics JavaScript evaluation failed: {err}"))
        })?;
    let result = value.as_string().ok_or_else(|| {
        Error::Interactive("ui_metrics JavaScript did not return a string result".into())
    })?;
    Ok(result.to_std_string_escaped())
}

fn extract_function_body(input: &str) -> Option<&str> {
    let function_pattern = Regex::new(r"(?s)function\s+[A-Za-z_$][A-Za-z0-9_$]*\s*\([^)]*\)\s*\{")
        .expect("valid ui_metrics function regex");
    let matched = function_pattern.find(input)?;
    let body_start = matched.end() - 1;
    extract_balanced_object(&input[body_start..])
}

fn normalize_obfuscated_equality(input: &str) -> String {
    Regex::new(r"(![a-zA-Z]{5}\|\|[a-zA-Z]{5})==([a-zA-Z]{5})")
        .expect("valid ui_metrics equality regex")
        .replace_all(input, "$1===$2")
        .into_owned()
}
