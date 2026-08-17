// ============================================================================
// AMoonOS - ACom (AMoon Compiler)
// ============================================================================
// Compiles AMoon Language (.amc) source code into bytecode for the AMoon VM.
//
// AMoon Language Syntax:
//   print "hello world"       - Print text
//   println "hello"           - Print text with newline
//   color <0-15>              - Set text color
//   let x = 42                - Declare variable (integer)
//   let name = "CongMC"       - Declare variable (string)
//   set x = 10                - Update variable
//   add x 5                   - x = x + 5
//   sub x 3                   - x = x - 3
//   if x == 10                - Conditional
//     ...
//   end
//   loop 5                    - Loop N times
//     ...
//   end
//   fn name                   - Define function
//     ...
//   end
//   call name                 - Call function
//   printvar x                - Print variable value
//   clear                     - Clear screen
//   sleep <ms>                - Rough delay
//   exit                      - Exit program
//
// Bytecode format:
//   Magic: "CONG" (4 bytes)
//   Version: 1 (1 byte)
//   Code length: u16 (2 bytes)
//   String pool length: u16 (2 bytes)
//   Code: [opcodes...]
//   String pool: [null-terminated strings...]
// ============================================================================

// Opcodes for the AMoon VM
#[allow(dead_code)]
pub mod opcode {
    pub const NOP: u8        = 0x00;
    pub const HALT: u8       = 0x01;
    pub const PRINT_STR: u8  = 0x02; // + u16 string pool offset
    pub const PRINTLN_STR: u8= 0x03; // + u16 string pool offset
    pub const SET_COLOR: u8  = 0x04; // + u8 color
    pub const CLEAR: u8      = 0x05;
    pub const SLEEP: u8      = 0x06; // + u16 iterations (rough delay)
    pub const PUSH_INT: u8   = 0x10; // + i16 value
    pub const STORE_VAR: u8  = 0x11; // + u8 var slot
    pub const LOAD_VAR: u8   = 0x12; // + u8 var slot
    pub const ADD: u8        = 0x13;
    pub const SUB: u8        = 0x14;
    pub const MUL: u8        = 0x15;
    pub const DIV: u8        = 0x16;
    pub const PRINT_INT: u8  = 0x17; // print top of stack as number
    pub const CMP_EQ: u8     = 0x20; // compare top 2 stack values
    pub const CMP_NEQ: u8    = 0x21;
    pub const CMP_GT: u8     = 0x22;
    pub const CMP_LT: u8     = 0x23;
    pub const JMP: u8        = 0x30; // + u16 offset
    pub const JZ: u8         = 0x31; // + u16 offset (jump if zero/false)
    pub const JNZ: u8        = 0x32; // + u16 offset (jump if not zero/true)
    pub const CALL: u8       = 0x33; // + u16 offset
    pub const RET: u8        = 0x34;
    pub const NEWLINE: u8    = 0x40;
    pub const PRINT_SPACE: u8= 0x41;
}

// Compiler output buffer limits
const MAX_CODE: usize = 2048;
const MAX_STRINGS: usize = 1024;
const MAX_VARS: usize = 26;    // variables a-z
const MAX_FUNCS: usize = 16;
const MAX_PATCHES: usize = 32; // for forward jumps (loop/if end)

/// Compiled bytecode output
pub struct Bytecode {
    pub code: [u8; MAX_CODE],
    pub code_len: usize,
    pub strings: [u8; MAX_STRINGS],
    pub strings_len: usize,
    pub valid: bool,
}

impl Bytecode {
    pub fn new() -> Self {
        Bytecode {
            code: [0; MAX_CODE],
            code_len: 0,
            strings: [0; MAX_STRINGS],
            strings_len: 0,
            valid: false,
        }
    }
}

/// Function table entry
struct FuncEntry {
    name: [u8; 16],
    name_len: usize,
    offset: u16, // bytecode offset
}

