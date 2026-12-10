use std::collections::HashMap;
use url::Url;

use super::{dns_domain_is, is_in_net, is_plain_host_name, sh_exp_match};

/// Evaluate `FindProxyForURL(url, host)` returning the raw PAC directive string.
pub fn eval_pac_directive(script: &str, url: &str, host: &str) -> Option<String> {
    let cleaned = strip_js_comments(script);
    let body = extract_find_proxy_body(&cleaned)?;
    let mut vars: HashMap<String, String> = HashMap::new();
    vars.insert("url".into(), url.to_string());
    vars.insert("host".into(), host.to_string());
    exec_block(body, url, host, &mut vars)
}

fn strip_js_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut in_quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = in_quote {
            out.push(c);
            if c == '\\' {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            } else if c == q {
                in_quote = None;
            }
        } else if c == '"' || c == '\'' {
            in_quote = Some(c);
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            chars.next();
            while let Some(&nc) = chars.peek() {
                if nc == '\n' {
                    break;
                }
                chars.next();
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(nc) = chars.next() {
                if nc == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn extract_find_proxy_body(src: &str) -> Option<&str> {
    let fn_pos = src.find("FindProxyForURL")?;
    let brace_open = src[fn_pos..].find('{')? + fn_pos;
    let brace_close = find_matching_delim(src, brace_open, b'{', b'}')?;
    Some(&src[brace_open + 1..brace_close])
}

fn exec_block(
    body: &str,
    url: &str,
    host: &str,
    vars: &mut HashMap<String, String>,
) -> Option<String> {
    let mut i = 0usize;
    let bytes = body.as_bytes();

    while i < bytes.len() {
        skip_ws(bytes, &mut i);
        if i >= bytes.len() {
            break;
        }
        let rest = &body[i..];

        if starts_with_keyword(rest, "var")
            || starts_with_keyword(rest, "let")
            || starts_with_keyword(rest, "const")
        {
            let semi = find_unquoted_semicolon(rest).unwrap_or(rest.len());
            let stmt = rest[..semi].trim();
            if let Some(after_kw) = stmt.split_once(char::is_whitespace).map(|(_, r)| r) {
                if let Some((name, rhs)) = after_kw.split_once('=') {
                    if let Some(val) = eval_string_expr(rhs.trim(), url, host, vars) {
                        vars.insert(name.trim().to_string(), val);
                    }
                }
            }
            i += semi + usize::from(semi < rest.len());
            continue;
        }

        if starts_with_keyword(rest, "if") {
            let mut cur = i + 2;
            skip_ws(bytes, &mut cur);
            if bytes.get(cur) != Some(&b'(') {
                break;
            }
            let cond_end = find_matching_delim(body, cur, b'(', b')')?;
            let cond_str = &body[cur + 1..cond_end];
            cur = cond_end + 1;
            let (then_block, after_then) = read_statement_or_block(body, cur)?;
            cur = after_then;
            skip_ws(bytes, &mut cur);

            let (else_block, after_else) = if starts_with_keyword(&body[cur..], "else") {
                let (eb, ae) = read_statement_or_block(body, cur + 4)?;
                (Some(eb), ae)
            } else {
                (None, cur)
            };

            if eval_bool_expr(cond_str, url, host, vars) {
                if let Some(ret) = exec_block(then_block, url, host, vars) {
                    return Some(ret);
                }
            } else if let Some(eb) = else_block {
                if let Some(ret) = exec_block(eb, url, host, vars) {
                    return Some(ret);
                }
            }
            i = after_else;
            continue;
        }

        if starts_with_keyword(rest, "return") {
            let semi = find_unquoted_semicolon(rest).unwrap_or(rest.len());
            let expr = rest[6..semi].trim();
            return eval_string_expr(expr, url, host, vars);
        }

        let step = find_unquoted_semicolon(rest)
            .map(|p| p + 1)
            .unwrap_or(rest.len());
        i += step.max(1);
    }
    None
}

fn read_statement_or_block(src: &str, mut start: usize) -> Option<(&str, usize)> {
    let bytes = src.as_bytes();
    skip_ws(bytes, &mut start);
    if bytes.get(start) == Some(&b'{') {
        let close = find_matching_delim(src, start, b'{', b'}')?;
        Some((&src[start + 1..close], close + 1))
    } else if starts_with_keyword(&src[start..], "if") {
        let cond_open = src[start..].find('(')? + start;
        let cond_close = find_matching_delim(src, cond_open, b'(', b')')?;
        let (_, mut end) = read_statement_or_block(src, cond_close + 1)?;
        skip_ws(bytes, &mut end);
        if starts_with_keyword(&src[end..], "else") {
            let (_, after_else) = read_statement_or_block(src, end + 4)?;
            end = after_else;
        }
        Some((&src[start..end], end))
    } else {
        let semi = find_unquoted_semicolon(&src[start..])
            .map(|p| start + p + 1)
            .unwrap_or(src.len());
        Some((&src[start..semi], semi))
    }
}

fn find_unquoted_semicolon(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut quote: Option<u8> = None;
    for i in 0..b.len() {
        if let Some(q) = quote {
            if b[i] == q && (i == 0 || b[i - 1] != b'\\') {
                quote = None;
            }
        } else if b[i] == b'"' || b[i] == b'\'' {
            quote = Some(b[i]);
        } else if b[i] == b';' {
            return Some(i);
        }
    }
    None
}

fn eval_bool_expr(expr: &str, url: &str, host: &str, vars: &HashMap<String, String>) -> bool {
    let e = strip_outer_parens(expr.trim());
    if let Some((lhs, rhs)) = split_top_level(e, "||") {
        return eval_bool_expr(lhs, url, host, vars) || eval_bool_expr(rhs, url, host, vars);
    }
    if let Some((lhs, rhs)) = split_top_level(e, "&&") {
        return eval_bool_expr(lhs, url, host, vars) && eval_bool_expr(rhs, url, host, vars);
    }
    if let Some(inner) = e.strip_prefix('!') {
        return !eval_bool_expr(inner, url, host, vars);
    }
    if let Some((lhs, rhs)) = split_top_level(e, "===").or_else(|| split_top_level(e, "==")) {
        return eval_string_expr(lhs.trim(), url, host, vars)
            == eval_string_expr(rhs.trim(), url, host, vars);
    }
    if let Some((lhs, rhs)) = split_top_level(e, "!==").or_else(|| split_top_level(e, "!=")) {
        return eval_string_expr(lhs.trim(), url, host, vars)
            != eval_string_expr(rhs.trim(), url, host, vars);
    }
    if let Some((lhs, rhs)) = split_top_level(e, ">=") {
        if let (Some(l), Some(r)) = (
            eval_int_expr(lhs, url, host, vars),
            eval_int_expr(rhs, url, host, vars),
        ) {
            return l >= r;
        }
    }
    if let Some((lhs, rhs)) = split_top_level(e, ">") {
        if let (Some(l), Some(r)) = (
            eval_int_expr(lhs, url, host, vars),
            eval_int_expr(rhs, url, host, vars),
        ) {
            return l > r;
        }
    }
    if e.eq_ignore_ascii_case("true") {
        return true;
    }
    if e.eq_ignore_ascii_case("false") {
        return false;
    }

    if let Some((fn_name, args_raw)) = parse_call(e) {
        let args = split_args(args_raw);
        let arg_str = |idx: usize| -> String {
            args.get(idx)
                .and_then(|a| eval_string_expr(a, url, host, vars))
                .unwrap_or_default()
        };
        return match fn_name {
            "shExpMatch" => sh_exp_match(&arg_str(0), &arg_str(1)),
            "dnsDomainIs" => dns_domain_is(&arg_str(0), &arg_str(1)),
            "localHostOrDomainIs" => {
                let h = arg_str(0).to_ascii_lowercase();
                let d = arg_str(1).to_ascii_lowercase();
                h == d || d.starts_with(&format!("{h}."))
            }
            "isPlainHostName" => is_plain_host_name(&arg_str(0)),
            "isInNet" => is_in_net(&arg_str(0), &arg_str(1), &arg_str(2)),
            "isResolvable" => !arg_str(0).is_empty(),
            _ => false,
        };
    }
    false
}

fn eval_int_expr(expr: &str, url: &str, host: &str, vars: &HashMap<String, String>) -> Option<i64> {
    let e = expr.trim();
    if let Ok(n) = e.parse::<i64>() {
        return Some(n);
    }
    if let Some((target, rest)) = e.split_once(".indexOf(") {
        if let Some(arg) = rest.strip_suffix(')') {
            let hay = eval_string_expr(target.trim(), url, host, vars)?;
            let needle = eval_string_expr(arg.trim(), url, host, vars)?;
            return Some(hay.find(&needle).map(|p| p as i64).unwrap_or(-1));
        }
    }
    None
}

fn eval_string_expr(
    expr: &str,
    url: &str,
    host: &str,
    vars: &HashMap<String, String>,
) -> Option<String> {
    let e = expr.trim();
    // Handle string concatenation (`"PROXY " + host + ":8080"`) before single-literal check.
    let concat_parts = split_unquoted_plus(e);
    if concat_parts.len() > 1 {
        let mut combined = String::new();
        for part in concat_parts {
            combined.push_str(&eval_string_expr(part, url, host, vars)?);
        }
        return Some(combined);
    }
    if e.len() >= 2
        && ((e.starts_with('"') && e.ends_with('"')) || (e.starts_with('\'') && e.ends_with('\'')))
    {
        return Some(e[1..e.len() - 1].to_string());
    }
    if e == "url" {
        return Some(url.to_string());
    }
    if e == "host" {
        return Some(host.to_string());
    }
    if e == "myIpAddress()" {
        return Some("127.0.0.1".to_string());
    }
    if let Some(v) = vars.get(e) {
        return Some(v.clone());
    }
    if let Ok(parsed) = Url::parse(e) {
        return Some(parsed.to_string());
    }
    None
}

fn split_unquoted_plus(expr: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, ch) in expr.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '+' {
            parts.push(expr[start..idx].trim());
            start = idx + 1;
        }
    }
    parts.push(expr[start..].trim());
    parts
}

fn parse_call(e: &str) -> Option<(&str, &str)> {
    let open = e.find('(')?;
    if !e.ends_with(')') {
        return None;
    }
    let name = e[..open].trim();
    if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Some((name, &e[open + 1..e.len() - 1]))
    } else {
        None
    }
}

