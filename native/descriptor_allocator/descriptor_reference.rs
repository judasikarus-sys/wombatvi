// SPDX-License-Identifier: GPL-3.0-or-later
// Test-only reference. find_in_slice/find_free_run copied from inherited
// wombatvi-gpu/src/descriptor/host.rs, commit 21d67e400e52e0cb32ae7520d61148796cfa2c27.
// Retain the upstream license and attribution; no production Rust added.
fn find_in_slice(slice: &[bool], n: usize) -> Option<usize> {
    let mut i = 0;
    while i + n <= slice.len() {
        if let Some(pos) = slice[i..i + n].iter().rposition(|&t| t) {
            i += pos + 1;
        } else {
            return Some(i);
        }
    }
    None
}

fn find_free_run(taken: &[bool], cursor: usize, n: usize) -> Option<usize> {
    if n == 0 || n > taken.len() || cursor > taken.len() {
        return None;
    }
    if n == 1 {
        return taken[cursor..]
            .iter()
            .position(|&t| !t)
            .map(|p| cursor + p)
            .or_else(|| taken[..cursor].iter().position(|&t| !t));
    }
    find_in_slice(&taken[cursor..], n)
        .map(|p| cursor + p)
        .or_else(|| {
            let second_end = cursor.saturating_add(n - 1).min(taken.len());
            find_in_slice(&taken[..second_end], n)
        })
}

use std::io::{BufRead, BufReader};
struct Model {
    base: u32, taken: Vec<bool>, free: u32, cursor: usize, too_long: u32,
    searches: u64, refused: u64,
}
impl Model {
    fn new(base: u32, cap: u32) -> Self {
        Self {base, taken: vec![false; cap as usize], free: cap, cursor: 0,
              too_long: u32::MAX, searches: 0, refused: 0}
    }
    fn alloc(&mut self, n: u32) -> (i32, u32) {
        if n == 0 || n as usize > self.taken.len() { return (-1, u32::MAX); }
        let enough = self.free >= n && n < self.too_long;
        let found = if enough { self.searches += 1; find_free_run(&self.taken, self.cursor, n as usize) } else { None };
        let Some(first) = found else {
            if enough { self.too_long = self.too_long.min(n); }
            self.refused += 1;
            return (1, u32::MAX);
        };
        self.taken[first..first+n as usize].fill(true);
        self.free -= n;
        self.cursor = (first+n as usize) % self.taken.len();
        (0, self.base + first as u32)
    }
    fn release(&mut self, id: u64, ranges: &[(u32,u32)]) -> (i32,u32) {
        if id != 77 { return (2,0); }
        let mut total = 0;
        for &(first,n) in ranges {
            let Some(at) = first.checked_sub(self.base) else { continue; };
            // Deliberate hardening vs original at+n: saturate before clipping.
            let end = at.saturating_add(n).min(self.taken.len() as u32) as usize;
            if let Some(slots) = self.taken.get_mut(at as usize..end) {
                total += slots.iter().filter(|taken| **taken).count() as u32;
                slots.fill(false);
            }
        }
        if total > 0 { self.free += total; self.too_long = u32::MAX; }
        (0,total)
    }
}
fn next<T: std::str::FromStr>(it: &mut std::str::SplitWhitespace<'_>) -> T where T::Err: std::fmt::Debug {
    it.next().expect("missing trace field").parse().expect("invalid trace field")
}
fn main() {
    let path = std::env::args_os().nth(1).expect("trace path");
    let reader = BufReader::new(std::fs::File::open(path).expect("open trace"));
    let mut model = Model::new(0,0);
    let mut ops = 0u64;
    for (line_no,line) in reader.lines().enumerate() {
        let line = line.expect("read trace");
        let mut it = line.split_whitespace();
        let op = it.next().expect("empty trace line");
        if op == "S" {
            let base = next(&mut it); let cap = next(&mut it);
            model = Model::new(base,cap);
            assert!(it.next().is_none()); continue;
        }
        let result = match op {
            "A" => model.alloc(next(&mut it)),
            "R" => {
                let id = next(&mut it); let count: usize = next(&mut it);
                let ranges: Vec<(u32,u32)> = (0..count).map(|_| (next(&mut it),next(&mut it))).collect();
                model.release(id,&ranges)
            },
            _ => panic!("bad trace operation"),
        };
        let expected: (i32,u32) = (next(&mut it),next(&mut it));
        assert_eq!(result,expected,"result at line {}",line_no+1);
        let state: (u32,usize,u32,u64,u64) = (next(&mut it),next(&mut it),next(&mut it),next(&mut it),next(&mut it));
        assert_eq!((model.free,model.cursor,model.too_long,model.searches,model.refused),state,"state at line {}",line_no+1);
        assert!(it.next().is_none()); ops+=1;
    }
    assert!(ops>=1_000_000);
    println!("DESC1 RUST REFERENCE PASS operations={ops}");
}
