//! Page machines: each page or action is a value that says which request to
//! send next and, fed the response, either asks for another or is done. A
//! driver (reqwest on the server, Android HttpURLConnection/HttpEngine in the app) moves the bytes:
//!
//! ```text
//! let mut step = machine.start();
//! loop {
//!     step = match step {
//!         Step::Send(request) => machine.feed(transport.send(request)?),
//!         Step::Done(result) => break result,
//!     };
//! }
//! ```
//!
//! A machine reports a dead session as [`VtopError::SessionExpired`]; the
//! driver then signs in again and starts a new machine.

use crate::error::{VtopError, VtopResult};
use crate::http::{Request, Response, vtop_outage_error};

/// What a machine wants next. `Debug` never shows a `Done` value: it can
/// be a whole signed-in page, CSRF token and all.
pub enum Step<T> {
    Send(Request),
    Done(VtopResult<T>),
}

impl<T> std::fmt::Debug for Step<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Send(request) => f.debug_tuple("Send").field(request).finish(),
            Self::Done(Ok(_)) => f.write_str("Done(Ok(..))"),
            Self::Done(Err(error)) => f.debug_tuple("Done").field(&Err::<(), _>(error)).finish(),
        }
    }
}

/// One page or action, driven to completion by [`Step`]s.
pub trait Machine {
    type Output;
    /// The first step. Called once.
    fn start(&mut self) -> Step<Self::Output>;
    /// The answer to the last [`Step::Send`].
    fn feed(&mut self, response: Response) -> Step<Self::Output>;
}

/// A borrowed machine runs the same, so the caller can read its state
/// afterwards.
impl<M: Machine> Machine for &mut M {
    type Output = M::Output;

    fn start(&mut self) -> Step<M::Output> {
        (**self).start()
    }

    fn feed(&mut self, response: Response) -> Step<M::Output> {
        (**self).feed(response)
    }
}

/// A boxed machine, as [`crate::spec`] builds them.
impl<M: Machine + ?Sized> Machine for Box<M> {
    type Output = M::Output;

    fn start(&mut self) -> Step<M::Output> {
        (**self).start()
    }

    fn feed(&mut self, response: Response) -> Step<M::Output> {
        (**self).feed(response)
    }
}

/// What a signed-in request needs from the session. `Debug` hides the CSRF
/// token and the registration number.
#[derive(Clone, PartialEq, Eq)]
pub struct Signed {
    /// `https://vtop.vitap.ac.in`, without a trailing slash.
    pub base_url: String,
    pub csrf: String,
    pub registration_number: String,
}

impl Signed {
    pub fn url(&self, path: &str) -> String {
        // `base_url` is a public field; a trailing slash on it must not
        // turn every path into `//vtop/…`.
        format!("{}{path}", self.base_url.trim_end_matches('/'))
    }
}

impl std::fmt::Debug for Signed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `base_url` is a public field: never print userinfo or a query a
        // caller may have put in it.
        write!(f, "Signed({})", crate::http::debug_url(&self.base_url))
    }
}

/// One signed-in request whose answer, read by `read` (by default
/// [`signed_page`]), is the result.
pub struct OnePost<T = String> {
    request: Option<Request>,
    read: fn(&Response) -> VtopResult<T>,
}

impl OnePost {
    pub fn new(request: Request) -> Self {
        Self::reading(request, signed_page)
    }
}

impl<T> OnePost<T> {
    pub fn reading(request: Request, read: fn(&Response) -> VtopResult<T>) -> Self {
        Self {
            request: Some(request),
            read,
        }
    }
}

impl<T> Machine for OnePost<T> {
    type Output = T;

    fn start(&mut self) -> Step<T> {
        match self.request.take() {
            Some(request) => Step::Send(request),
            None => Step::Done(Err(VtopError::ConfigurationError(
                "machine started twice".into(),
            ))),
        }
    }

