// ============================================================================
// AMoonOS - AMoon VM (Virtual Machine)
// ============================================================================
// Executes bytecode compiled by ACom. Stack-based VM with:
//   - 256-entry value stack
//   - 26 variable slots
//   - 8-level call stack
//   - Syscalls for VGA output, color, clear, sleep
// ============================================================================

use crate::acom::{opcode, Bytecode};
use crate::vga::{Vga, Color, ColorCode};

const STACK_SIZE: usize = 256;
const VAR_COUNT: usize = 26;
const CALL_STACK_SIZE: usize = 8;

/// AMoon Virtual Machine
pub struct Vm {
    stack: [i16; STACK_SIZE],
    sp: usize, // stack pointer
    vars: [i16; VAR_COUNT],
    call_stack: [usize; CALL_STACK_SIZE],
    call_sp: usize,
    pc: usize, // program counter
    running: bool,
    error: bool,
    error_msg: &'static str,
}

impl Vm {
    pub fn new() -> Self {
        Vm {
            stack: [0; STACK_SIZE],
            sp: 0,
            vars: [0; VAR_COUNT],
            call_stack: [0; CALL_STACK_SIZE],
            call_sp: 0,
            pc: 0,
            running: false,
            error: false,
            error_msg: "",
        }
    }

    /// Execute compiled bytecode
    pub fn execute(&mut self, bytecode: &Bytecode, screen: &mut Vga) {
        self.pc = 0;
        self.sp = 0;
        self.call_sp = 0;
        self.running = true;
        self.error = false;

        let code = &bytecode.code[..bytecode.code_len];
        let strings = &bytecode.strings[..bytecode.strings_len];

        let mut cycle_count: u32 = 0;
        let max_cycles: u32 = 500_000; // Prevent infinite loops

        while self.running && self.pc < code.len() && !self.error {
            cycle_count += 1;
            if cycle_count > max_cycles {
                self.runtime_error("Max cycles exceeded (infinite loop?)");
                break;
            }

            let op = code[self.pc];
            self.pc += 1;

            match op {
                opcode::NOP => {}

                opcode::HALT => {
                    self.running = false;
                }

                opcode::PRINT_STR => {
                    let offset = self.read_u16(code) as usize;
                    self.print_string(strings, offset, screen);
                }

                opcode::PRINTLN_STR => {
                    let offset = self.read_u16(code) as usize;
                    self.print_string(strings, offset, screen);
                    screen.write_string("\n");
                }

                opcode::SET_COLOR => {
                    let color_val = self.read_u8(code);
                    let color = color_from_u8(color_val);
                    screen.set_color(ColorCode::new(color, Color::Black));
                }

                opcode::CLEAR => {
                    screen.clear();
                }

                opcode::SLEEP => {
                    let iterations = self.read_u16(code) as u32;
                    // Rough busy-wait delay
                    for _ in 0..iterations * 10000 {
                        unsafe { core::arch::asm!("nop"); }
                    }
                }

                opcode::PUSH_INT => {
                    let val = self.read_u16(code) as i16;
                    self.push(val);
                }

                opcode::STORE_VAR => {
                    let slot = self.read_u8(code) as usize;
                    if slot < VAR_COUNT {
                        let val = self.pop();
                        self.vars[slot] = val;
                    }
                }

                opcode::LOAD_VAR => {
                    let slot = self.read_u8(code) as usize;
                    if slot < VAR_COUNT {
                        self.push(self.vars[slot]);
                    }
                }

                opcode::ADD => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(a.wrapping_add(b));
                }

                opcode::SUB => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(a.wrapping_sub(b));
                }

                opcode::MUL => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(a.wrapping_mul(b));
                }

                opcode::DIV => {
                    let b = self.pop();
                    let a = self.pop();
                    if b == 0 {
                        self.runtime_error("Division by zero");
                    } else {
                        self.push(a / b);
                    }
                }

                opcode::PRINT_INT => {
                    let val = self.pop();
                    self.print_number(val, screen);
                }

