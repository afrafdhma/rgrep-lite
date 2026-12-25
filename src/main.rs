use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct MatchResult {
    pub path: PathBuf,
    pub line_no: usize,
    pub line: String,
}

#[derive(Debug, Clone)]
enum Atom {
    Literal(char),
    Any,
    Digit,
    Word,
    Space,
    Class { negated: bool, chars: Vec<(char, char)> },
}

#[derive(Debug, Clone)]
struct Token {
    atom: Atom,
    quant: char, // ' ', '?', '*', '+'
}

#[derive(Debug, Clone)]
pub struct MiniRegex {
    anchor_start: bool,
    anchor_end: bool,
    tokens: Vec<Token>,
    case_insensitive: bool,
}

impl MiniRegex {
    pub fn compile(pattern: &str, case_insensitive: bool) -> Result<Self, String> {
        let mut chars: Vec<char> = pattern.chars().collect();
        let mut anchor_start = false;
        let mut anchor_end = false;
        if chars.first() == Some(&'^') {
            anchor_start = true;
            chars.remove(0);
        }
        if chars.last() == Some(&'$') && !ends_with_unescaped_backslash(&chars[..chars.len() - 1]) {
            anchor_end = true;
            chars.pop();
        }

        let mut tokens = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let atom = match chars[i] {
                '.' => {
                    i += 1;
                    Atom::Any
                }
                '\\' => {
                    i += 1;
                    if i >= chars.len() {
                        return Err("escape '\\' di akhir pola".to_string());
                    }
                    let c = chars[i];
                    i += 1;
                    match c {
                        'd' => Atom::Digit,
                        'w' => Atom::Word,
                        's' => Atom::Space,
                        other => Atom::Literal(norm(other, case_insensitive)),
                    }
                }
                '[' => {
                    i += 1;
                    let mut negated = false;
                    if i < chars.len() && chars[i] == '^' {
                        negated = true;
                        i += 1;
                    }
                    let mut ranges = Vec::new();
                    let mut closed = false;
                    while i < chars.len() {
                        if chars[i] == ']' {
                            closed = true;
                            i += 1;
                            break;
                        }
                        let start = norm(chars[i], case_insensitive);
                        if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] != ']' {
                            let end = norm(chars[i + 2], case_insensitive);
                            ranges.push((start, end));
                            i += 3;
                        } else {
                            ranges.push((start, start));
                            i += 1;
                        }
                    }
                    if !closed {
                        return Err("kurung siku '[' tidak ditutup".to_string());
                    }
                    Atom::Class { negated, chars: ranges }
                }
                c => {
                    i += 1;
                    Atom::Literal(norm(c, case_insensitive))
                }
            };

            let quant = if i < chars.len() && matches!(chars[i], '?' | '*' | '+') {
                let q = chars[i];
                i += 1;
                q
            } else {
                ' '
            };
            tokens.push(Token { atom, quant });
        }

        Ok(Self {
            anchor_start,
            anchor_end,
            tokens,
            case_insensitive,
        })
    }

    pub fn is_match(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().map(|c| norm(c, self.case_insensitive)).collect();
        if self.anchor_start {
            return self.match_from(&chars, 0, 0);
        }
        for start in 0..=chars.len() {
            if self.match_from(&chars, start, 0) {
                return true;
            }
        }
        false
    }

    fn match_from(&self, text: &[char], ti: usize, pi: usize) -> bool {
        if pi == self.tokens.len() {
            return !self.anchor_end || ti == text.len();
        }
        let tok = &self.tokens[pi];
        match tok.quant {
            '?' => {
                if ti < text.len() && atom_matches(&tok.atom, text[ti]) {
                    if self.match_from(text, ti + 1, pi + 1) {
                        return true;
                    }
                }
                self.match_from(text, ti, pi + 1)
            }
            '*' => {
                if self.match_from(text, ti, pi + 1) {
                    return true;
                }
                let mut cur = ti;
                while cur < text.len() && atom_matches(&tok.atom, text[cur]) {
                    cur += 1;
                    if self.match_from(text, cur, pi + 1) {
                        return true;
                    }
                }
                false
            }
            '+' => {
                let mut cur = ti;
                while cur < text.len() && atom_matches(&tok.atom, text[cur]) {
                    cur += 1;
                    if self.match_from(text, cur, pi + 1) {
                        return true;
                    }
                }
                false
            }
            _ => {
                ti < text.len()
                    && atom_matches(&tok.atom, text[ti])
                    && self.match_from(text, ti + 1, pi + 1)
            }
        }
    }
}

