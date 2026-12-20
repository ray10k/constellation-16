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
            let (mut tokens,mut remainder) = Self::parse_operand(&remainder[0..end]);
            retval.append(&mut tokens);

            //Maybe a second operand. Check if that's so.
            if remainder.chars().next().unwrap_or(' ') == ',' {
                remainder = &remainder[1..].trim();
            } else {
                break;
            }

        }

        retval
    }

    fn parse_operand(line: &'a str) -> (Vec<Self>,&'a str) {
        let mut retval = Vec::new();
        //The whole "values" table describes which operands can show up.
        let mut characters = line.chars();
        //First option: The substring that *should* contain the operand is an empty string.
        //Just return an empty vec then.
        if line.trim().len() == 0 {
            return (retval, line);
        }
        let first_char = characters.next();
        match first_char {
            Some('A') | Some('B') | Some('C') | Some('X') | Some('Y') | Some('Z') | Some('I') | Some('J') => {
                //Direct-access to a general-purpose register.
                retval.push(Self::NormalRegister(&line[0..1]));
                return (retval,&line[1..].trim());
            },
            Some('S') | Some('E') => {
                //Direct-access to SP/EX special registers. PC gets handled elsewhere.
                retval.push(Self::SpecialRegister(&line[0..2]));
                return (retval,&line[2..].trim());
            },
            Some('P') => {
                //Can be PC, *or* one of PUSH, POP, PEEK, PICK. Second character tells them apart.
                let second_char = characters.next();
                match second_char {
                    Some('C') => {
                        retval.push(Self::SpecialRegister(&line[0..2]));
                        return (retval,&line[2..].trim());
                    },
                    Some('U') | Some('E') | Some('I') => {
                        //PUSH/PEEK/PICK
                        retval.push(Self::StackOperation(&line[0..4]));
                        return (retval,&line[4..].trim());
                    },
                    Some('O') => {
                        //POP
                        retval.push(Self::StackOperation(&line[0..3]));
                        return (retval,&line[3..].trim());
                    },
                    _ => ()
                }
            },
            Some('[') => {
                //De-reference instruction. A lot of the above show up here again.
                let ref_end = line.find(']');
                if let None = ref_end {
                    //Malformed reference without a closing ]. Stop immediately.
                    return (retval,line);
                }
                let deref_str = &line[0..ref_end.unwrap()];
                retval.push(Self::Dereference(deref_str));

                //Sanity check: is there anything between [ and ]?
                let end = deref_str.len() - 1;
                if deref_str[1..end].trim().len() == 0 {
                    return (retval,&line[deref_str.len()..]);
                }
                //Next, *what* is being dereferenced? 3 options: Register (and nothing else), Register plus next word, next word.
                //The "next word" variant is a BigLiteral in all cases.

            }

            _ => ()
        }


        (retval, line)
    }
}
