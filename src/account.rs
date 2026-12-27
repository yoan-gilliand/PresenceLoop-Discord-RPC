//! Asks Discord, once and only when the user presses the button, for the profile banner.
//!
//! Discord shows its own page in the browser, the user agrees to the "identify" permission, and the
//! browser hands a one-time code to a tiny listener on this computer. The access it gives is used for a
//! single question and then given back. Only the banner's address is kept.
//!
//! The Discord application needs "Public Client" switched on and `REDIRECT` in its list of redirects.
use crate::json;
use crate::state::BUILT_IN_APP;
use crate::sys;
use crate::update::sha256;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

const PORT: u16 = 47823;
pub const REDIRECT: &str = "http://127.0.0.1:47823/callback";
/// Counts attempts, so that a new one ends the wait of the one before.
static TURN: AtomicU32 = AtomicU32::new(0);

pub struct Login { listener: TcpListener, state: String, pub verifier: String, turn: u32 }

fn base64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}
fn challenge(verifier: &str) -> String {
    let hex = sha256(verifier.as_bytes());
    let raw: Vec<u8> = (0..32).filter_map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()).collect();
    base64url(&raw)
}

/// Starts listening and returns the page to open in the browser.
pub fn begin() -> Option<(String, Login)> {
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let (mut a, mut b) = ([0u8; 32], [0u8; 16]);
    if !sys::random(&mut a) || !sys::random(&mut b) {
        return None;
    }
    // An earlier attempt may need a moment to let go of the port.
    let listener = (0..10).find_map(|_| TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| std::thread::sleep(Duration::from_millis(100))).ok())?;
    listener.set_nonblocking(true).ok()?;
    let (verifier, state) = (base64url(&a), base64url(&b));
    let url = format!("https://discord.com/oauth2/authorize?client_id={BUILT_IN_APP}&response_type=code&scope=identify&redirect_uri=http%3A%2F%2F127.0.0.1%3A{PORT}%2Fcallback&state={state}&code_challenge={}&code_challenge_method=S256", challenge(&verifier));
    Some((url, Login { listener, state, verifier, turn }))
}

/// Waits for the browser to come back with the one-time code. None if the user said no or five minutes passed.
pub fn wait(l: &Login) -> Option<String> {
    let end = Instant::now() + Duration::from_secs(300);
    while Instant::now() < end && TURN.load(Relaxed) == l.turn {
        match l.listener.accept() {
            Ok((s, _)) => if let Some(answer) = visit(s, &l.state) { return answer },
            Err(_) => std::thread::sleep(Duration::from_millis(150)),
        }
    }
    None
}
/// Some(...) once the right page was asked for: the code, or None after a refusal.
fn visit(mut s: TcpStream, state: &str) -> Option<Option<String>> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut b = [0u8; 4096];
    let mut n = 0;
    while n < b.len() && !b[..n].windows(2).any(|w| w == b"\r\n") {
        match s.read(&mut b[n..]) { Ok(0) | Err(_) => break, Ok(k) => n += k }
    }
    let line = String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or("").to_string();
    let query = line.strip_prefix("GET /callback?").and_then(|l| l.split(' ').next());
    let get = |k: &str| query?.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).map(str::to_string);
    // The state proves that this answer belongs to our own question.
    let ours = get("state").as_deref() == Some(state);
    let code = get("code").filter(|c| ours && c.len() < 200 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    let text = if code.is_some() { crate::lang::tr("Done. You can close this page and go back to PresenceLoop.") } else { "PresenceLoop" };
    let page = format!("<!doctype html><meta charset=utf-8><title>PresenceLoop</title><body style=\"background:#161616;color:#f2f2f2;font:18px system-ui;padding:55px\">{text}");
    let _ = write!(s, "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", if ours { "200 OK" } else { "404 Not Found" }, page.len());
    ours.then_some(code)
}

/// The body of the request that turns the code into access.
pub fn form(code: &str, verifier: &str) -> String {
    format!("client_id={BUILT_IN_APP}&grant_type=authorization_code&code={code}&redirect_uri=http%3A%2F%2F127.0.0.1%3A{PORT}%2Fcallback&code_verifier={verifier}")
}
/// What to keep from Discord's answer: the banner's address, or the profile colour as "#rrggbb".
pub fn banner(profile: &[u8]) -> Option<String> {
    let v = json::parse(profile)?;
    let plain = |s: &str| !s.is_empty() && s.len() < 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let id = v.text("id").filter(|s| plain(s))?;
    match v.text("banner").filter(|s| plain(s)) {
        Some(b) => Some(format!("https://cdn.discordapp.com/banners/{id}/{b}.png?size=480")),
        None => v.num("accent_color").map(|n| format!("#{:06x}", n as u32 & 0xFF_FFFF)),
    }
}

/// The whole exchange, for Windows. The Mac does the same three requests in Swift.
#[cfg(windows)]
pub fn finish(l: &Login) -> Result<Option<String>, String> {
    use crate::update::request;
    const FORM: &str = "Content-Type: application/x-www-form-urlencoded\r\n";
    const FAILED: &str = "Discord didn't answer as expected. Try again later, or paste a link to your banner.";
    let Some(code) = wait(l) else { return Ok(None) };
    let fail = |_| FAILED.to_string();
    let answer = request("POST", "https://discord.com/api/v10/oauth2/token", FORM, form(&code, &l.verifier).as_bytes(), 1 << 16).map_err(fail)?;
    let token = json::parse(&answer).and_then(|v| v.text("access_token").map(str::to_string)).filter(|t| t.bytes().all(|b| b.is_ascii_graphic())).ok_or(FAILED)?;
    let profile = request("GET", "https://discord.com/api/v10/users/@me", &format!("Authorization: Bearer {token}\r\n"), b"", 1 << 16);
    // Give the access back whatever happened.
    let _ = request("POST", "https://discord.com/api/v10/oauth2/token/revoke", FORM, format!("client_id={BUILT_IN_APP}&token={token}").as_bytes(), 1 << 16);
    Ok(Some(banner(&profile.map_err(fail)?).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce() {
        // The example of RFC 7636, appendix B.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!((base64url(b"a"), base64url(b"ab"), base64url(b"abc")), ("YQ".into(), "YWI".into(), "YWJj".into()));
    }
    #[test]
    fn profiles() {
        assert_eq!(banner(br#"{"id":"12","banner":"a_0f"}"#).as_deref(), Some("https://cdn.discordapp.com/banners/12/a_0f.png?size=480"));
        assert_eq!(banner(br#"{"id":"12","banner":null,"accent_color":255}"#).as_deref(), Some("#0000ff"));
        assert_eq!(banner(br#"{"id":"12","banner":"../x"}"#), None);
        assert_eq!(banner(b"<html>"), None);
    }
    #[test]
    fn browser_round_trip() {
        let (url, l) = begin().expect("listening");
        assert!(url.contains(&l.state) && l.verifier.len() == 43 && REDIRECT.contains("47823"));
        let ask = |path: String| std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
            write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
            let mut t = String::new();
            let _ = s.read_to_string(&mut t);
            t
        });
        let state = l.state.clone();
        let t = std::thread::spawn(move || {
            assert!(ask("/favicon.ico".into()).join().unwrap().contains("404"));
            assert!(ask("/callback?code=evil&state=wrong".into()).join().unwrap().contains("404"));
            assert!(ask(format!("/callback?code=good1&state={state}")).join().unwrap().contains("200 OK"));
        });
        assert_eq!(wait(&l).as_deref(), Some("good1"));
        t.join().unwrap();
    }
}
