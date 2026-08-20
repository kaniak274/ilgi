/// One changed file in a unified diff, with rows already aligned for
/// side-by-side rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// Path shown in the file list (new path, or old path for deletions).
    pub path: String,
    /// Set when the file was renamed (old path differs from `path`).
    pub old_path: Option<String>,
    pub added: usize,
    pub removed: usize,
    pub binary: bool,
    pub rows: Vec<DiffRow>,
}

impl FileDiff {
    pub fn display_name(&self) -> String {
        match &self.old_path {
            Some(old) if old != &self.path => format!("{old} → {}", self.path),
            _ => self.path.clone(),
        }
    }

    pub fn is_hunk_header(&self, row: usize) -> bool {
        matches!(self.rows.get(row), Some(DiffRow::HunkHeader { .. }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffRow {
    HunkHeader {
        text: String,
    },
    Context {
        old_no: u32,
        new_no: u32,
        text: String,
    },
    Delete {
        old_no: u32,
        text: String,
    },
    Insert {
        new_no: u32,
        text: String,
    },
}

impl DiffRow {
    pub fn old_text(&self) -> &str {
        match self {
            DiffRow::HunkHeader { text } => text,
            DiffRow::Context { text, .. } | DiffRow::Delete { text, .. } => text,
            DiffRow::Insert { .. } => "",
        }
    }

    pub fn new_text(&self) -> &str {
        match self {
            DiffRow::HunkHeader { text } => text,
            DiffRow::Context { text, .. } | DiffRow::Insert { text, .. } => text,
            DiffRow::Delete { .. } => "",
        }
    }

    pub fn old_line_no(&self) -> Option<u32> {
        match self {
            DiffRow::Context { old_no, .. } | DiffRow::Delete { old_no, .. } => Some(*old_no),
            _ => None,
        }
    }

    pub fn new_line_no(&self) -> Option<u32> {
        match self {
            DiffRow::Context { new_no, .. } | DiffRow::Insert { new_no, .. } => Some(*new_no),
            _ => None,
        }
    }
}

struct FileBuilder {
    path: String,
    old_path: Option<String>,
    new_path: Option<String>,
    binary: bool,
    rows: Vec<DiffRow>,
    in_hunk: bool,
    old_no: u32,
    new_no: u32,
    added: usize,
    removed: usize,
}

impl FileBuilder {
    fn from_git_line(rest: &str) -> Self {
        let (old, new) = parse_diff_git_paths(rest);
        Self {
            path: if new == "/dev/null" {
                old.clone()
            } else {
                new.clone()
            },
            old_path: (old != new && old != "/dev/null").then_some(old),
            new_path: (new != "/dev/null").then_some(new),
            binary: false,
            rows: Vec::new(),
            in_hunk: false,
            old_no: 1,
            new_no: 1,
            added: 0,
            removed: 0,
        }
    }

    fn finish(mut self) -> FileDiff {
        if let Some(new) = &self.new_path {
            self.path.clone_from(new);
        } else if let Some(old) = &self.old_path {
            self.path.clone_from(old);
        }
        let old_path = self.old_path.filter(|old| old != &self.path);
        FileDiff {
            path: self.path,
            old_path,
            added: self.added,
            removed: self.removed,
            binary: self.binary,
            rows: self.rows,
        }
    }
}

/// Parse a unified diff (`git diff --no-color`) into per-file side-by-side rows.
pub fn parse_unified_diff(input: &str) -> Vec<FileDiff> {
    let mut files = Vec::new();
    let mut current: Option<FileBuilder> = None;

    for line in input.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(file) = current.take() {
                files.push(file.finish());
            }
            current = Some(FileBuilder::from_git_line(rest));
            continue;
        }

        let Some(file) = current.as_mut() else {
            continue;
        };

        if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            file.binary = true;
            file.in_hunk = false;
            continue;
        }

        if let Some(path) = line.strip_prefix("--- ") {
            let path = strip_ab_prefix(path);
            if path == "/dev/null" {
                file.old_path = None;
            } else {
                file.old_path = Some(path);
            }
            continue;
        }

        if let Some(path) = line.strip_prefix("+++ ") {
            let path = strip_ab_prefix(path);
            if path == "/dev/null" {
                file.new_path = None;
            } else {
                file.new_path = Some(path);
            }
            continue;
        }

        if line.starts_with("@@") {
            let (old_no, new_no) = parse_hunk_header(line).unwrap_or((1, 1));
            file.old_no = old_no;
            file.new_no = new_no;
            file.in_hunk = true;
            file.rows.push(DiffRow::HunkHeader {
                text: line.to_string(),
            });
            continue;
        }

        if !file.in_hunk {
            continue;
        }

        if line.starts_with('\\') {
            continue;
        }

        match line.as_bytes().first() {
            Some(b'+') => {
                file.rows.push(DiffRow::Insert {
                    new_no: file.new_no,
                    text: line[1..].to_string(),
                });
                file.new_no = file.new_no.saturating_add(1);
                file.added += 1;
            }
            Some(b'-') => {
                file.rows.push(DiffRow::Delete {
                    old_no: file.old_no,
                    text: line[1..].to_string(),
                });
                file.old_no = file.old_no.saturating_add(1);
                file.removed += 1;
            }
            Some(b' ') | None => {
                let text = if line.is_empty() {
                    String::new()
                } else {
                    line[1..].to_string()
                };
                file.rows.push(DiffRow::Context {
                    old_no: file.old_no,
                    new_no: file.new_no,
                    text,
                });
                file.old_no = file.old_no.saturating_add(1);
                file.new_no = file.new_no.saturating_add(1);
            }
            _ => {}
        }
    }

    if let Some(file) = current {
        files.push(file.finish());
    }

    files
}

fn parse_diff_git_paths(rest: &str) -> (String, String) {
    let rest = rest.trim();
    if rest.starts_with('"') {
        let parts = split_quoted_paths(rest);
        if parts.len() >= 2 {
            return (strip_ab_prefix(&parts[0]), strip_ab_prefix(&parts[1]));
        }
    }
    if let Some(idx) = rest.find(" b/") {
        let old = strip_ab_prefix(&rest[..idx]);
        let new = strip_ab_prefix(&rest[idx + 1..]);
        return (old, new);
    }
    let path = strip_ab_prefix(rest);
    (path.clone(), path)
}

fn split_quoted_paths(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quote => {
                out.push(std::mem::take(&mut current));
                in_quote = false;
            }
            '"' => in_quote = true,
            '\\' if in_quote => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            _ if in_quote => current.push(c),
            _ => {}
        }
    }
    out
}