                opcode::CMP_EQ => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(if a == b { 1 } else { 0 });
                }

                opcode::CMP_NEQ => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(if a != b { 1 } else { 0 });
                }

                opcode::CMP_GT => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(if a > b { 1 } else { 0 });
                }

                opcode::CMP_LT => {
                    let b = self.pop();
                    let a = self.pop();
                    self.push(if a < b { 1 } else { 0 });
                }

                opcode::JMP => {
                    let target = self.read_u16(code) as usize;
                    self.pc = target;
                }

                opcode::JZ => {
                    let target = self.read_u16(code) as usize;
                    let val = self.pop();
                    if val == 0 {
                        self.pc = target;
                    }
                }

                opcode::JNZ => {
                    let target = self.read_u16(code) as usize;
                    let val = self.pop();
                    if val != 0 {
                        self.pc = target;
                    }
                }

                opcode::CALL => {
                    let target = self.read_u16(code) as usize;
                    if self.call_sp < CALL_STACK_SIZE {
                        self.call_stack[self.call_sp] = self.pc;
                        self.call_sp += 1;
                        self.pc = target;
                    } else {
                        self.runtime_error("Call stack overflow");
                    }
                }

                opcode::RET => {
                    if self.call_sp > 0 {
                        self.call_sp -= 1;
                        self.pc = self.call_stack[self.call_sp];
                    } else {
                        self.running = false; // Return from main = exit
                    }
                }

                opcode::NEWLINE => {
                    screen.write_string("\n");
                }

                opcode::PRINT_SPACE => {
                    screen.write_byte(b' ');
                }

                _ => {
                    self.runtime_error("Unknown opcode");
                }
            }
        }

        // Show error if any
        if self.error {
            screen.write_string("\n");
            screen.set_color(ColorCode::new(Color::Red, Color::Black));
            screen.write_string("  [VM ERROR] ");
            screen.set_color(ColorCode::new(Color::White, Color::Black));
            screen.write_string(self.error_msg);
            screen.write_string("\n");
        }
    }

    /// Read a u8 from code and advance PC
    fn read_u8(&mut self, code: &[u8]) -> u8 {
        if self.pc < code.len() {
            let val = code[self.pc];
            self.pc += 1;
            val
        } else {
            self.runtime_error("Unexpected end of code");
            0
        }
    }

    /// Read a u16 (little-endian) from code and advance PC
    fn read_u16(&mut self, code: &[u8]) -> u16 {
        if self.pc + 1 < code.len() {
            let lo = code[self.pc] as u16;
            let hi = code[self.pc + 1] as u16;
            self.pc += 2;
            lo | (hi << 8)
        } else {
            self.runtime_error("Unexpected end of code");
            0
        }
    }

    /// Push value onto stack
    fn push(&mut self, val: i16) {
        if self.sp < STACK_SIZE {
            self.stack[self.sp] = val;
            self.sp += 1;
        } else {
            self.runtime_error("Stack overflow");
        }
    }

    /// Pop value from stack
    fn pop(&mut self) -> i16 {
        if self.sp > 0 {
            self.sp -= 1;
            self.stack[self.sp]
        } else {
            self.runtime_error("Stack underflow");
            0
        }
    }

    /// Print a null-terminated string from the string pool
    fn print_string(&self, strings: &[u8], offset: usize, screen: &mut Vga) {
        let mut i = offset;
        while i < strings.len() && strings[i] != 0 {
            screen.write_byte(strings[i]);
            i += 1;
        }
    }

    /// Print an i16 number
    fn print_number(&self, mut num: i16, screen: &mut Vga) {
        if num < 0 {
            screen.write_byte(b'-');
            num = -num;
        }
        if num == 0 {
            screen.write_byte(b'0');
            return;
        }

        let mut buf: [u8; 6] = [0; 6];
        let mut len = 0;
        let mut n = num;
        while n > 0 && len < 6 {
            buf[len] = b'0' + (n % 10) as u8;
            n /= 10;
            len += 1;
        }
        for i in (0..len).rev() {
            screen.write_byte(buf[i]);
        }
    }

    /// Set runtime error
    fn runtime_error(&mut self, msg: &'static str) {
        self.error = true;
        self.running = false;
        self.error_msg = msg;
    }
}

/// Convert u8 to VGA Color
fn color_from_u8(val: u8) -> Color {
    match val {
        0  => Color::Black,
        1  => Color::Blue,
        2  => Color::Green,
        3  => Color::Cyan,
        4  => Color::Red,
        5  => Color::Magenta,
        6  => Color::Brown,
        7  => Color::LightGray,
        8  => Color::DarkGray,
        9  => Color::LightBlue,
        10 => Color::LightGreen,
        11 => Color::LightCyan,
        12 => Color::LightRed,
        13 => Color::Pink,
        14 => Color::Yellow,
        _  => Color::White,
    }
}