/// Compiler state
pub struct Compiler {
    vars: [([u8; 16], usize); MAX_VARS], // (name, name_len)
    var_count: usize,
    funcs: [FuncEntry; MAX_FUNCS],
    func_count: usize,
    // Patch stack for loop/if end addresses
    patch_stack: [usize; MAX_PATCHES],
    patch_top: usize,
}

impl Compiler {
    pub fn new() -> Self {
        Compiler {
            vars: [([0u8; 16], 0); MAX_VARS],
            var_count: 0,
            funcs: core::array::from_fn(|_| FuncEntry {
                name: [0; 16],
                name_len: 0,
                offset: 0,
            }),
            func_count: 0,
            patch_stack: [0; MAX_PATCHES],
            patch_top: 0,
        }
    }

    /// Compile source code into bytecode
    pub fn compile(&mut self, source: &[u8], out: &mut Bytecode) {
        out.code_len = 0;
        out.strings_len = 0;
        out.valid = false;

        let mut pos = 0;
        let len = source.len();

        while pos < len {
            // Skip whitespace and newlines
            while pos < len && (source[pos] == b' ' || source[pos] == b'\n' || source[pos] == b'\r' || source[pos] == b'\t') {
                pos += 1;
            }
            if pos >= len { break; }

            // Skip comments (lines starting with #)
            if source[pos] == b'#' {
                while pos < len && source[pos] != b'\n' { pos += 1; }
                continue;
            }

            // Read a word (instruction keyword)
            let word_start = pos;
            while pos < len && source[pos] != b' ' && source[pos] != b'\n' && source[pos] != b'\r' && source[pos] != b'\t' {
                pos += 1;
            }
            let word = &source[word_start..pos];

            // Skip spaces after keyword
            while pos < len && source[pos] == b' ' { pos += 1; }

            // Match instruction
            if bytes_eq(word, b"print") {
                if pos < len && source[pos] == b'"' {
                    let str_offset = self.compile_string(source, &mut pos, out);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PRINT_STR);
                    emit_u16(&mut out.code, &mut out.code_len, str_offset);
                } else {
                    // print variable
                    let var_slot = self.parse_var_name(source, &mut pos);
                    if let Some(slot) = var_slot {
                        emit_u8(&mut out.code, &mut out.code_len, opcode::LOAD_VAR);
                        emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                        emit_u8(&mut out.code, &mut out.code_len, opcode::PRINT_INT);
                    }
                }
            } else if bytes_eq(word, b"println") {
                if pos < len && source[pos] == b'"' {
                    let str_offset = self.compile_string(source, &mut pos, out);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PRINTLN_STR);
                    emit_u16(&mut out.code, &mut out.code_len, str_offset);
                } else {
                    // println variable
                    let var_slot = self.parse_var_name(source, &mut pos);
                    if let Some(slot) = var_slot {
                        emit_u8(&mut out.code, &mut out.code_len, opcode::LOAD_VAR);
                        emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                        emit_u8(&mut out.code, &mut out.code_len, opcode::PRINT_INT);
                        emit_u8(&mut out.code, &mut out.code_len, opcode::NEWLINE);
                    }
                }
            } else if bytes_eq(word, b"color") {
                let num = self.parse_number(source, &mut pos);
                emit_u8(&mut out.code, &mut out.code_len, opcode::SET_COLOR);
                emit_u8(&mut out.code, &mut out.code_len, num as u8);
            } else if bytes_eq(word, b"clear") {
                emit_u8(&mut out.code, &mut out.code_len, opcode::CLEAR);
            } else if bytes_eq(word, b"sleep") {
                let num = self.parse_number(source, &mut pos);
                emit_u8(&mut out.code, &mut out.code_len, opcode::SLEEP);
                emit_u16(&mut out.code, &mut out.code_len, num as u16);
            } else if bytes_eq(word, b"newline") {
                emit_u8(&mut out.code, &mut out.code_len, opcode::NEWLINE);
            } else if bytes_eq(word, b"let") {
                // let varname = value
                let var_slot = self.declare_var(source, &mut pos);
                // skip '='
                while pos < source.len() && (source[pos] == b' ' || source[pos] == b'=') { pos += 1; }
                while pos < source.len() && source[pos] == b' ' { pos += 1; }

                if pos < source.len() && source[pos] == b'"' {
                    // String variable — store string pool offset as int
                    let str_off = self.compile_string(source, &mut pos, out);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                    emit_u16(&mut out.code, &mut out.code_len, str_off);
                } else {
                    let num = self.parse_number(source, &mut pos);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                    emit_u16(&mut out.code, &mut out.code_len, num as u16);
                }
                if let Some(slot) = var_slot {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::STORE_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                }
            } else if bytes_eq(word, b"set") {
                let var_slot = self.parse_var_name(source, &mut pos);
                while pos < source.len() && (source[pos] == b' ' || source[pos] == b'=') { pos += 1; }
                let num = self.parse_number(source, &mut pos);
                emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                emit_u16(&mut out.code, &mut out.code_len, num as u16);
                if let Some(slot) = var_slot {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::STORE_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                }
            } else if bytes_eq(word, b"add") {
                let var_slot = self.parse_var_name(source, &mut pos);
                while pos < source.len() && source[pos] == b' ' { pos += 1; }
                let num = self.parse_number(source, &mut pos);
                if let Some(slot) = var_slot {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::LOAD_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                    emit_u16(&mut out.code, &mut out.code_len, num as u16);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::ADD);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::STORE_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                }
            } else if bytes_eq(word, b"sub") {
                let var_slot = self.parse_var_name(source, &mut pos);
                while pos < source.len() && source[pos] == b' ' { pos += 1; }
                let num = self.parse_number(source, &mut pos);
                if let Some(slot) = var_slot {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::LOAD_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                    emit_u16(&mut out.code, &mut out.code_len, num as u16);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::SUB);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::STORE_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                }
            } else if bytes_eq(word, b"printvar") {
                let var_slot = self.parse_var_name(source, &mut pos);
                if let Some(slot) = var_slot {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::LOAD_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PRINT_INT);
                }
            } else if bytes_eq(word, b"loop") {
                let count = self.parse_number(source, &mut pos);
                // Push loop counter
                emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                emit_u16(&mut out.code, &mut out.code_len, count as u16);
                // Remember loop start for patching
                if self.patch_top < MAX_PATCHES {
                    self.patch_stack[self.patch_top] = out.code_len;
                    self.patch_top += 1;
                }
            } else if bytes_eq(word, b"if") {
                // Parse: if var == value
                let var_slot = self.parse_var_name(source, &mut pos);
                while pos < source.len() && source[pos] == b' ' { pos += 1; }

                // Read comparison operator
                let mut cmp_op = opcode::CMP_EQ;
                if pos + 1 < source.len() {
                    if source[pos] == b'=' && source[pos + 1] == b'=' {
                        cmp_op = opcode::CMP_EQ;
                        pos += 2;
                    } else if source[pos] == b'!' && source[pos + 1] == b'=' {
                        cmp_op = opcode::CMP_NEQ;
                        pos += 2;
                    } else if source[pos] == b'>' {
                        cmp_op = opcode::CMP_GT;
                        pos += 1;
                    } else if source[pos] == b'<' {
                        cmp_op = opcode::CMP_LT;
                        pos += 1;
                    }
                }
                while pos < source.len() && source[pos] == b' ' { pos += 1; }
                let num = self.parse_number(source, &mut pos);

                if let Some(slot) = var_slot {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::LOAD_VAR);
                    emit_u8(&mut out.code, &mut out.code_len, slot as u8);
                    emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                    emit_u16(&mut out.code, &mut out.code_len, num as u16);
                    emit_u8(&mut out.code, &mut out.code_len, cmp_op);
                    // JZ to end (patched later)
                    emit_u8(&mut out.code, &mut out.code_len, opcode::JZ);
                    if self.patch_top < MAX_PATCHES {
                        self.patch_stack[self.patch_top] = out.code_len;
                        self.patch_top += 1;
                    }
                    emit_u16(&mut out.code, &mut out.code_len, 0); // placeholder
                }
            } else if bytes_eq(word, b"end") {
                if self.patch_top > 0 {
                    self.patch_top -= 1;
                    let patch_pos = self.patch_stack[self.patch_top];

                    // Check what we're ending (loop or if)
                    // If it was a loop, emit decrement + conditional jump back
                    // If it was an if, patch the forward jump
                    // Simple heuristic: check opcode before patch position
                    if patch_pos > 0 && out.code[patch_pos - 1] == 0 && patch_pos >= 3 {
                        // This was an if — patch the JZ target
                        let target = out.code_len as u16;
                        out.code[patch_pos] = (target & 0xFF) as u8;
                        out.code[patch_pos + 1] = (target >> 8) as u8;
                    } else {
                        // This was a loop — emit: decrement counter, jump back if > 0
                        emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                        emit_u16(&mut out.code, &mut out.code_len, 1);
                        emit_u8(&mut out.code, &mut out.code_len, opcode::SUB);
                        // Duplicate top for check
                        emit_u8(&mut out.code, &mut out.code_len, opcode::PUSH_INT);
                        emit_u16(&mut out.code, &mut out.code_len, 0);
                        emit_u8(&mut out.code, &mut out.code_len, opcode::CMP_GT);
                        emit_u8(&mut out.code, &mut out.code_len, opcode::JNZ);
                        emit_u16(&mut out.code, &mut out.code_len, patch_pos as u16);
                    }
                }
            } else if bytes_eq(word, b"fn") {
                // Function definition
                let name_start = pos;
                while pos < source.len() && source[pos] != b' ' && source[pos] != b'\n' && source[pos] != b'\r' {
                    pos += 1;
                }
                let name = &source[name_start..pos];
                if self.func_count < MAX_FUNCS {
                    let f = &mut self.funcs[self.func_count];
                    let copy_len = name.len().min(15);
                    f.name[..copy_len].copy_from_slice(&name[..copy_len]);
                    f.name_len = copy_len;
                    f.offset = out.code_len as u16;
                    self.func_count += 1;
                }
                // Jump over function body (patched at end)
                emit_u8(&mut out.code, &mut out.code_len, opcode::JMP);
                if self.patch_top < MAX_PATCHES {
                    self.patch_stack[self.patch_top] = out.code_len;
                    self.patch_top += 1;
                }
                emit_u16(&mut out.code, &mut out.code_len, 0); // placeholder

                // Update function offset to point after the JMP
                if self.func_count > 0 {
                    self.funcs[self.func_count - 1].offset = out.code_len as u16;
                }
            } else if bytes_eq(word, b"call") {
                let name_start = pos;
                while pos < source.len() && source[pos] != b' ' && source[pos] != b'\n' && source[pos] != b'\r' {
                    pos += 1;
                }
                let name = &source[name_start..pos];
                // Find function
                if let Some(offset) = self.find_func(name) {
                    emit_u8(&mut out.code, &mut out.code_len, opcode::CALL);
                    emit_u16(&mut out.code, &mut out.code_len, offset);
                }
            } else if bytes_eq(word, b"return") || bytes_eq(word, b"ret") {
                emit_u8(&mut out.code, &mut out.code_len, opcode::RET);
            } else if bytes_eq(word, b"exit") {
                emit_u8(&mut out.code, &mut out.code_len, opcode::HALT);
            }

            // Skip to end of line
            while pos < len && source[pos] != b'\n' { pos += 1; }
        }

        // Emit final HALT
        emit_u8(&mut out.code, &mut out.code_len, opcode::HALT);
        out.valid = true;
    }

    /// Compile a quoted string into the string pool, return offset
    fn compile_string(&self, source: &[u8], pos: &mut usize, out: &mut Bytecode) -> u16 {
        let offset = out.strings_len as u16;
        *pos += 1; // skip opening quote

        while *pos < source.len() && source[*pos] != b'"' {
            if source[*pos] == b'\\' && *pos + 1 < source.len() {
                // Escape sequences
                *pos += 1;
                let ch = match source[*pos] {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'\\' => b'\\',
                    b'"' => b'"',
                    other => other,
                };
                if out.strings_len < MAX_STRINGS {
                    out.strings[out.strings_len] = ch;
                    out.strings_len += 1;
                }
            } else {
                if out.strings_len < MAX_STRINGS {
                    out.strings[out.strings_len] = source[*pos];
                    out.strings_len += 1;
                }
            }
            *pos += 1;
        }
        if *pos < source.len() { *pos += 1; } // skip closing quote

        // Null terminate
        if out.strings_len < MAX_STRINGS {
            out.strings[out.strings_len] = 0;
            out.strings_len += 1;
        }

        offset
    }

    /// Parse a variable name and return/create its slot
    fn parse_var_name(&mut self, source: &[u8], pos: &mut usize) -> Option<usize> {
        let start = *pos;
        while *pos < source.len() && source[*pos] != b' ' && source[*pos] != b'\n'
            && source[*pos] != b'\r' && source[*pos] != b'=' && source[*pos] != b'>'
            && source[*pos] != b'<' && source[*pos] != b'!' {
            *pos += 1;
        }
        let name = &source[start..*pos];
        if name.is_empty() { return None; }

        // Search existing vars
        for i in 0..self.var_count {
            if self.vars[i].1 == name.len() && &self.vars[i].0[..name.len()] == name {
                return Some(i);
            }
        }
        None
    }

    /// Declare a new variable, return its slot
    fn declare_var(&mut self, source: &[u8], pos: &mut usize) -> Option<usize> {
        let start = *pos;
        while *pos < source.len() && source[*pos] != b' ' && source[*pos] != b'\n'
            && source[*pos] != b'=' {
            *pos += 1;
        }
        let name = &source[start..*pos];
        if name.is_empty() || self.var_count >= MAX_VARS { return None; }

        // Check if already exists
        for i in 0..self.var_count {
            if self.vars[i].1 == name.len() && &self.vars[i].0[..name.len()] == name {
                return Some(i);
            }
        }

        // Create new var
        let slot = self.var_count;
        let copy_len = name.len().min(16);
        self.vars[slot].0[..copy_len].copy_from_slice(&name[..copy_len]);
        self.vars[slot].1 = copy_len;
        self.var_count += 1;
        Some(slot)
    }

    /// Parse an integer from source
    fn parse_number(&self, source: &[u8], pos: &mut usize) -> i16 {
        let mut num: i16 = 0;
        let mut negative = false;
        if *pos < source.len() && source[*pos] == b'-' {
            negative = true;
            *pos += 1;
        }
        while *pos < source.len() && source[*pos] >= b'0' && source[*pos] <= b'9' {
            num = num * 10 + (source[*pos] - b'0') as i16;
            *pos += 1;
        }
        if negative { -num } else { num }
    }

    /// Find a function by name, return its bytecode offset
    fn find_func(&self, name: &[u8]) -> Option<u16> {
        for i in 0..self.func_count {
            let f = &self.funcs[i];
            if f.name_len == name.len() && &f.name[..f.name_len] == name {
                return Some(f.offset);
            }
        }
        None
    }
}

/// Emit a byte to code buffer
fn emit_u8(code: &mut [u8; MAX_CODE], len: &mut usize, val: u8) {
    if *len < MAX_CODE {
        code[*len] = val;
        *len += 1;
    }
}

/// Emit a u16 (little-endian) to code buffer
fn emit_u16(code: &mut [u8; MAX_CODE], len: &mut usize, val: u16) {
    if *len + 1 < MAX_CODE {
        code[*len] = (val & 0xFF) as u8;
        code[*len + 1] = (val >> 8) as u8;
        *len += 2;
    }
}

/// Compare byte slices
fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    for i in 0..a.len() {
        if a[i] != b[i] { return false; }
    }
    true
}