fn split_args(raw: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut start = 0usize;
    let b = raw.as_bytes();
    for i in 0..b.len() {
        if let Some(q) = quote {
            if b[i] == q && (i == 0 || b[i - 1] != b'\\') {
                quote = None;
            }
        } else {
            match b[i] {
                b'"' | b'\'' => quote = Some(b[i]),
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => {
                    out.push(raw[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
    }
    if start <= raw.len() {
        let tail = raw[start..].trim();
        if !tail.is_empty() {
            out.push(tail);
        }
    }
    out
}

fn split_top_level<'a>(expr: &'a str, op: &str) -> Option<(&'a str, &'a str)> {
    let b = expr.as_bytes();
    let op_b = op.as_bytes();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i + op_b.len() <= b.len() {
        if let Some(q) = quote {
            if b[i] == q && (i == 0 || b[i - 1] != b'\\') {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b[i] {
            b'"' | b'\'' => quote = Some(b[i]),
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            _ if depth == 0 && &b[i..i + op_b.len()] == op_b => {
                return Some((&expr[..i], &expr[i + op_b.len()..]));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn strip_outer_parens(mut s: &str) -> &str {
    while s.starts_with('(') && s.ends_with(')') {
        if find_matching_delim(s, 0, b'(', b')') == Some(s.len() - 1) {
            s = s[1..s.len() - 1].trim();
        } else {
            break;
        }
    }
    s
}

fn find_matching_delim(src: &str, open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let b = src.as_bytes();
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    for i in open_idx..b.len() {
        if let Some(q) = quote {
            if b[i] == q && (i == 0 || b[i - 1] != b'\\') {
                quote = None;
            }
        } else if b[i] == b'"' || b[i] == b'\'' {
            quote = Some(b[i]);
        } else if b[i] == open {
            depth += 1;
        } else if b[i] == close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn starts_with_keyword(s: &str, kw: &str) -> bool {
    if !s.starts_with(kw) {
        return false;
    }
    s.as_bytes()
        .get(kw.len())
        .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_')
}

fn skip_ws(bytes: &[u8], idx: &mut usize) {
    while *idx < bytes.len() && bytes[*idx].is_ascii_whitespace() {
        *idx += 1;
    }
}
