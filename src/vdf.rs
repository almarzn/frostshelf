//! Binary KeyValues (shortcuts.vdf) + text VDF (loginusers.vdf).
use crate::model::{Shortcut, Value};
use anyhow::{anyhow, bail, Result};

const T_MAP: u8 = 0x00;
const T_STR: u8 = 0x01;
const T_INT: u8 = 0x02;
const T_FLOAT: u8 = 0x03;
const T_U64: u8 = 0x07;
const T_END: u8 = 0x08;

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn eof(&self) -> bool {
        self.pos >= self.b.len()
    }
    fn byte(&mut self) -> Result<u8> {
        let v = *self.b.get(self.pos).ok_or_else(|| anyhow!("unexpected end of VDF data at {}", self.pos))?;
        self.pos += 1;
        Ok(v)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.pos + n > self.b.len() {
            bail!("unexpected end of VDF data at {} (need {} bytes)", self.pos, n);
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn cstr(&mut self) -> Result<String> {
        let rest = &self.b[self.pos.min(self.b.len())..];
        let end = rest
            .iter()
            .position(|&c| c == 0)
            .ok_or_else(|| anyhow!("unterminated string in VDF at {}", self.pos))?;
        let s = String::from_utf8_lossy(&rest[..end]).into_owned();
        self.pos += end + 1;
        Ok(s)
    }
    /// Read map entries until 0x08 or EOF (EOF tolerated).
    fn map(&mut self) -> Result<Vec<(String, Value)>> {
        let mut out = Vec::new();
        while !self.eof() {
            let t = self.byte()?;
            if t == T_END {
                return Ok(out);
            }
            let key = self.cstr()?;
            let v = match t {
                T_MAP => Value::Map(self.map()?),
                T_STR => Value::Str(self.cstr()?),
                T_INT => Value::Int(i32::from_le_bytes(self.take(4)?.try_into().unwrap())),
                T_FLOAT => Value::Float(f32::from_le_bytes(self.take(4)?.try_into().unwrap())),
                T_U64 => Value::U64(u64::from_le_bytes(self.take(8)?.try_into().unwrap())),
                other => bail!("unknown VDF type byte 0x{:02x} at {}", other, self.pos - 1),
            };
            out.push((key, v));
        }
        Ok(out)
    }
}

/// Parse a whole binary VDF file into its root map.
pub fn parse_binary(bytes: &[u8]) -> Result<Vec<(String, Value)>> {
    let mut r = Reader { b: bytes, pos: 0 };
    r.map()
}

fn write_map(out: &mut Vec<u8>, m: &[(String, Value)]) {
    for (k, v) in m {
        let t = match v {
            Value::Map(_) => T_MAP,
            Value::Str(_) => T_STR,
            Value::Int(_) => T_INT,
            Value::Float(_) => T_FLOAT,
            Value::U64(_) => T_U64,
        };
        out.push(t);
        out.extend_from_slice(k.as_bytes());
        out.push(0);
        match v {
            Value::Map(c) => write_map(out, c),
            Value::Str(s) => {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
            }
            Value::Int(i) => out.extend_from_slice(&i.to_le_bytes()),
            Value::Float(f) => out.extend_from_slice(&f.to_le_bytes()),
            Value::U64(u) => out.extend_from_slice(&u.to_le_bytes()),
        }
    }
    out.push(T_END);
}

/// Serialize a root map (inverse of parse_binary, byte-exact round-trip).
pub fn write_binary(root: &[(String, Value)]) -> Vec<u8> {
    let mut out = Vec::new();
    write_map(&mut out, root);
    out
}

fn as_int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i as i64,
        Value::U64(u) => *u as i64,
        Value::Float(f) => *f as i64,
        Value::Str(s) => s.trim().parse().unwrap_or(0),
        Value::Map(_) => 0,
    }
}

