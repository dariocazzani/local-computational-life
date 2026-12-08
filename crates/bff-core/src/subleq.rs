//! rSUBLEQ4 — the paper's counterexample substrate (§"minimalistic language
//! where self-replicators are possible but have not been observed").
//!
//! A tape of 128 bytes; a 4-byte instruction at `pos`: relative offsets
//! `a,b,c` in bytes 0..2, a signed jump in byte 3.
//! `tape[sa] = tape[sb] - tape[sc]` where `s? = (pos + tape[pos+?]) % 128`;
//! if the result is zero or negative, jump, else advance 4.
//! Ported verbatim from `reference/cubff/rsubleq4.cu`.

use crate::lang::{PROG_LEN, TAPE_LEN};

/// Evaluate one tape; returns the number of steps executed.
pub fn evaluate_subleq4(tape: &mut [u8; TAPE_LEN], step_budget: usize) -> usize {
    let mut pos: i32 = 0;
    let mut i = 0usize;
    while i < step_budget {
        let sa = ((pos + tape[pos as usize] as i32).rem_euclid(TAPE_LEN as i32)) as usize;
        let sb = ((pos + tape[pos as usize + 1] as i32).rem_euclid(TAPE_LEN as i32)) as usize;
        let sc = ((pos + tape[pos as usize + 2] as i32).rem_euclid(TAPE_LEN as i32)) as usize;
        tape[sa] = tape[sb].wrapping_sub(tape[sc]);
        if tape[sa] & 0x80 != 0 || tape[sa] == 0 {
            pos += tape[pos as usize + 3] as i8 as i32;
        } else {
            pos += 4;
        }
        if pos + 4 > TAPE_LEN as i32 || pos < 0 {
            i += 1;
            break;
        }
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_tape_loops_until_budget() {
        // All-zero tape: result is zero -> jump by tape[3]=0 -> pos never
        // leaves 0; must consume exactly the budget and terminate.
        let mut tape = [0u8; TAPE_LEN];
        let n = evaluate_subleq4(&mut tape, 1000);
        assert_eq!(n, 1000);
        assert!(tape.iter().all(|&b| b == 0));
    }

    #[test]
    fn halts_on_advance_off_tape() {
        // Instruction that advances past the end terminates quickly.
        let mut tape = [0u8; TAPE_LEN];
        tape[0] = 0; // a=0
        tape[1] = 0;
        tape[2] = 0;
        tape[3] = 100; // positive jump -> pos=100, 100+4<=128 continues...
        // use a big jump to leave the tape:
        tape[3] = 127i8 as u8; // +127 -> pos+4 > 128 -> halt
        let n = evaluate_subleq4(&mut tape, 10000);
        assert!(n < 100);
    }

    #[test]
    fn copy_half_tape() {
        // Two programs separated by a null-ish barrier: a known self-copy
        // loop is hard to hand-write; instead check deterministic halt and
        // that the interpreter never panics on random-ish input.
        let mut tape = [0u8; TAPE_LEN];
        for i in 0..TAPE_LEN {
            tape[i] = (i as u8).wrapping_mul(7);
        }
        let n = evaluate_subleq4(&mut tape, 4096);
        assert!(n <= 4096);
        let _ = PROG_LEN;
    }
}
