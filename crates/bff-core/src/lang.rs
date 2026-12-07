//! The BFF language: a faithful port of the `bff_noheads` interpreter from
//! `paradigms-of-intelligence/cubff` (`bff.inc.h` + `bff_noheads.cu`), which is
//! the substrate of the paper "Computational Life" (arXiv 2406.19108).
//!
//! Instructions and data share one 128-byte tape (two 64-byte programs).
//! Three pointers: `pc` (instruction), `head0` (read), `head1` (write).
//! Head positions wrap modulo 128; `pc` runs within [0, 128) and terminates
//! the program when it leaves that range or brackets are unmatched.

/// Working tape length: two concatenated programs of 64 bytes.
pub const TAPE_LEN: usize = 128;
/// One program ("tape") length.
pub const PROG_LEN: usize = 64;
/// Step budget per interaction (the paper's 2^13 "characters read").
pub const STEP_BUDGET: usize = 8 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Op {
    Dec0,  // '<'
    Inc0,  // '>'
    Dec1,  // '{'
    Inc1,  // '}'
    Plus,  // '+'
    Minus, // '-'
    Copy01,   // '.'  tape[head1] = tape[head0]
    Copy10,   // ','  tape[head0] = tape[head1]
    LoopStart, // '['
    LoopEnd,   // ']'
    Null,  // byte 0
    Noop,  // everything else
}

/// Decode a byte to an opcode (same mapping as cubff `GetOpKind`).
#[inline]
pub fn op(c: u8) -> Op {
    match c {
        b'[' => Op::LoopStart,
        b']' => Op::LoopEnd,
        b'+' => Op::Plus,
        b'-' => Op::Minus,
        b'.' => Op::Copy01,
        b',' => Op::Copy10,
        b'<' => Op::Dec0,
        b'>' => Op::Inc0,
        b'{' => Op::Dec1,
        b'}' => Op::Inc1,
        0 => Op::Null,
        _ => Op::Noop,
    }
}

/// The 10 instruction bytes, in cubff's `CommandRepr()` order: "[]+-.,<>{}".
pub const OPS: &[u8; 10] = b"[]+-.,<>{}";

/// Execute `stepcount` steps on `tape`, optionally maintaining tracer tokens
/// (see [`crate::trace`]). Returns the number of *real* ops executed
/// (no-ops count toward the budget but not toward the return value), exactly
/// like cubff `Evaluate`.
pub fn evaluate(
    tape: &mut [u8; TAPE_LEN],
    mut tokens: Option<&mut [u64; TAPE_LEN]>,
    stepcount: usize,
) -> usize {
    let mut nskip = 0usize;
    // cubff `InitialState` for bff_noheads: heads start at 2*kSingleTapeSize
    // (=128) and are masked to 0 on the first loop iteration; pc starts at 0.
    let mut h0: i32 = TAPE_LEN as i32;
    let mut h1: i32 = TAPE_LEN as i32;
    let mut pc: i32 = 0;

    let mut i = 0usize;
    while i < stepcount {
        let a0 = (h0 & (TAPE_LEN as i32 - 1)) as usize;
        let a1 = (h1 & (TAPE_LEN as i32 - 1)) as usize;
        match op(tape[pc as usize]) {
            Op::Dec0 => h0 -= 1,
            Op::Inc0 => h0 += 1,
            Op::Dec1 => h1 -= 1,
            Op::Inc1 => h1 += 1,
            Op::Plus => {
                tape[a0] = tape[a0].wrapping_add(1);
                if let Some(t) = &mut tokens {
                    // '+/-' only affect the char part of the tracer token.
                    (*t)[a0] = ((*t)[a0] & !0xFF) | tape[a0] as u64;
                }
            }
            Op::Minus => {
                tape[a0] = tape[a0].wrapping_sub(1);
                if let Some(t) = &mut tokens {
                    (*t)[a0] = ((*t)[a0] & !0xFF) | tape[a0] as u64;
                }
            }
            Op::Copy01 => {
                tape[a1] = tape[a0];
                if let Some(t) = &mut tokens {
                    (*t)[a1] = (*t)[a0];
                }
            }
            Op::Copy10 => {
                tape[a0] = tape[a1];
                if let Some(t) = &mut tokens {
                    (*t)[a0] = (*t)[a1];
                }
            }
            Op::LoopStart => {
                if tape[a0] == 0 {
                    // Scan forward for the matching ']'; bounded by the tape.
                    let mut scanclosed = 1i32;
                    pc += 1;
                    while pc < TAPE_LEN as i32 && scanclosed > 0 {
                        let o = op(tape[pc as usize]);
                        if o == Op::LoopEnd {
                            scanclosed -= 1;
                        }
                        if o == Op::LoopStart {
                            scanclosed += 1;
                        }
                        pc += 1;
                    }
                    pc -= 1;
                    if scanclosed != 0 {
                        pc = TAPE_LEN as i32; // unmatched: terminate
                    }
                }
            }
            Op::LoopEnd => {
                if tape[a0] != 0 {
                    // Scan backward for the matching '['.
                    let mut scanopen = 1i32;
                    pc -= 1;
                    while pc >= 0 && scanopen > 0 {
                        let o = op(tape[pc as usize]);
                        if o == Op::LoopEnd {
                            scanopen += 1;
                        }
                        if o == Op::LoopStart {
                            scanopen -= 1;
                        }
                        pc -= 1;
                    }
                    pc += 1;
                    if scanopen != 0 {
                        pc = -1; // unmatched: terminate
                    }
                }
            }
            Op::Null | Op::Noop => nskip += 1,
        }
        if pc < 0 {
            i += 1;
            break;
        }
        pc += 1;
        if pc >= TAPE_LEN as i32 {
            i += 1;
            break;
        }
        i += 1;
    }
    i - nskip
}

