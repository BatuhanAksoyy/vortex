//! The page's requests as the agent reads them.

use anyhow::Context as _;
use vortex_browser::{Body, NetworkRequest};

use super::{Browser, agent::CAUTION};

/// The newest ones; a page can make any number.
const MAX_LISTED: usize = 100;
const MAX_URL: usize = 200;
/// How much of a body is told; the agent can ask for more by script.
const MAX_BODY: usize = 4000;
/// Their values sign the user in.
const SECRET: [&str; 4] = [
    "authorization",
    "cookie",
    "proxy-authorization",
    "set-cookie",
];

/// A request without the body that came back for it.
pub(super) struct Asked {
    pub id: String,
    text: String,
}

impl Asked {
    pub fn with_body(&self, body: anyhow::Result<Body>) -> String {
        let body = match body {
            Ok(Body::Text { text, cut }) => {
                let start: String = text.chars().take(MAX_BODY).collect();
                let more = cut || start.len() < text.len();
                format!(
                    "{start}{}",
                    if more {
                        "\n… the rest is left out"
                    } else {
                        ""
                    }
                )
            }
            Ok(Body::Binary(size)) => format!("({size} bytes that are not text)"),
            Err(error) => format!("(no body: {error:#})"),
        };
        format!("{}\n\nWhat came back:\n{body}\n{CAUTION}", self.text)
    }
}

impl Browser {
    pub(super) fn requests_text(&self) -> String {
        let requests = self.requests();
        if requests.is_empty() {
            return "The page has made no requests since it loaded.".to_owned();
        }
        let failed = requests
            .iter()
            .filter(|request| went_wrong(request))
            .count();
        let left_out = requests.len().saturating_sub(MAX_LISTED);
        let mut lines = vec![match failed {
            0 => format!("{} requests, none failed:", requests.len()),
            failed => format!("{} requests, {failed} failed:", requests.len()),
        }];
        if left_out > 0 {
            lines.push(format!("… the first {left_out} are left out"));
        }
        let listed = requests.iter().enumerate().skip(left_out);
        lines.extend(listed.map(|(at, request)| format!("{}. {}", at + 1, line(request))));
        lines.push(CAUTION.to_owned());
        lines.join("\n")
    }

    /// Request `number` of the list.
    pub(super) fn request_text(&self, number: usize) -> anyhow::Result<Asked> {
        let request = number.checked_sub(1).and_then(|at| self.requests().get(at));
        let request = request.context("There is no such request; list them first.")?;
        let mut text = vec![line(request), "\nSent headers:".to_owned()];
        text.extend(request.headers.iter().map(header));
        if let Some(response) = &request.response {
            text.push("\nReceived headers:".to_owned());
            text.extend(response.headers.iter().map(header));
        }
        Ok(Asked {
            id: request.id.clone(),
            text: text.join("\n"),
        })
    }
}

fn went_wrong(request: &NetworkRequest) -> bool {
    let status = request.response.as_ref().map(|response| response.status);
    request.failed.is_some() || status.is_some_and(|status| status >= 400)
}

fn line(request: &NetworkRequest) -> String {
    let status = match (&request.failed, &request.response) {
        (Some(error), _) => format!("failed ({error})"),
        (None, Some(response)) => response.status.to_string(),
        (None, None) => "no answer yet".to_owned(),
    };
    let took = request.duration();
    let took = took.map_or_else(String::new, |took| format!(" {took:.0} ms"));
    let url: String = request.url.chars().take(MAX_URL).collect();
    let cut = if url.len() < request.url.len() {
        "…"
    } else {
        ""
    };
    format!("{} {status}{took} {url}{cut}", request.method)
}

fn header((name, value): &(String, String)) -> String {
    if SECRET.contains(&name.to_ascii_lowercase().as_str()) {
        format!("{name}: (hidden)")
    } else {
        format!("{name}: {value}")
    }
}

#[cfg(test)]
mod tests {
    use vortex_browser::Response;

    use super::*;

    #[test]
    fn a_request_is_a_line_and_what_signs_in_stays_out() {
        let request = NetworkRequest {
            url: "http://localhost:5173/api/notes".into(),
            method: "GET".into(),
            started: 1.,
            ended: Some(1.035),
            response: Some(Response {
                status: 500,
                ..Response::default()
            }),
            ..NetworkRequest::default()
        };
        assert_eq!(
            line(&request),
            "GET 500 35 ms http://localhost:5173/api/notes"
        );
        assert!(went_wrong(&request));
        assert_eq!(
            header(&("Set-Cookie".into(), "id=1".into())),
            "Set-Cookie: (hidden)"
        );
        assert_eq!(header(&("Accept".into(), "*/*".into())), "Accept: */*");
    }

    #[test]
    fn a_long_body_is_cut() {
        let asked = Asked {
            id: "1".into(),
            text: "GET 200 http://a/".into(),
        };
        let text = "x".repeat(MAX_BODY + 1);
        let told = asked.with_body(Ok(Body::Text { text, cut: false }));
        assert!(told.contains("the rest is left out"));
        let told = asked.with_body(Ok(Body::Binary(12)));
        assert!(told.contains("12 bytes"), "{told}");
    }
}
