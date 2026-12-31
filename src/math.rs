//! Recursive-descent quick-math evaluator for the launcher search bar.

#[derive(Debug, Clone, PartialEq)]
pub struct MathResult {
    pub expression: String,
    pub formatted: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorResult {
    pub input: String,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub rgba: [f32; 4],
}

/// Attempts to parse `#RGB`, `#RRGGBB`, `#RRGGBBAA`, or `rgb(r, g, b)` into Hex/RGB/HSL.
pub fn try_parse_color(input: &str) -> Option<ColorResult> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }

    let (r, g, b, a) = if let Some(hex) = t.strip_prefix('#') {
        match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
                let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
                let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
                (r, g, b, 255u8)
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                (r, g, b, 255u8)
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                (r, g, b, a)
            }
            _ => return None,
        }
    } else if let Some(inner) = t
        .strip_prefix("rgb(")
        .or_else(|| t.strip_prefix("RGB("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(|s| s.trim()).collect();
        if parts.len() != 3 {
            return None;
        }
        let r = parts[0].parse::<u8>().ok()?;
        let g = parts[1].parse::<u8>().ok()?;
        let b = parts[2].parse::<u8>().ok()?;
        (r, g, b, 255u8)
    } else {
        return None;
    };

    let hex_str = if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    };
    let rgb_str = format!("rgb({r}, {g}, {b})");
    let (h, s, l) = rgb_to_hsl(r, g, b);
    let hsl_str = format!("hsl({h:.0}, {s:.0}%, {l:.0}%)");

    Some(ColorResult {
        input: t.to_string(),
        hex: hex_str,
        rgb: rgb_str,
        hsl: hsl_str,
        rgba: [
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        ],
    })
}

pub fn parse_color_hex(input: &str) -> Option<String> {
    try_parse_color(input).map(|c| c.hex)
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let l = (max + min) / 2.0;

    if delta < 1e-6 {
        return (0.0, 0.0, l * 100.0);
    }

    let s = if l > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };

    let h = if (max - rf).abs() < 1e-6 {
        ((gf - bf) / delta + if gf < bf { 6.0 } else { 0.0 }) * 60.0
    } else if (max - gf).abs() < 1e-6 {
        ((bf - rf) / delta + 2.0) * 60.0
    } else {
        ((rf - gf) / delta + 4.0) * 60.0
    };

    (h, s * 100.0, l * 100.0)
}

/// Attempts to evaluate a user search query as a mathematical expression,
/// natural-language percentage (`20% off 150`, `15% of 80`), or unit/base conversion
/// (`100 km to mi`, `72 f to c`, `255 to hex`).
pub fn try_eval(input: &str) -> Option<MathResult> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (forced, expr_str) = if let Some(rest) = trimmed.strip_prefix('=') {
        (true, rest.trim())
    } else {
        (false, trimmed)
    };

    if expr_str.is_empty() {
        return None;
    }

    if let Some(nl) = try_natural_percent(expr_str) {
        return Some(nl);
    }
    if let Some(conv) = try_unit_conversion(expr_str) {
        return Some(conv);
    }

    let tokens = tokenize(expr_str)?;
    if tokens.is_empty() {
        return None;
    }

    if !forced && !has_operator_or_func(&tokens) {
        return None;
    }

    let mut parser = Parser::new(&tokens);
    let value = parser.parse_expr()?;
    if !parser.is_at_end() || !value.is_finite() {
        return None;
    }

    let formatted = format_number(value);
    Some(MathResult {
        expression: expr_str.to_string(),
        formatted,
        value,
    })
}

fn parse_num_token(s: &str) -> Option<f64> {
    let clean: String = s.trim().chars().filter(|&c| c != '_' && c != ',').collect();
    if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).ok().map(|n| n as f64);
    }
    clean.parse::<f64>().ok()
}

/// Supports:
/// - `20% off 150` -> `120`
/// - `15% of 80` -> `12`
/// - `10% on 100` -> `110`
/// - `add 20% to 50` -> `60`
fn try_natural_percent(expr: &str) -> Option<MathResult> {
    let lower = expr.to_ascii_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    if words.len() == 3 {
        if let Some(pct) = words[0].strip_suffix('%').and_then(parse_num_token) {
            let base = parse_num_token(words[2])?;
            let val = match words[1] {
                "off" => base * (1.0 - pct / 100.0),
                "of" => base * (pct / 100.0),
                "on" | "plus" => base * (1.0 + pct / 100.0),
                _ => return None,
            };
            if val.is_finite() {
                return Some(MathResult {
                    expression: expr.to_string(),
                    formatted: format_number(val),
                    value: val,
                });
            }
        }
    } else if words.len() == 4 && words[0] == "add" && words[2] == "to" {
        if let Some(pct) = words[1].strip_suffix('%').and_then(parse_num_token) {
            let base = parse_num_token(words[3])?;
            let val = base * (1.0 + pct / 100.0);
            if val.is_finite() {
                return Some(MathResult {
                    expression: expr.to_string(),
                    formatted: format_number(val),
                    value: val,
                });
            }
        }
    }
    None
}