/// Parse a BFF program string (cubff `Parse` convention): the 10 op chars map
/// to themselves, '0' maps to the true null byte 0. Any other char is an error
/// in this simplified parser (the reference also supports multi-char names for
/// high bytes, which we don't need for the soup experiments).
pub fn parse(program: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in program.chars() {
        match c {
            '0' => out.push(0),
            c if OPS.contains(&(c as u8)) => out.push(c as u8),
            _ => panic!("Invalid BFF program, character {c:?} not recognized"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tape_from(spec: &[(usize, u8)]) -> [u8; TAPE_LEN] {
        let mut t = [0u8; TAPE_LEN];
        for &(i, b) in spec {
            t[i] = b;
        }
        t
    }

    #[test]
    fn zero_soup_terminates_on_budget() {
        // All-zero tape: only nops; nothing changes; budget is consumed.
        let mut t = [0u8; TAPE_LEN];
        let ops = evaluate(&mut t, None, 100);
        assert_eq!(ops, 0); // no-ops don't count
        assert!(t.iter().all(|&b| b == 0));
    }

    #[test]
    fn copy_forward_with_head1_moves() {
        // '}}.' moves head1 to 2 and copies tape[0] -> tape[2].
        let mut t = tape_from(&[(0, 5), (1, b'}'), (2, b'}'), (3, b'.')]);
        let ops = evaluate(&mut t, None, 64);
        assert_eq!(t[2], 5);
        assert!(ops > 0);
    }

    #[test]
    fn head0_wraps_modulo_128() {
        // '<' takes head0 to -1 -> masked 127; '.' copies tape[127] -> tape[0].
        let mut t = tape_from(&[(0, b'<'), (1, b'.'), (127, 42)]);
        evaluate(&mut t, None, 64);
        assert_eq!(t[0], 42);
    }

    #[test]
    fn unmatched_loop_end_terminates() {
        // '>[...]': after ']', scanning back finds no '['; pc = -1; stop.
        let mut t = tape_from(&[(0, b'>'), (1, b']')]);
        let ops = evaluate(&mut t, None, 1024);
        assert_eq!(ops, 2); // '>' and ']' both executed as real ops
        assert_eq!(t[1], b']');
    }

    #[test]
    fn unmatched_loop_start_terminates() {
        // '<[' : head0 -> 127 (zero), '[' scans forward, finds no ']' -> stop.
        let mut t = tape_from(&[(0, b'<'), (1, b'[')]);
        let ops = evaluate(&mut t, None, 1024);
        assert_eq!(ops, 2);
    }

    #[test]
    fn loop_start_skips_to_past_matching_loop_end() {
        // <<<[<]+  with head0 wrapped to a zero cell:
        //   skip path : pc jumps past ']' to index 6 ('+') -> tape[125] = 1
        //   no-skip   : '<' at idx 4 moves head0 -> tape[124] would change
        let mut t = tape_from(&[
            (0, b'<'),
            (1, b'<'),
            (2, b'<'),
            (3, b'['),
            (4, b'<'),
            (5, b']'),
            (6, b'+'),
        ]);
        evaluate(&mut t, None, 64);
        assert_eq!(t[125], 1, "should have skipped the loop body");
        assert_eq!(t[124], 0, "loop body '<' must not execute");
    }

    #[test]
    fn tokens_follow_copies() {
        // '}}.' with tokens: token of tape[2] becomes token of tape[0].
        let mut t = tape_from(&[(0, 5), (1, b'}'), (2, b'}'), (3, b'.')]);
        let mut toks = [0xAAAA_AAAA_AAAA_0000u64; TAPE_LEN];
        toks[0] = 0x1111_0000_0000_0005;
        let _ = evaluate(&mut t, Some(&mut toks), 64);
        assert_eq!(toks[2], 0x1111_0000_0000_0005);
    }

    #[test]
    fn parse_roundtrip() {
        let v = parse("[]+-.,<>{}0");
        assert_eq!(v.len(), 11);
        assert_eq!(v[10], 0);
    }
}
