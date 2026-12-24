//! Tape archives, in the form of POSIX, with GNU's way to write long names.

use crate::tree::{Node, Tree};

const BLOCK: usize = 512;

/// All files with their folders, which belong to root.
pub(crate) fn archive(tree: &Tree, time: u32) -> Vec<u8> {
    let mut out = Vec::new();
    entry(&mut out, "./", 0o755, b'5', "", &[], time);
    for folder in tree.folders() {
        entry(
            &mut out,
            &format!("./{folder}/"),
            0o755,
            b'5',
            "",
            &[],
            time,
        );
    }
    for (path, node) in &tree.0 {
        let path = format!("./{path}");
        match node {
            Node::File { data, is_program } => {
                let mode = if *is_program { 0o755 } else { 0o644 };
                entry(&mut out, &path, mode, b'0', "", data, time);
            }
            Node::Link(to) => entry(&mut out, &path, 0o777, b'2', to, &[], time),
        }
    }
    out.resize(out.len() + 2 * BLOCK, 0);
    out
}

fn entry(out: &mut Vec<u8>, path: &str, mode: u32, kind: u8, link: &str, data: &[u8], time: u32) {
    for (text, kind) in [(link, b'K'), (path, b'L')] {
        if text.len() > 99 {
            let long = [text.as_bytes(), &[0]].concat();
            entry(out, "././@LongLink", 0, kind, "", &long, 0);
        }
    }
    let mut head = [0u8; BLOCK];
    let mut put = |at: usize, size: usize, text: &[u8]| {
        let n = text.len().min(size);
        head[at..at + n].copy_from_slice(&text[..n]);
    };
    put(0, 99, path.as_bytes());
    put(100, 8, format!("{mode:07o}").as_bytes());
    put(108, 8, b"0000000");
    put(116, 8, b"0000000");
    put(124, 12, format!("{:011o}", data.len()).as_bytes());
    put(136, 12, format!("{time:011o}").as_bytes());
    put(148, 8, b"        ");
    put(156, 1, &[kind]);
    put(157, 99, link.as_bytes());
    put(257, 8, b"ustar  \0");
    put(265, 32, b"root");
    put(297, 32, b"root");
    let sum: u32 = head.iter().map(|b| u32::from(*b)).sum();
    head[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    out.extend(head);
    out.extend(data);
    out.resize(out.len().next_multiple_of(BLOCK), 0);
}
