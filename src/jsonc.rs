//! JSON as harness settings have it, with comments and trailing commas.
use jsonc_parser::{
    CollectOptions, ParseOptions, ParseResult, cst::CstRootNode, errors::ParseError,
};
use serde_json::Value;

/// The parser's defaults also take what harnesses refuse, such as missing
/// commas and single quotes.
pub const OPTIONS: ParseOptions = ParseOptions {
    allow_comments: true,
    allow_loose_object_property_names: true,
    allow_trailing_commas: true,
    allow_missing_commas: false,
    allow_single_quoted_strings: false,
    allow_hexadecimal_numbers: false,
    allow_unary_plus_numbers: false,
    allow_bare_decimal_point_numbers: false,
    allow_non_finite_numbers: false,
    allow_extended_string_escapes: false,
};

/// The value in a document, or none when it's empty.
pub fn value(text: &str) -> Result<Option<Value>, ParseError> {
    jsonc_parser::parse_to_serde_value(text, &OPTIONS)
}

pub fn ast<'a>(text: &'a str, collect: &CollectOptions) -> Result<ParseResult<'a>, ParseError> {
    jsonc_parser::parse_to_ast(text, collect, &OPTIONS)
}

/// A document to edit, which keeps its layout and comments.
pub fn root(text: &str) -> Result<CstRootNode, ParseError> {
    CstRootNode::parse(text, &OPTIONS)
}

#[cfg(test)]
mod tests {
    #[test]
    fn takes_what_harnesses_take_and_no_more() {
        for text in ["{\"a\": 1, // one\n}", "{\"a\": [1, 2,]}", ""] {
            assert!(super::value(text).is_ok(), "{text}");
        }
        for text in [
            "{\"a\": 1 \"b\": 2}",
            "{\"a\": 'b'}",
            "{\"a\": 0x1}",
            "{\"a\": 1",
        ] {
            assert!(super::value(text).is_err(), "{text}");
            assert!(super::root(text).is_err(), "{text}");
        }
    }
}
