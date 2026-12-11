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
    LabelDef(&'a str),
}

const OPERAND_CHARS: &'static str =
    "0123456789abcdefghijklmnopqrstuvwxyz+ABCDEFGHIJKLMNOPQRSTUVWXYZ[]";

impl<'a> AssemblyToken<'a> {
    fn parse_line(line: &'a str) -> Vec<Self> {
        let mut retval = Vec::new();
        let mut remainder = line.trim();

        while remainder.len() > 0 {
            //three main options: empty/comment, label definition, instruction.
            if remainder.starts_with('#') {
                //Comment. Put the relevant token in, and quit out.
                retval.push(Self::Comment);
                break;
            }
            let colon = remainder.find(':');
            if let Some(colon_pos) = colon {
                //label definition. Also, allow for `label: instruction` on one line.
                retval.push(Self::LabelDef(&remainder[..colon_pos + 1]));
                remainder = &remainder[..colon_pos + 1].trim();
                continue;
            }
            //remaining options: all opcodes, so time to complicate things.
            //first characters, until the first whitespace, are the opcode.
            //No checking if the opcode is "valid" or not yet!
            let end = remainder.find(&[' ', '\t']).unwrap_or(remainder.len());
            if remainder[0..end].chars().all(|c| c.is_alphabetic()) {
                retval.push(Self::Opcode(&remainder[0..end]));
                remainder = &remainder[end..].trim();
            }
            //Next *may* be the first operand.
            //An operand once again should be "text" of some kind, but may include a lot more options
            // such as [], decimal numbers, or hexadecimal numbers.
            let end = remainder
                .find(|c| !OPERAND_CHARS.contains(c))
                .unwrap_or(remainder.len());
            if end == 0 {
                //Line exhausted; no operand.
                continue;
            }
            retval.push(Self::Operand(&remainder[0..end]));
            //Now to figure out what's *in* the operand. Since this may need to be done twice, let's do it in a function.
            retval.append(&mut Self::parse_operand(&remainder[0..end]));

            //Maybe a second operand. Check if that's so.
            remainder = &remainder[end..].trim();
        }

        retval
    }

    fn parse_operand(line: &'a str) -> Vec<Self> {
        let mut retval = Vec::new();
        //todo: implement.
        retval
    }
}