    fn feed(&mut self, response: Response) -> Step<T> {
        Step::Done((self.read)(&response))
    }
}

/// The page of a response to a signed-in request. VTOP being down or slow
/// (502, 503, 504) is [`VtopError::VtopUnavailable`] and leaves the session
/// alone. A bounce to the login page, or a 4xx (how VTOP answers some dead
/// sessions), is [`VtopError::SessionExpired`]. Any other failure status is
/// [`VtopError::VtopServerError`].
pub fn signed_page(response: &Response) -> VtopResult<String> {
    if let Some(error) = vtop_outage_error(response.status) {
        return Err(error);
    }
    if is_login_url(&response.url) || response.redirect().is_some_and(is_login_url) {
        return Err(VtopError::SessionExpired);
    }
    match response.status {
        200..=299 => {
            let html = response.text();
            if let Some(message) = unavailable_menu_message(&html) {
                return Err(VtopError::VtopServerError(message));
            }
            Ok(html)
        }
        // Rate-limited is not a dead session: re-signing in at once only
        // makes it worse.
        429 => Err(VtopError::VtopUnavailable(
            "VTOP is busy right now. Please try again in a bit.".into(),
        )),
        400..=499 => Err(VtopError::SessionExpired),
        status => Err(VtopError::VtopServerError(format!(
            "VTOP returned HTTP {status}"
        ))),
    }
}

/// VTOP returns HTTP 200 with a `#msgBox` modal when a menu endpoint moved or
/// was turned off ("This menu is not available at present!!!"). Failing here
/// keeps parsers from overwriting cached data with an empty page. Only that
/// message fails the page: the same modal carries other information (an
/// action's confirmation, say), and failing those pages would report an
/// action that went through as an error and invite a duplicate retry.
fn unavailable_menu_message(html: &str) -> Option<String> {
    if !html.contains("msgBoxInfoText") {
        return None;
    }
    let el =
        crate::parser::html::find_first(html, |_, attrs| attrs.eq_attr("id", "msgBoxInfoText"))?;
    let text = crate::parser::word_text(el.inner);
    text.to_ascii_lowercase()
        .contains("not available")
        .then_some(text)
}