fn strip_ab_prefix(path: &str) -> String {
    let path = path.trim().trim_matches('"');
    let path = path.split('\t').next().unwrap_or(path);
    if path == "/dev/null" {
        return path.to_string();
    }
    if let Some(rest) = path.strip_prefix("a/") {
        return rest.to_string();
    }
    if let Some(rest) = path.strip_prefix("b/") {
        return rest.to_string();
    }
    path.to_string()
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32)> {
    let coords = line.strip_prefix("@@")?.split("@@").next()?.trim();
    let mut parts = coords.split_whitespace();
    let old = parse_hunk_coord(parts.next()?, '-')?;
    let new = parse_hunk_coord(parts.next()?, '+')?;
    Some((old, new))
}

fn parse_hunk_coord(token: &str, sign: char) -> Option<u32> {
    let token = token.strip_prefix(sign)?;
    let start = token.split(',').next()?;
    start.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"diff --git a/src/main.rs b/src/main.rs
index 1111111..2222222 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,4 +1,5 @@
 fn main() {
-    println!("hello");
+    eprintln!("hello");
+    eprintln!("world");
 }
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
index abcdef0..0000000
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..abcdef0
--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+hi
diff --git a/old name.rs b/new name.rs
similarity index 90%
rename from old name.rs
rename to new name.rs
--- a/old name.rs
+++ b/new name.rs
@@ -1 +1 @@
-old
+new
diff --git a/img.png b/img.png
index 111..222 100644
Binary files a/img.png and b/img.png differ
"#;

    #[test]
    fn parses_modify_delete_add_rename_and_binary() {
        let files = parse_unified_diff(SAMPLE);
        assert_eq!(files.len(), 5);

        let main = &files[0];
        assert_eq!(main.path, "src/main.rs");
        assert_eq!(main.added, 2);
        assert_eq!(main.removed, 1);
        assert!(matches!(main.rows[0], DiffRow::HunkHeader { .. }));
        assert!(matches!(main.rows[2], DiffRow::Delete { old_no: 2, .. }));
        assert!(matches!(main.rows[3], DiffRow::Insert { new_no: 2, .. }));

        let gone = &files[1];
        assert_eq!(gone.path, "gone.txt");
        assert_eq!(gone.removed, 1);
        assert_eq!(gone.added, 0);

        let new = &files[2];
        assert_eq!(new.path, "new.txt");
        assert_eq!(new.added, 1);

        let renamed = &files[3];
        assert_eq!(renamed.path, "new name.rs");
        assert_eq!(renamed.old_path.as_deref(), Some("old name.rs"));

        assert!(files[4].binary);
        assert_eq!(files[4].path, "img.png");
    }

    #[test]
    fn empty_diff_is_empty() {
        assert!(parse_unified_diff("").is_empty());
    }
}