fn as_str(v: &Value) -> String {
    match v {
        Value::Str(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::U64(u) => u.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Map(_) => String::new(),
    }
}

fn decode_one(entry: &[(String, Value)]) -> Shortcut {
    let mut s = Shortcut::default();
    let mut have_appid = false;
    for (k, v) in entry {
        match k.to_ascii_lowercase().as_str() {
            "appid" => {
                s.appid = as_int(v) as i32 as u32;
                have_appid = true;
            }
            "appname" => s.app_name = as_str(v),
            "exe" => s.exe = as_str(v),
            "startdir" => s.start_dir = as_str(v),
            "icon" => s.icon = as_str(v),
            "shortcutpath" => s.shortcut_path = as_str(v),
            "launchoptions" => s.launch_options = as_str(v),
            "ishidden" => s.is_hidden = as_int(v) != 0,
            "allowdesktopconfig" => s.allow_desktop_config = as_int(v) != 0,
            "allowoverlay" => s.allow_overlay = as_int(v) != 0,
            "openvr" => s.open_vr = as_int(v) != 0,
            "devkit" => s.devkit = as_int(v) != 0,
            "devkitgameid" => s.devkit_game_id = as_str(v),
            "devkitoverrideappid" => s.devkit_override_app_id = as_int(v) as i32,
            "lastplaytime" => s.last_play_time = as_int(v) as u32,
            "flatpakappid" => s.flatpak_app_id = as_str(v),
            "sortas" => s.sortas = as_str(v),
            "tags" => {
                if let Value::Map(m) = v {
                    s.tags = m.iter().map(|(_, t)| as_str(t)).collect();
                }
            }
            _ => s.extra.push((k.clone(), v.clone())),
        }
    }
    if !have_appid {
        s.appid = shortcut_appid(&s.exe, &s.app_name);
    }
    s
}

/// Decode shortcuts.vdf bytes into shortcuts (empty/missing root => empty vec).
pub fn decode_shortcuts(bytes: &[u8]) -> Result<Vec<Shortcut>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let root = parse_binary(bytes)?;
    let list = root
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("shortcuts"))
        .map(|(_, v)| v);
    let Some(Value::Map(entries)) = list else {
        return Ok(Vec::new());
    };
    Ok(entries
        .iter()
        .filter_map(|(_, v)| match v {
            Value::Map(m) => Some(decode_one(m)),
            _ => None,
        })
        .collect())
}

fn encode_one(s: &Shortcut) -> Value {
    let b = |x: bool| Value::Int(x as i32);
    let st = |x: &str| Value::Str(x.to_string());
    let mut m: Vec<(String, Value)> = vec![
        ("appid".into(), Value::Int(s.appid as i32)),
        ("AppName".into(), st(&s.app_name)),
        ("Exe".into(), st(&s.exe)),
        ("StartDir".into(), st(&s.start_dir)),
        ("icon".into(), st(&s.icon)),
        ("ShortcutPath".into(), st(&s.shortcut_path)),
        ("LaunchOptions".into(), st(&s.launch_options)),
        ("IsHidden".into(), b(s.is_hidden)),
        ("AllowDesktopConfig".into(), b(s.allow_desktop_config)),
        ("AllowOverlay".into(), b(s.allow_overlay)),
        ("OpenVR".into(), b(s.open_vr)),
        ("Devkit".into(), b(s.devkit)),
        ("DevkitGameID".into(), st(&s.devkit_game_id)),
        ("DevkitOverrideAppID".into(), Value::Int(s.devkit_override_app_id)),
        ("LastPlayTime".into(), Value::Int(s.last_play_time as i32)),
        ("FlatpakAppID".into(), st(&s.flatpak_app_id)),
        ("sortas".into(), st(&s.sortas)),
    ];
    m.extend(s.extra.iter().cloned());
    let tags = s
        .tags
        .iter()
        .enumerate()
        .map(|(i, t)| (i.to_string(), Value::Str(t.clone())))
        .collect();
    m.push(("tags".into(), Value::Map(tags)));
    Value::Map(m)
}

/// Encode shortcuts into shortcuts.vdf bytes ("shortcuts" -> "0","1",...).
pub fn encode_shortcuts(list: &[Shortcut]) -> Vec<u8> {
    let entries = list
        .iter()
        .enumerate()
        .map(|(i, s)| (i.to_string(), encode_one(s)))
        .collect();
    write_binary(&[("shortcuts".to_string(), Value::Map(entries))])
}

// ---------------------------------------------------------------- text VDF

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokenize(src: &str) -> Result<Vec<Tok>> {
    let mut out = Vec::new();
    let mut it = src.chars().peekable();
    while let Some(&c) = it.peek() {
        match c {
            c if c.is_whitespace() => {
                it.next();
            }
            '{' => {
                it.next();
                out.push(Tok::Open);
            }
            '}' => {
                it.next();
                out.push(Tok::Close);
            }
            '/' => {
                it.next();
                if it.peek() == Some(&'/') {
                    for c in it.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                } else {
                    // A lone slash starts an unquoted token.
                    let mut s = String::from('/');
                    while let Some(&c) = it.peek() {
                        if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                            break;
                        }
                        s.push(c);
                        it.next();
                    }
                    out.push(Tok::Str(s));
                }
            }
            '"' => {
                it.next();
                let mut s = String::new();
                let mut closed = false;
                while let Some(c) = it.next() {
                    match c {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match it.next() {
                            Some('"') => s.push('"'),
                            Some('\\') => s.push('\\'),
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => {
                                s.push('\\');
                                s.push(o);
                            }
                            None => s.push('\\'),
                        },
                        o => s.push(o),
                    }
                }
                if !closed {
                    bail!("unterminated quoted string in text VDF");
                }
                out.push(Tok::Str(s));
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = it.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    s.push(c);
                    it.next();
                }
                out.push(Tok::Str(s));
            }
        }
    }
    Ok(out)
}