/// Supports: `<value> <from> to|in <to>` (length, weight, temp, speed, data, hex/dec/bin).
fn try_unit_conversion(expr: &str) -> Option<MathResult> {
    let lower = expr.to_ascii_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();

    // Allow either `"100 km to mi"` (4 words) or `"100km to mi"` (3 words)
    let (val, from, to) = if words.len() == 4 && (words[2] == "to" || words[2] == "in") {
        (parse_num_token(words[0])?, words[1], words[3])
    } else if words.len() == 3 && (words[1] == "to" || words[1] == "in") {
        let first = words[0];
        if first.starts_with("0x") || first.starts_with("0X") {
            (parse_num_token(first)?, "dec", words[2])
        } else {
            let split = first.find(|c: char| c.is_ascii_alphabetic())?;
            (parse_num_token(&first[..split])?, &first[split..], words[2])
        }
    } else {
        return None;
    };

    // Base conversions
    if matches!(to, "hex" | "0x") && from == "dec" || (words.len() == 3 && words[2] == "hex") {
        let n = val.round() as i64;
        return Some(MathResult {
            expression: expr.to_string(),
            formatted: format!("0x{n:X}"),
            value: val,
        });
    }
    if to == "dec" && (from == "hex" || words[0].starts_with("0x")) {
        return Some(MathResult {
            expression: expr.to_string(),
            formatted: format_number(val),
            value: val,
        });
    }
    if to == "bin" {
        let n = val.round() as u64;
        return Some(MathResult {
            expression: expr.to_string(),
            formatted: format!("0b{n:b}"),
            value: val,
        });
    }

    // Temperature
    let (converted, suffix) = match (from, to) {
        ("c" | "celsius", "f" | "fahrenheit") => (val * 9.0 / 5.0 + 32.0, "°F"),
        ("f" | "fahrenheit", "c" | "celsius") => ((val - 32.0) * 5.0 / 9.0, "°C"),
        ("c" | "celsius", "k" | "kelvin") => (val + 273.15, "K"),
        ("k" | "kelvin", "c" | "celsius") => (val - 273.15, "°C"),
        // Length
        ("km", "mi" | "miles") => (val * 0.621371, "mi"),
        ("mi" | "miles", "km") => (val * 1.60934, "km"),
        ("m", "ft" | "feet") => (val * 3.28084, "ft"),
        ("ft" | "feet", "m") => (val * 0.3048, "m"),
        ("cm", "in" | "inch" | "inches") => (val / 2.54, "in"),
        ("in" | "inch" | "inches", "cm") => (val * 2.54, "cm"),
        // Weight
        ("kg", "lb" | "lbs") => (val * 2.20462, "lb"),
        ("lb" | "lbs", "kg") => (val * 0.453592, "kg"),
        ("g", "oz") => (val * 0.035274, "oz"),
        ("oz", "g") => (val * 28.3495, "g"),
        // Speed
        ("mph", "kmh" | "kph") => (val * 1.60934, "km/h"),
        ("kmh" | "kph", "mph") => (val * 0.621371, "mph"),
        // Data
        ("kb", "mb") => (val / 1024.0, "MB"),
        ("mb", "gb") => (val / 1024.0, "GB"),
        ("gb", "tb") => (val / 1024.0, "TB"),
        ("gb", "mb") => (val * 1024.0, "MB"),
        ("tb", "gb") => (val * 1024.0, "GB"),
        ("mb", "kb") => (val * 1024.0, "KB"),
        _ => return None,
    };

    if !converted.is_finite() {
        return None;
    }

    Some(MathResult {
        expression: expr.to_string(),
        formatted: format!("{} {suffix}", format_number(converted)),
        value: converted,
    })
}