/// Whether `url` (absolute, scheme-relative or a path) is VTOP's login page.
pub fn is_login_url(url: &str) -> bool {
    let authority = url
        .split_once("://")
        .map(|(_, rest)| rest)
        .or_else(|| url.strip_prefix("//"));
    let path = match authority {
        // The path ends where the query/fragment begins: a `/` inside
        // `?next=/vtop/login` is not a path segment of this URL.
        Some(rest) => {
            let rest = rest.split(['?', '#']).next().unwrap_or_default();
            rest.find('/')
                .and_then(|at| rest.get(at..))
                .unwrap_or_default()
        }
        None => url.split(['?', '#']).next().unwrap_or_default(),
    };
    let path = path.to_ascii_lowercase();
    // Duplicate leading slashes and a missing one name the same page;
    // a segment boundary (including `;jsessionid=…`) is still required,
    // so `/vtop/loginXYZ` is not the login page.
    let path = format!("/{}", path.trim_start_matches('/'));
    path == "/vtop/login"
        || path
            .strip_prefix("/vtop/login")
            .is_some_and(|rest| rest.starts_with(['/', '?', '#', ';']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, url: &str, location: Option<&str>) -> Response {
        Response {
            status,
            headers: location.map_or_default(|to| vec![("Location".into(), to.into())]),
            url: url.into(),
            body: b"<html>page</html>".to_vec(),
        }
    }

    #[test]
    fn signed_page_sorts_answers() {
        let page = "https://vtop.example/vtop/processViewTimeTable";
        assert_eq!(
            signed_page(&answer(200, page, None)).unwrap(),
            "<html>page</html>"
        );
        for expired in [
            answer(200, "https://vtop.example/vtop/login", None),
            answer(302, page, Some("/vtop/login")),
            answer(302, page, Some("https://vtop.example/vtop/login?error")),
            answer(404, page, None),
        ] {
            assert_eq!(
                signed_page(&expired),
                Err(VtopError::SessionExpired),
                "{expired:?}"
            );
        }
        assert!(matches!(
            signed_page(&answer(503, page, None)),
            Err(VtopError::VtopUnavailable(_))
        ));
        assert!(matches!(
            signed_page(&answer(504, page, None)),
            Err(VtopError::VtopUnavailable(_))
        ));
        assert!(matches!(
            signed_page(&answer(500, page, None)),
            Err(VtopError::VtopServerError(_))
        ));
        assert!(matches!(
            signed_page(&answer(429, page, None)),
            Err(VtopError::VtopUnavailable(_))
        ));
    }

    #[test]
    fn step_debug_never_shows_the_done_value() {
        // A Done page carries the CSRF token; Debug must not.
        let step: Step<String> = Step::Done(Ok("<input name=_csrf value=secret>".into()));
        assert_eq!(format!("{step:?}"), "Done(Ok(..))");
        let signed = Signed {
            base_url: "https://vtop.example/".into(),
            csrf: "c".into(),
            registration_number: "22BCE0001".into(),
        };
        assert_eq!(
            signed.url("/vtop/content"),
            "https://vtop.example/vtop/content"
        );
    }

    #[test]
    fn signed_debug_hides_base_url_userinfo() {
        let signed = Signed {
            base_url: "https://user:secret@vtop.example/?token=secret".into(),
            csrf: "secret".into(),
            registration_number: "22BCE0001".into(),
        };
        let shown = format!("{signed:?}");
        assert_eq!(shown, "Signed(https://vtop.example/)");
    }

    #[test]
    fn login_urls() {
        assert!(is_login_url("https://vtop.example/vtop/login"));
        assert!(is_login_url("/vtop/login/error"));
        assert!(is_login_url("//vtop.example/vtop/login?error"));
        assert!(!is_login_url("https://vtop.example/vtop/content"));
        assert!(!is_login_url("https://login.example/vtop/content"));
        assert!(!is_login_url("https://vtop.example/vtop/loginXYZ"));
        assert!(is_login_url(
            "https://vtop.example/vtop/login;jsessionid=abc"
        ));
        assert!(is_login_url("https://vtop.example//vtop/login"));
        assert!(is_login_url("vtop/login?error"));
        assert!(!is_login_url("https://vtop.example?next=/vtop/login"));
    }

    #[test]
    fn signed_page_rejects_unavailable_menu_modal() {
        let response = Response {
            status: 200,
            headers: Vec::new(),
            url: "https://vtop.example/vtop/hostel/StudentGeneralOuting".into(),
            body: br#"<div class="modal" id="msgBox"><div class="modal-body">
                <span id="msgBoxInfoText"> This menu is not available at present!!!</span>
                </div></div>"#
                .to_vec(),
        };
        assert_eq!(
            signed_page(&response),
            Err(VtopError::VtopServerError(
                "This menu is not available at present!!!".into()
            ))
        );
        // The same modal carrying a confirmation is not a dead menu: the
        // page (and the action it confirms) stands.
        let confirmed = Response {
            body: br#"<div class="modal" id="msgBox"><span id="msgBoxInfoText">Request submitted successfully</span></div>"#
                .to_vec(),
            ..response
        };
        assert!(signed_page(&confirmed).is_ok());
    }

    #[test]
    fn one_post_sends_once_then_reads_the_page() {
        let mut machine = OnePost::new(Request::get("https://vtop.example/vtop/x"));
        assert!(matches!(machine.start(), Step::Send(_)));
        let done = machine.feed(answer(200, "https://vtop.example/vtop/x", None));
        assert!(matches!(done, Step::Done(Ok(ref page)) if page == "<html>page</html>"));
        assert!(matches!(machine.start(), Step::Done(Err(_))));
    }
}
