use std::fmt;

/// A Todoist personal API token.
///
/// `Debug` hides the value and there is no `Display`, so the token cannot reach a log by accident
/// (docs/specs.md, section 6.7).
#[derive(Clone, PartialEq, Eq)]
pub struct ApiToken(String);

impl ApiToken {
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The raw token, for the HTTP header and the keyring only: never format or log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiToken(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_token() {
        let token = ApiToken::new("0123456789abcdef");
        assert_eq!(format!("{token:?}"), "ApiToken(<redacted>)");
    }
}