fn parse_block(toks: &[Tok], pos: &mut usize, top: bool) -> Result<Vec<(String, Value)>> {
    let mut out = Vec::new();
    loop {
        match toks.get(*pos) {
            None => {
                if top {
                    return Ok(out);
                }
                // Tolerate a missing closing brace at EOF.
                return Ok(out);
            }
            Some(Tok::Close) => {
                *pos += 1;
                if top {
                    continue; // stray brace at top level; ignore
                }
                return Ok(out);
            }
            Some(Tok::Open) => bail!("unexpected '{{' in text VDF (missing key)"),
            Some(Tok::Str(k)) => {
                let key = k.clone();
                *pos += 1;
                match toks.get(*pos) {
                    Some(Tok::Open) => {
                        *pos += 1;
                        let child = parse_block(toks, pos, false)?;
                        out.push((key, Value::Map(child)));
                    }
                    Some(Tok::Str(v)) => {
                        out.push((key, Value::Str(v.clone())));
                        *pos += 1;
                    }
                    Some(Tok::Close) | None => {
                        out.push((key, Value::Str(String::new())));
                    }
                }
            }
        }
    }
}

/// Minimal text-VDF parser (quoted keys/values, braces, // comments).
pub fn parse_text(src: &str) -> Result<Vec<(String, Value)>> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let toks = tokenize(src)?;
    let mut pos = 0;
    parse_block(&toks, &mut pos, true)
}

/// Steam's legacy shortcut id: crc32(quoted_exe + app_name) | 0x80000000.
pub fn shortcut_appid(quoted_exe: &str, app_name: &str) -> u32 {
    let mut h = crc32fast::Hasher::new();
    h.update(quoted_exe.as_bytes());
    h.update(app_name.as_bytes());
    h.finalize() | 0x8000_0000
}

/// Quote a path the way Steam stores Exe/StartDir ("..."), idempotent.
pub fn quote(s: &str) -> String {
    if s.is_empty() || (s.len() >= 2 && s.starts_with('"') && s.ends_with('"')) {
        s.to_string()
    } else {
        format!("\"{}\"", s)
    }
}

