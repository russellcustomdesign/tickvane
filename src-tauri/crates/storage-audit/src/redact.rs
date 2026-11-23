//! Redaction of secrets before anything is written to logs, audit or exports (master §8.3).
//! Deliberately conservative: it redacts values of secret-named fields, JWTs, bearer tokens and PEM blocks.
//! Plain 64-hex strings are NOT redacted (transaction hashes must stay readable); private keys are
//! caught by their field names instead.

pub const MASK: &str = "[REDACTED]";

const SECRET_NAMES: [&str; 12] = [
    "secret", "api_key", "apikey", "api-key", "private_key", "privatekey", "passphrase", "password",
    "token", "seed", "mnemonic", "authorization",
];

fn is_secret_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    SECRET_NAMES.iter().any(|s| n.contains(s))
}

fn is_b64url(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'-' || c == b'_' }

/// Replace JWT-shaped tokens: eyJ<b64url>.<b64url>.<b64url>
fn redact_jwt(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"eyJ") && (i == 0 || !is_b64url(b[i - 1])) {
            let mut j = i;
            let mut dots = 0;
            while j < b.len() && (is_b64url(b[j]) || (b[j] == b'.' && dots < 2)) {
                if b[j] == b'.' { dots += 1; }
                j += 1;
            }
            if dots == 2 && j - i > 20 {
                out.push_str(MASK);
                i = j;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_pem(s: &str) -> String {
    let mut out = s.to_string();
    while let Some(start) = out.find("-----BEGIN ") {
        let Some(end_marker) = out[start..].find("-----END ") else { break };
        let after = start + end_marker;
        let Some(close) = out[after + 9..].find("-----") else { break };
        let end = after + 9 + close + 5;
        out.replace_range(start..end, MASK);
    }
    out
}

fn redact_bearer(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find("Bearer ") {
        out.push_str(&rest[..p + 7]);
        let tail = &rest[p + 7..];
        let end = tail.find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ',').unwrap_or(tail.len());
        if end > 0 { out.push_str(MASK); }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `"name": "value"` (JSON) and `name=value` / `name: value` (logs) where name looks secret.
fn redact_fields(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        // try to read a field name ending here: quoted or bare identifier
        let (name_end, name) = if b[i] == b'"' {
            match s[i + 1..].find('"') {
                Some(e) => (i + 1 + e + 1, &s[i + 1..i + 1 + e]),
                None => (i + 1, ""),
            }
        } else if b[i].is_ascii_alphabetic() && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'-')) {
            let mut j = i;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'-') { j += 1; }
            (j, &s[i..j])
        } else {
            (i, "")
        };
        if !name.is_empty() && is_secret_name(name) {
            let mut j = name_end;
            while j < b.len() && b[j] == b' ' { j += 1; }
            if j < b.len() && (b[j] == b':' || b[j] == b'=') {
                j += 1;
                while j < b.len() && b[j] == b' ' { j += 1; }
                out.push_str(&s[i..j]);
                if j < b.len() && b[j] == b'"' {
                    // quoted value, honour escapes
                    let mut k = j + 1;
                    while k < b.len() && b[k] != b'"' { if b[k] == b'\\' { k += 1; } k += 1; }
                    out.push('"');
                    out.push_str(MASK);
                    out.push('"');
                    i = (k + 1).min(b.len());
                } else {
                    // "Authorization: Bearer <token>" -> one mask for scheme + token
                    for scheme in ["Bearer ", "Basic "] {
                        if s[j..].starts_with(scheme) { j += scheme.len(); break; }
                    }
                    let mut k = j;
                    while k < b.len() && !(b[k].is_ascii_whitespace() || b[k] == b',' || b[k] == b'&' || b[k] == b'}' || b[k] == b';') { k += 1; }
                    if k > j { out.push_str(MASK); }
                    i = k;
                }
                continue;
            }
        }
        if name_end > i && !name.is_empty() {
            out.push_str(&s[i..name_end]);
            i = name_end;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Redact everything this block knows to be secret-shaped.
pub fn redact(s: &str) -> String {
    redact_bearer(&redact_fields(&redact_jwt(&redact_pem(s))))
}
