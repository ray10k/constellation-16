

//Let's accept three kinds of line:
//Comment-only/blank lines. Starts with # as the first non-whitespace character, gets treated as a blank line.
//Label. The last non-whitespace character is a :, meaning the address of that line can be referenced.
//Instruction. All other lines.

//An instruction has 2-3 parts. The opcode, and one or two operands.
//An operand can be:
// a register
// a stack-operation (push, peek, pop)
// a de-reference operation (which in turn may take a register)
// a literal value
// a label.
// (For that last one, think `JSR some_subroutine`, 
// assuming that elsewhere in the file there is a label `some_subroutine:`)

/// One meaningful section of a file.
#[derive(Debug)]
enum AssemblyToken<'a> {
    /// A line starting with # as the first non-whitespace character. Skip/ignore during parsing.
    Comment,
    /// An instruction opcode. May be a pseudo-instruction!
    Opcode(&'a str),
    /// One operand of an instruction.
    Operand(&'a str),
    /// A value between angle brackets, indicating the value should be dereferenced before use.
    Dereference(&'a str),
    /// Any one of A, B, C, X, Y, Z, I or J.
    NormalRegister(&'a str),
    /// Any one of SP, PC, EX.
    SpecialRegister(&'a str),
    /// Any one of PUSH, PEEK, POP or PICK.
    StackOperation(&'a str),
    /// A literal value in the range -1 to 30 (inclusive). May be in hexadecimal.
    SmallLiteral(&'a str),
    /// A literal value in the range 0 to 65535 (inclusive). May be in hexadecimal.
    BigLiteral(&'a str),
    /// The character '+'.
    Plus(&'a str),
    /// A label that is defined elsewhere.
    LabelRef(&'a str),
    /// A label, defined here. Includes a trailing ':' that is not part of the name.
    LabelDef(&'a str)
}

impl<'a> AssemblyToken<'a> {
    fn parse_line(line:&'a str) -> Vec<Self> {
        let mut retval = Vec::new();

        retval
    }
}