fn format_number(val: f64) -> String {
    // Normalize -0.0
    let val = if val.abs() < 1e-12 { 0.0 } else { val };

    // Exact integer check up to 1e15
    if val.abs() < 1e15 && (val - val.round()).abs() < 1e-10 {
        return format!("{}", val.round() as i64);
    }

    // Format up to 8 decimal places and strip trailing zeros
    let s = format!("{:.8}", val);
    if s.contains('.') {
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    } else {
        s
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn has_operator_or_func(tokens: &[Token]) -> bool {
    // If there's only a single number (or unary +/- number), skip unless forced with `=`
    let mut has_op = false;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok {
            Token::Plus | Token::Minus => {
                if idx > 0 {
                    has_op = true;
                }
            }
            Token::Star | Token::Slash | Token::Percent | Token::Caret | Token::LParen => {
                has_op = true;
            }
            Token::Ident(_) if tokens.len() > 1 => {
                has_op = true;
            }
            _ => {}
        }
    }
    has_op
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_whitespace() {
            i += 1;
            continue;
        }

        match ch {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '0' if i + 1 < bytes.len()
                && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') =>
            {
                i += 2;
                let start = i;
                while i < bytes.len()
                    && ((bytes[i] as char).is_ascii_hexdigit() || bytes[i] == b'_')
                {
                    i += 1;
                }
                let hex_str: String = input[start..i].chars().filter(|&c| c != '_').collect();
                if hex_str.is_empty() {
                    return None;
                }
                let num = u64::from_str_radix(&hex_str, 16).ok()? as f64;
                tokens.push(Token::Number(num));
            }
            '0'..='9' | '.' => {
                let start = i;
                let mut seen_dot = ch == '.';
                i += 1;
                while i < bytes.len() {
                    let c = bytes[i] as char;
                    if c.is_ascii_digit() || c == '_' || c == ',' {
                        i += 1;
                    } else if c == '.' && !seen_dot {
                        seen_dot = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                // Optional scientific notation: e.g. 1e5, 2.5e-3
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let save = i;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    let exp_start = i;
                    while i < bytes.len() && (bytes[i] as char).is_ascii_digit() {
                        i += 1;
                    }
                    if i == exp_start {
                        i = save; // backtrack if not an exponent (e.g. `2e` -> `2` then `e` ident)
                    }
                }
                let num_str: String = input[start..i]
                    .chars()
                    .filter(|&c| c != '_' && c != ',')
                    .collect();
                let num: f64 = num_str.parse().ok()?;
                tokens.push(Token::Number(num));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                i += 1;
                while i < bytes.len()
                    && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'_')
                {
                    i += 1;
                }
                tokens.push(Token::Ident(input[start..i].to_ascii_lowercase()));
            }
            _ => return None,
        }
    }

    Some(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn is_at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        self.parse_add_sub()
    }

    fn parse_add_sub(&mut self) -> Option<f64> {
        let mut lhs = self.parse_mul_div()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_mul_div()?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_mul_div()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_mul_div(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_unary()?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.next();
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Some(-self.parse_unary()?)
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            // Right-associative exponentiation
            let exp = self.parse_unary()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.next()?.clone() {
            Token::Number(n) => Some(n),
            Token::LParen => {
                let val = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return None;
                }
                Some(val)
            }
            Token::Ident(name) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next(); // consume '('
                    let arg = self.parse_expr()?;
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return None;
                    }
                    eval_func(&name, arg)
                } else {
                    match name.as_str() {
                        "pi" => Some(std::f64::consts::PI),
                        "e" => Some(std::f64::consts::E),
                        _ => None,
                    }
                }
            }
            _ => None,
        }
    }
}

fn eval_func(name: &str, arg: f64) -> Option<f64> {
    match name {
        "sqrt" => Some(arg.sqrt()),
        "abs" => Some(arg.abs()),
        "round" => Some(arg.round()),
        "floor" => Some(arg.floor()),
        "ceil" => Some(arg.ceil()),
        "sin" => Some(arg.sin()),
        "cos" => Some(arg.cos()),
        "tan" => Some(arg.tan()),
        "ln" => Some(arg.ln()),
        "log" | "log10" => Some(arg.log10()),
        "log2" => Some(arg.log2()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_arithmetic_and_precedence() {
        assert_eq!(try_eval("24*12").unwrap().formatted, "288");
        assert_eq!(try_eval("2 + 3 * 4").unwrap().formatted, "14");
        assert_eq!(try_eval("(2 + 3) * 4").unwrap().formatted, "20");
        assert_eq!(try_eval("= 2 + 2").unwrap().formatted, "4");
        assert_eq!(try_eval("-5 + 12").unwrap().formatted, "7");
        assert_eq!(try_eval("2^3^2").unwrap().formatted, "512");
        assert_eq!(try_eval("10 % 3").unwrap().formatted, "1");
    }

    #[test]
    fn functions_constants_and_hex() {
        assert_eq!(try_eval("sqrt(144)").unwrap().formatted, "12");
        assert_eq!(try_eval("abs(-42.5)").unwrap().formatted, "42.5");
        assert_eq!(try_eval("0xff + 1").unwrap().formatted, "256");
        assert_eq!(try_eval("=0x10").unwrap().formatted, "16");
        assert_eq!(try_eval("=pi").unwrap().formatted, "3.14159265");
        assert_eq!(try_eval("round(3.6)").unwrap().formatted, "4");
        assert_eq!(try_eval("1_000 * 2").unwrap().formatted, "2000");
    }

    #[test]
    fn ignores_non_math_and_bare_numbers() {
        assert!(try_eval("2026").is_none());
        assert!(try_eval("7zip").is_none());
        assert!(try_eval("firefox").is_none());
        assert!(try_eval("1 / 0").is_none());
        assert!(try_eval("=").is_none());
        assert!(try_eval("").is_none());
    }
}
