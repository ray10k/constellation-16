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
#[derive(Debug, PartialEq)]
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
            println!("after operand: {remainder}");
            //Now to figure out what's *in* the operand. Since this may need to be done twice, let's do it in a function.
            let (mut tokens, mut remainder) = Self::parse_operand(&remainder[0..]);
            retval.append(&mut tokens);
            println!("After operand-contents: {remainder}");

            //Maybe a second operand. Find the first instance of `,` then slice after it and parse.
            let comma_pos = remainder.trim().find(',');

            if let Some(c_pos) = comma_pos {
                remainder = &remainder[c_pos + 1..].trim();
                retval.push(AssemblyToken::Operand(remainder));
                let (mut tokens, _) = Self::parse_operand(remainder);
                retval.append(&mut tokens);
            }
            break;
        }

        retval
    }

    fn parse_operand(line: &'a str) -> (Vec<Self>, &'a str) {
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
            Some('A') | Some('B') | Some('C') | Some('X') | Some('Y') | Some('Z') | Some('I')
            | Some('J') => {
                //Direct-access to a general-purpose register.
                retval.push(Self::NormalRegister(&line[0..1]));
                println!("whole: {}; saved: {}; remaining: {}",line,&line[0..1],&line[1..]);
                return (retval, &line[1..].trim());
            }
            Some('S') | Some('E') => {
                //Direct-access to SP/EX special registers. PC gets handled elsewhere.
                retval.push(Self::SpecialRegister(&line[0..2]));
                return (retval, &line[2..].trim());
            }
            Some('P') => {
                //Can be PC, *or* one of PUSH, POP, PEEK, PICK. Second character tells them apart.
                let second_char = characters.next();
                match second_char {
                    Some('C') => {
                        retval.push(Self::SpecialRegister(&line[0..2]));
                        return (retval, &line[2..].trim());
                    }
                    Some('U') | Some('E') => {
                        //PUSH/PEEK
                        retval.push(Self::StackOperation(&line[0..4]));
                        return (retval, &line[4..].trim());
                    }
                    Some('I') => {
                        //PICK
                        retval.push(Self::StackOperation(&line[0..4]));
                        let offset_start = line.find(|c: char| c.is_numeric());
                        if let Some(position) = offset_start {
                            let offset_end = (&line[position..])
                                .find(|c: char| !(c.is_numeric() || c == 'x' || c == 'X'))
                                .unwrap_or(line[position..].len());
                            retval.push(Self::BigLiteral(&line[position..position + offset_end]));
                            return (retval, &line[position + offset_end..]);
                        }
                        return (retval, &line[4..]);
                    }
                    Some('O') => {
                        //POP
                        retval.push(Self::StackOperation(&line[0..3]));
                        return (retval, &line[3..].trim());
                    }
                    _ => (),
                }
            }
            Some('[') => {
                //De-reference instruction. A lot of the above show up here again.
                let ref_end = line.find(']');
                if let None = ref_end {
                    //Malformed reference without a closing ]. Stop immediately.
                    return (retval, line);
                }
                let deref_str = &line[0..ref_end.unwrap()];
                retval.push(Self::Dereference(deref_str));

                //Sanity check: is there anything between [ and ]?
                let end = deref_str.len() - 1;
                if deref_str[1..end].trim().len() == 0 {
                    return (retval, &line[deref_str.len()..]);
                }
                //Next, *what* is being dereferenced? 3 options: Register (and nothing else), Register plus next word, next word.
                //The "next word" variant is a BigLiteral in all cases.
                let middle_bit = deref_str[1..end].trim();
                let mut middle_iter = middle_bit.char_indices();

                //If the first character is a number, then this is a [literal] variant.
                let (_, c) = middle_iter.next().unwrap();
                if c.is_numeric() {
                    //The entire remaining string is just the literal value passed in.
                    retval.push(Self::BigLiteral(middle_bit));
                    return (retval, &line[ref_end.unwrap() + 1..]);
                }
                //If, instead, it is a valid letter for a register, use that and keep going.
                if "ABCXYZIJ".contains(c) {
                    retval.push(Self::NormalRegister(&middle_bit[0..1]));
                    //Next, check if there is a '+' for [register + next word]
                    if middle_bit.contains('+') {
                        let plus_position = middle_bit.find('+').unwrap();
                        retval.push(Self::Plus(&middle_bit[plus_position..plus_position + 1]));
                        //Check if the remainder of the string is not empty; return the remainder as the literal.
                        //Yes, [A+0asdf] is valid. Will be rejected on the next step though. Not a concern here.
                        for (pos, ch) in middle_iter {
                            if ch.is_numeric() {
                                retval.push(Self::BigLiteral(&middle_bit[pos..]));
                                return (retval, &line[deref_str.len()..]);
                            }
                        }
                    }
                }
                //otherwise, something is wrong. Exit out.
                return (retval, &line[deref_str.len()..]);
            }

            _ => (),
        }

        (retval, line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] 
    fn test_basic_tokenization() {
        let test_text = "SET A, B\n#Just some random stuff";
        let mut result_val = Vec::new();
        for line in test_text.lines() {
            result_val.append(&mut AssemblyToken::parse_line(line));
        }
        let mut tokens = result_val.into_iter();
        assert_eq!(Some(AssemblyToken::Opcode("SET")),tokens.next());
        assert_eq!(Some(AssemblyToken::Operand("A")),tokens.next());
        assert_eq!(Some(AssemblyToken::NormalRegister("A")),tokens.next());
        assert_eq!(Some(AssemblyToken::Operand("B")),tokens.next());
        assert_eq!(Some(AssemblyToken::NormalRegister("B")),tokens.next());
        assert_eq!(Some(AssemblyToken::Comment),tokens.next());
    }
}
