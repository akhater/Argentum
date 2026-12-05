//! Error messages that say what went wrong, not just where. Ours; first
//! written for `profiles_online`, now used by every download.

/// What actually went wrong, not just where.
///
/// reqwest's own `Display` for a transport failure is "error sending request
/// for url (…)", which names the URL and says nothing about the cause — a DNS
/// failure, a refused connection, a proxy, an expired certificate and a
/// timeout all print the same sentence. The cause is one level down, in
/// `source()`, and hyper puts the useful part one level below that. So the
/// chain is walked and joined: "connection timed out" and "dns error" send a
/// person to different places, and the message they are shown should say which
/// one it was.
pub fn why(e: &dyn std::error::Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut cause = e.source();
    while let Some(c) = cause {
        let text = c.to_string();
        if !parts.iter().any(|p| p == &text) {
            parts.push(text);
        }
        cause = c.source();
    }
    parts.join(": ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failure has to say what failed. This is the whole point of `why`:
    /// reqwest prints the URL and stops, so the chain below it is where the
    /// difference between "no network" and "certificate" lives.
    #[test]
    fn a_cause_is_carried_through_to_the_message() {
        #[derive(Debug)]
        struct Layer(&'static str, Option<Box<Layer>>);
        impl std::fmt::Display for Layer {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.0)
            }
        }
        impl std::error::Error for Layer {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                self.1
                    .as_deref()
                    .map(|l| l as &(dyn std::error::Error + 'static))
            }
        }

        let e = Layer(
            "error sending request for url (https://api.github.com/...)",
            Some(Box::new(Layer(
                "client error",
                Some(Box::new(Layer("connection timed out", None))),
            ))),
        );
        let text = why(&e);
        assert!(text.contains("connection timed out"), "{text}");
        assert!(text.starts_with("error sending request"), "{text}");
    }

    /// The same cause repeated at two levels — which reqwest and hyper do —
    /// must not be printed twice.
    #[test]
    fn a_repeated_cause_is_said_once() {
        #[derive(Debug)]
        struct Same(Option<Box<Same>>);
        impl std::fmt::Display for Same {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("dns error")
            }
        }
        impl std::error::Error for Same {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                self.0
                    .as_deref()
                    .map(|s| s as &(dyn std::error::Error + 'static))
            }
        }
        assert_eq!(why(&Same(Some(Box::new(Same(None))))), "dns error");
    }
}