/// Strip surrounding quotes.
pub fn unquote(s: &str) -> String {
    let t = s.trim();
    let t = t.strip_prefix('"').unwrap_or(t);
    let t = t.strip_suffix('"').unwrap_or(t);
    t.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_bytes() -> Vec<u8> {
        let mut b = Vec::new();
        b.push(0x00);
        b.extend_from_slice(b"shortcuts\0");
        b.push(0x00);
        b.extend_from_slice(b"0\0");
        b.push(0x02);
        b.extend_from_slice(b"appid\0");
        b.extend_from_slice(&(-123456789i32).to_le_bytes());
        b.push(0x01);
        b.extend_from_slice(b"appname\0Game\0");
        b.push(0x01);
        b.extend_from_slice(b"exe\0\"C:\\g.exe\"\0");
        b.push(0x02);
        b.extend_from_slice(b"IsHidden\0");
        b.extend_from_slice(&1i32.to_le_bytes());
        b.push(0x03);
        b.extend_from_slice(b"weird\0");
        b.extend_from_slice(&1.5f32.to_le_bytes());
        b.push(0x07);
        b.extend_from_slice(b"big\0");
        b.extend_from_slice(&u64::MAX.to_le_bytes());
        b.push(0x00);
        b.extend_from_slice(b"tags\0");
        b.push(0x01);
        b.extend_from_slice(b"0\0fav\0");
        b.push(0x08); // end tags
        b.push(0x08); // end "0"
        b.push(0x08); // end shortcuts
        b.push(0x08); // end root
        b
    }

    #[test]
    fn binary_round_trip() {
        let b = sample_bytes();
        let root = parse_binary(&b).unwrap();
        assert_eq!(root.len(), 1);
        assert_eq!(write_binary(&root), b);
    }

    #[test]
    fn tolerates_missing_trailing_end() {
        let b = sample_bytes();
        let root = parse_binary(&b[..b.len() - 1]).unwrap();
        assert_eq!(write_binary(&root), b);
        assert!(parse_binary(&[]).unwrap().is_empty());
    }

    #[test]
    fn decode_sample_case_insensitive() {
        let list = decode_shortcuts(&sample_bytes()).unwrap();
        assert_eq!(list.len(), 1);
        let s = &list[0];
        assert_eq!(s.appid, (-123456789i32) as u32);
        assert_eq!(s.app_name, "Game");
        assert_eq!(s.exe, "\"C:\\g.exe\"");
        assert!(s.is_hidden);
        assert_eq!(s.tags, vec!["fav".to_string()]);
        assert_eq!(s.extra.len(), 2);
        assert!(decode_shortcuts(&[]).unwrap().is_empty());
    }

    #[test]
    fn missing_appid_is_computed() {
        let root = vec![(
            "shortcuts".to_string(),
            Value::Map(vec![(
                "0".into(),
                Value::Map(vec![
                    ("AppName".into(), Value::Str("X".into())),
                    ("Exe".into(), Value::Str("\"x.exe\"".into())),
                ]),
            )]),
        )];
        let s = &decode_shortcuts(&write_binary(&root)).unwrap()[0];
        assert_eq!(s.appid, shortcut_appid("\"x.exe\"", "X"));
    }

    #[test]
    fn encode_decode_equality() {
        let s = Shortcut {
            appid: 0x9234_5678,
            app_name: "My Game".into(),
            exe: "\"C:\\Games\\my game.exe\"".into(),
            start_dir: "\"C:\\Games\\\"".into(),
            icon: "C:\\icon.png".into(),
            launch_options: "-windowed".into(),
            allow_overlay: true,
            allow_desktop_config: true,
            devkit_override_app_id: -5,
            last_play_time: 1_700_000_000,
            tags: vec!["favorite".into(), "RPG".into()],
            extra: vec![
                ("CustomThing".into(), Value::Str("hi".into())),
                ("Num64".into(), Value::U64(42)),
            ],
            ..Default::default()
        };
        let t = Shortcut { appid: 1, app_name: "Other".into(), ..Default::default() };
        let bytes = encode_shortcuts(&[s.clone(), t.clone()]);
        let back = decode_shortcuts(&bytes).unwrap();
        assert_eq!(back, vec![s, t]);
        // re-encoding is stable
        assert_eq!(encode_shortcuts(&back), bytes);
        assert_eq!(write_binary(&parse_binary(&bytes).unwrap()), bytes);
    }

    #[test]
    fn appid_high_bit() {
        let id = shortcut_appid("\"C:\\a.exe\"", "A");
        assert!(id & 0x8000_0000 != 0);
        assert_eq!(id, shortcut_appid("\"C:\\a.exe\"", "A"));
        assert_ne!(id, shortcut_appid("\"C:\\a.exe\"", "B"));
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("C:\\a b"), "\"C:\\a b\"");
        assert_eq!(quote("\"C:\\a\""), "\"C:\\a\"");
        assert_eq!(quote(&quote("x")), "\"x\"");
        assert_eq!(quote(""), "");
        assert_eq!(unquote("\"C:\\a\""), "C:\\a");
        assert_eq!(unquote("plain"), "plain");
    }

    #[test]
    fn text_loginusers() {
        let src = r#"
"users"
{
	// a comment
	"76561197960287930"
	{
		"AccountName"		"gaben"
		"PersonaName"		"Gabe \"N\" \\ Co"
		"RememberPassword"		"1"
		"MostRecent"		"1"
		"Timestamp"		"1700000000"
	}
	"76561197960265729"
	{
		"PersonaName"	"Other"
		MostRecent	0
	}
}
"#;
        let root = parse_text(src).unwrap();
        let Value::Map(users) = &root[0].1 else { panic!() };
        assert_eq!(root[0].0, "users");
        assert_eq!(users.len(), 2);
        let Value::Map(u) = &users[0].1 else { panic!() };
        assert_eq!(users[0].0, "76561197960287930");
        assert!(u.contains(&("PersonaName".into(), Value::Str("Gabe \"N\" \\ Co".into()))));
        assert!(u.contains(&("MostRecent".into(), Value::Str("1".into()))));
        let Value::Map(u2) = &users[1].1 else { panic!() };
        assert!(u2.contains(&("MostRecent".into(), Value::Str("0".into()))));
    }
}

#[cfg(test)]
mod real_file_tests {
    /// Read-only: every real shortcuts.vdf on this machine must round-trip byte-exactly.
    #[test]
    fn real_shortcuts_round_trip() {
        let Some(root) = crate::steam::steam_root() else { return };
        for u in crate::steam::users(&root) {
            let p = crate::steam::shortcuts_path(&root, u.account_id);
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let tree = super::parse_binary(&bytes).expect("parse");
            assert_eq!(super::write_binary(&tree), bytes, "raw round-trip {}", p.display());
            let list = super::decode_shortcuts(&bytes).expect("decode");
            let again = super::decode_shortcuts(&super::encode_shortcuts(&list)).unwrap();
            assert_eq!(list, again);
            println!("user {}: {} shortcuts OK", u.account_id, list.len());
        }
    }
}