fn ends_with_unescaped_backslash(slice: &[char]) -> bool {
    let mut count = 0;
    for &c in slice.iter().rev() {
        if c == '\\' {
            count += 1;
        } else {
            break;
        }
    }
    count % 2 == 1
}

fn norm(c: char, ci: bool) -> char {
    if ci {
        c.to_ascii_lowercase()
    } else {
        c
    }
}

fn atom_matches(atom: &Atom, c: char) -> bool {
    match atom {
        Atom::Literal(lit) => *lit == c,
        Atom::Any => c != '\n',
        Atom::Digit => c.is_ascii_digit(),
        Atom::Word => c.is_ascii_alphanumeric() || c == '_',
        Atom::Space => c.is_whitespace(),
        Atom::Class { negated, chars } => {
            let hit = chars.iter().any(|(a, b)| c >= *a && c <= *b);
            if *negated { !hit } else { hit }
        }
    }
}

/// Deteksi sederhana file biner: mengandung byte NUL pada 8KB pertama atau gagal decode UTF-8.
pub fn is_binary(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(8192)];
    sample.contains(&0)
}

pub fn search_file(path: &Path, re: &MiniRegex, out: &mut Vec<MatchResult>) -> io::Result<()> {
    let bytes = fs::read(path)?;
    if is_binary(&bytes) {
        return Ok(());
    }
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(_) => return Ok(()),
    };
    for (idx, line) in text.lines().enumerate() {
        if re.is_match(line) {
            out.push(MatchResult {
                path: path.to_path_buf(),
                line_no: idx + 1,
                line: line.to_string(),
            });
        }
    }
    Ok(())
}

pub fn search_path(root: &Path, re: &MiniRegex, out: &mut Vec<MatchResult>) -> io::Result<()> {
    if root.is_file() {
        return search_file(root, re, out);
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(root)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            search_path(&path, re, out)?;
        } else if path.is_file() {
            let _ = search_file(&path, re, out);
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut ci = false;
    let mut positional = Vec::new();
    for a in args {
        match a.as_str() {
            "-i" | "--ignore-case" => ci = true,
            "-h" | "--help" => {
                println!("Penggunaan: rgrep-lite [-i] <pola_regex> [file_atau_folder]");
                return;
            }
            _ => positional.push(a),
        }
    }
    if positional.is_empty() {
        eprintln!("Error: pola regex wajib diisi.");
        std::process::exit(1);
    }
    let re = MiniRegex::compile(&positional[0], ci).unwrap_or_else(|e| {
        eprintln!("Regex tidak valid: {}", e);
        std::process::exit(1);
    });
    let target = positional
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let mut results = Vec::new();
    if let Err(e) = search_path(&target, &re, &mut results) {
        eprintln!("Gagal mencari: {}", e);
        std::process::exit(1);
    }
    for m in results {
        println!("{}:{}:{}", m.path.display(), m.line_no, m.line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("rgrep_lite_{}_{}", label, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn regex_features_work() {
        let re = MiniRegex::compile(r"^err\d+:\s+[a-z]+$", true).unwrap();
        assert!(re.is_match("ERR404: notfound"));
        assert!(!re.is_match("info: ok"));
        assert!(MiniRegex::compile(r"fo+bar?", false).unwrap().is_match("foooba"));
    }

    #[test]
    fn recursive_search_and_skip_binary() {
        let dir = make_temp_dir("rec");
        let sub = dir.join("nested");
        fs::create_dir_all(&sub).unwrap();
        fs::write(dir.join("a.txt"), "baris satu\nTODO: perbaiki\n").unwrap();
        fs::write(sub.join("b.txt"), "halo\ndunia\nTODO: uji\n").unwrap();
        fs::write(dir.join("bin.dat"), b"TODO\x00binary\x00data").unwrap();

        let re = MiniRegex::compile(r"TODO:\s+\w+", false).unwrap();
        let mut results = Vec::new();
        search_path(&dir, &re, &mut results).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].line_no, 2);
        assert_eq!(results[1].line_no, 3);

        let _ = fs::remove_dir_all(&dir);
    }
}
