use std::collections::VecDeque;

use crate::instruction::DcpuInstruction;
use crate::memory::{MemOp, Memory};
use crate::processor::TickStep::{FetchB, InterruptStall, Ready, Stall};

use super::instruction::{AOperand, BOperand, DecodedInstruction, InstructionResult};
use super::word::Word;

#[derive(Default, Debug)]
///General-purpose registers, grouped together.
pub struct Registers {
    //General-purpose registers.
    pub reg_a: Word,
    pub reg_b: Word,
    pub reg_c: Word,
    pub reg_x: Word,
    pub reg_y: Word,
    pub reg_z: Word,
    pub reg_i: Word,
    pub reg_j: Word,
}

#[derive(Default, Debug)]
///Special registers, along with some other data needed to run a computer.
/// Kept separate for  privacy reasons.
pub(crate) struct ProcessorHiddenState {
    //"Special" registers.
    /// Pointer to the next instruction.
    program_counter: Word,
    /// Pointer to the most recently used stack location.
    stack_pointer: Word,
    /// Special register that 'catches' mathematical overflows.
    reg_excess: Word,
    /// Address that program execution jumps to in order to handle an interrupt.
    interrupt_address: Word,

    /// Storage space for unhandled interrupts.
    interrupt_queue: VecDeque<Word>,
    /// Interrupt state. If `false`, the next tick will handle the front-most interrupt
    /// (if any are in the queue.)
    queue_incoming_interrupts: bool,

    /// Most recently decoded instruction that has not finished executing.
    current_instruction: Option<DecodedInstruction>,
    /// Progress towards executing the instruction.
    instruction_state: TickStep,
}

#[derive(Default)]
///Virtual CPU.
pub struct VirtualCpu {
    pub registers: Registers,
    pub(crate) hidden_state: ProcessorHiddenState,
}

#[derive(Default, Clone, Debug)]
///Current state of the processor, to track sub-steps when executing an instruction.
enum TickStep {
    #[default]
    /// The processor is at the start of the current instruction.
    Ready,
    /// Fetching the `a` operand resulted in a delay.
    FetchA,
    /// Fetching the `b` operand resulted in a delay.
    FetchB,
    /// A conditional operation has resulted in a 1-cycle delay to skip an instruction.
    SkipCondition,
    /// Some other condition has resulted in a delay. Goes down by 1 until end of instruction.
    Stall(u16),
    /// An interrupt has resulted in a delay. Goes down by 1 until the next instruction can be fetched.
    InterruptStall(u16),
}

#[derive(Clone, PartialEq, Eq, Debug)]
///Result of calling `tick()` once on a `VirtualCpu`.
pub enum TickResult {
    /// An instruction has been partially executed. Next tick will continue execution of this same instruction.
    PartialInstr,
    /// An instruction finished. Next tick may either start the next instruction, or handle a pending interrupt.
    Instruction,
    /// An interrupt was taken from the queue, but IA was 0 and the interrupt 'did nothing'.
    FakeInterrupt,
    /// An interrupt was taken from the queue.
    Interrupt,
    /// A `HWQ` instruction finished. Same as `Instruction` variant, but information about the given peripheral
    /// must be written to the registers.
    QueryHardware(Word),
    /// A `HWN` instruction finished. Same as `Instruction` variant, but the number of connected peripherals
    /// must be written to the given target.
    NumberHardware(AOperand),
    /// A `HWI` instruction finished. Same as `Instruction` variant, but the peripheral at the indicated address
    /// must receive an interrupt.
    InterruptHardware(Word),
}

impl VirtualCpu {
    /// Update the state of the processor by one clock-step. This may result in an instruction
    /// executing all in one go, or result in part of the instruction getting executed for
    /// longer-running operations.
    ///
    /// Returns the `VirtualCpu` itself, and the outcome of the current processor-tick.
    /// If the `Word`` that the program counter points at could not be interpreted as an
    /// instruction, the `Err` variant is returned.
    pub fn processor_step(mut self, memory: Memory) -> (Self, Result<TickResult, Word>) {
        loop {
            let tick_step = self.hidden_state.instruction_state.clone();
            match tick_step {
                TickStep::Ready => {
                    //Check if an interrupt is waiting and needs to be handled first!
                    if !self.hidden_state.queue_incoming_interrupts
                        && !self.hidden_state.interrupt_queue.is_empty()
                    {
                        let oldest_interrupt =
                            self.hidden_state.interrupt_queue.pop_front().unwrap();
                        if self.hidden_state.interrupt_address == 0.into() {
                            //Special case: *do* pop an item from the queue, but *don't* actually
                            // handle it. Why? Spec said so. Still needs 4 cycles of stalling.
                            self.hidden_state.instruction_state = TickStep::InterruptStall(4);
                            return (self, Ok(TickResult::FakeInterrupt));
                        }
                        self.hidden_state.queue_incoming_interrupts = true;

                        {
                            let mut mem_ref = memory.borrow_mut();
                            mem_ref[self.hidden_state.stack_pointer.to_usize()] =
                                self.hidden_state.program_counter;
                            mem_ref[self.hidden_state.stack_pointer.to_usize() + 1] =
                                self.registers.reg_a;
                        }

                        self.hidden_state.stack_pointer += 2;
                        self.hidden_state.program_counter = self.hidden_state.interrupt_address;
                        self.registers.reg_a = oldest_interrupt;

                        self.hidden_state.instruction_state = TickStep::InterruptStall(4);
                        return (self, Ok(TickResult::Interrupt));
                    }
                    //No waiting interrupts, ready to start executing an instruction. So, decode
                    //the next instruction that PC points at.
                    let instruction: Option<DecodedInstruction> = memory.borrow_mut()
                        [self.hidden_state.program_counter.to_usize()]
                    .try_into()
                    .ok();
                    if let None = instruction {
                        let err_location = self.hidden_state.program_counter.to_usize();
                        return (self, Err(memory.borrow()[err_location]));
                    }
                    self.hidden_state.current_instruction = instruction;
                    self.hidden_state.instruction_state = TickStep::FetchA;
                    continue;
                }
                TickStep::FetchA => {
                    let instruction = self
                        .hidden_state
                        .current_instruction
                        .as_mut()
                        .expect("No instruction decoded.");
                    let operand = instruction.operand_a.clone();
                    let opcode = instruction.opcode.clone();

                    let op_a = self.fetch_a_value(operand.clone(), memory.dup());
                    self.hidden_state
                        .current_instruction
                        .as_mut()
                        .unwrap()
                        .fetched_a = op_a;

                    //Time to figure out what the next step is.
                    //Option 1: this is a 'special' opcode, and there is no
                    //operand b. Jump straight to `Stall`.
                    if opcode.is_special() {
                        self.hidden_state.instruction_state = Stall(opcode.duration());
                    }
                    //Option 2: this is a 'normal' opcode, so jump to FetchB.
                    else {
                        self.hidden_state.instruction_state = FetchB;
                    }

                    //next: either the current operand has a Cycle-cost (C value in the table) of 0,
                    //or of 1. So, either break out of the loop and pick up next tick, or just continue
                    //to handle the next step.
                    if operand.uses_next_word() {
                        break;
                    }
                    continue;
                }
                TickStep::FetchB => {
                    let instruction = self
                        .hidden_state
                        .current_instruction
                        .as_mut()
                        .expect("No instruction decoded.");
                    let operand = instruction
                        .operand_b
                        .as_ref()
                        .expect("Attempted to fetch `b` operand for operation without `b` operand.")
                        .clone();
                    let opcode = instruction.opcode.clone();

                    let op_b = self.fetch_b_value(&operand, memory.dup());
                    self.hidden_state
                        .current_instruction
                        .as_mut()
                        .unwrap()
                        .fetched_b = op_b;

                    //Next step planning time again!
                    //This time, the only decision is 'Does the `b` operand incur a delay?'
                    self.hidden_state.instruction_state = Stall(opcode.duration() - 1);

                    if operand.has_delay() {
                        break;
                    }
                    continue;
                }
                TickStep::SkipCondition => {
                    //parse the current instruction, since we need to check if it is a comparison
                    // or not.
                    let instruction: Option<DecodedInstruction> = memory.borrow_mut()
                        [self.hidden_state.program_counter.to_usize()]
                    .try_into()
                    .ok();
                    if let None = instruction {
                        let err_location = self.hidden_state.program_counter.to_usize();
                        return (self, Err(memory.borrow()[err_location]));
                    }
                    self.hidden_state.current_instruction = instruction.clone();
                    self.hidden_state.program_counter += instruction.as_ref().unwrap().word_size();
                    if !instruction.unwrap().opcode.is_branching() {
                        self.hidden_state.instruction_state = TickStep::Ready;
                    }
                    return (self, Ok(TickResult::PartialInstr));
                }
                TickStep::Stall(0) => {
                    let instruction = self
                        .hidden_state
                        .current_instruction
                        .as_ref()
                        .expect("Instruction was not correctly parsed.")
                        .clone();

                    match instruction.opcode.run_instruction(
                        instruction.fetched_a,
                        instruction.fetched_b,
                        self.hidden_state.reg_excess,
                    ) {
                        InstructionResult::None => { /*Nothing needs to be done here. Just continue to the next instruction.*/
                        }
                        InstructionResult::Value { val } => {
                            self.store_value(
                                &instruction.operand_b.as_ref().expect("Bad b-operand"),
                                memory.dup(),
                                instruction.operand_a.uses_next_word(),
                                val,
                            );
                        }
                        InstructionResult::ValueCarry { val, ex } => {
                            self.store_value(
                                &instruction.operand_b.as_ref().expect("Bad b-operand"),
                                memory.dup(),
                                instruction.operand_a.uses_next_word(),
                                val,
                            );
                            self.hidden_state.reg_excess = ex;
                        }
                        InstructionResult::ValueIncrement { val } => {
                            self.store_value(
                                &instruction.operand_b.as_ref().expect("Bad b-operand"),
                                memory.dup(),
                                instruction.operand_a.uses_next_word(),
                                val,
                            );
                            self.registers.reg_i += 1;
                            self.registers.reg_j += 1;
                        }
                        InstructionResult::ValueDecrement { val } => {
                            self.store_value(
                                &instruction.operand_b.as_ref().expect("Bad b-operand"),
                                memory.dup(),
                                instruction.operand_a.uses_next_word(),
                                val,
                            );
                            self.registers.reg_i -= 1;
                            self.registers.reg_j -= 1;
                        }
                        InstructionResult::Skip => {
                            //No value to save, *but*. Will need to start skipping over stuff.
                            self.hidden_state.instruction_state = TickStep::SkipCondition;
                            //self.hidden_state.program_counter += instruction.word_size();
                            return (self, Ok(TickResult::Instruction));
                        }
                        InstructionResult::Special => {
                            let instr_ref = self
                                .hidden_state
                                .current_instruction
                                .clone()
                                .expect("No a operand, somehow.");
                            match instr_ref.opcode {
                                DcpuInstruction::Jsr => {
                                    let next_instruction = self.hidden_state.program_counter
                                        + instr_ref.word_size().into();
                                    {
                                        let mut mem_ref = memory.borrow_mut();
                                        mem_ref[self.hidden_state.stack_pointer.to_usize()] =
                                            next_instruction;
                                    }
                                    self.hidden_state.stack_pointer += 1;
                                    self.hidden_state.program_counter = instr_ref.fetched_a;
                                }
                                DcpuInstruction::Int => {
                                    self.hidden_state
                                        .interrupt_queue
                                        .push_back(instr_ref.fetched_a);
                                }
                                DcpuInstruction::Iag => {
                                    if let Ok(b) = instr_ref.operand_a.clone().try_into() {
                                        self.store_value(
                                            &b,
                                            memory.dup(),
                                            false,
                                            self.hidden_state.interrupt_address,
                                        );
                                    }; //If this fails, it's a small literal which should silently
                                    //fail anyway.
                                }
                                DcpuInstruction::Ias => {
                                    self.hidden_state.interrupt_address = instr_ref.fetched_a;
                                }
                                DcpuInstruction::Rfi => {
                                    //Grab two items from the stack. One for the A register, one for PC
                                    let stack_pc;
                                    let stack_reg_a;
                                    {
                                        let mem_ref = memory.borrow();
                                        stack_pc =
                                            mem_ref[self.hidden_state.stack_pointer.to_usize()];
                                        stack_reg_a =
                                            mem_ref[self.hidden_state.stack_pointer.to_usize() - 1];
                                    }
                                    self.hidden_state.stack_pointer += 2;
                                    self.hidden_state.program_counter = stack_pc;
                                    self.registers.reg_a = stack_reg_a;
                                    self.hidden_state.queue_incoming_interrupts = false;
                                }
                                DcpuInstruction::Iaq => {
                                    //weird instruction.
                                    if instr_ref.fetched_a == 0.into() {
                                        self.hidden_state.queue_incoming_interrupts = true;
                                    } else {
                                        self.hidden_state.queue_incoming_interrupts = false;
                                    }
                                }
                                DcpuInstruction::Hwn => {
                                    return (
                                        self,
                                        Ok(TickResult::NumberHardware(instr_ref.operand_a)),
                                    );
                                }
                                DcpuInstruction::Hwq => {
                                    return (
                                        self,
                                        Ok(TickResult::QueryHardware(instr_ref.fetched_a)),
                                    );
                                }
                                DcpuInstruction::Hwi => {
                                    return (
                                        self,
                                        Ok(TickResult::InterruptHardware(instr_ref.fetched_a)),
                                    );
                                }
                                DcpuInstruction::Undefined => {
                                    panic!("This should never be possible!!!");
                                }
                                _ => {
                                    panic!("Normal opcode in special opcode handling section.")
                                }
                            }
                        }
                    }

                    self.hidden_state.instruction_state = Ready;

                    if let Some(BOperand::ProgramCounter) = instruction.operand_b {
                        //Do nothing.
                    } else if let AOperand::ProgramCounter = instruction.operand_a
                        && instruction.opcode.is_special()
                    {
                        //still do nothing.
                    } else {
                        //Program counter *not* touched by instruction, update "normally."
                        self.hidden_state.program_counter += 1;
                    }

                    return (self, Ok(TickResult::Instruction));
                }
                TickStep::Stall(x) => {
                    self.hidden_state.instruction_state = Stall(x - 1);
                    break;
                }
                TickStep::InterruptStall(0) => {
                    self.hidden_state.instruction_state = Ready;
                    break;
                }
                TickStep::InterruptStall(x) => {
                    self.hidden_state.instruction_state = InterruptStall(x - 1);
                    break;
                }
            }
        }

        (self, Ok(TickResult::PartialInstr))
    }

    ///Fetch the current value for the source/a-operand. Takes a snapshot of the value as-it-is.
    fn fetch_a_value(&mut self, operand: AOperand, memory: Memory) -> Word {
        let mem_ref = memory.borrow_mut();
        let retval = match operand {
            AOperand::RegA => self.registers.reg_a,
            AOperand::RegB => self.registers.reg_b,
            AOperand::RegC => self.registers.reg_c,
            AOperand::RegX => self.registers.reg_x,
            AOperand::RegY => self.registers.reg_y,
            AOperand::RegZ => self.registers.reg_z,
            AOperand::RegI => self.registers.reg_i,
            AOperand::RegJ => self.registers.reg_j,
            AOperand::DerefA => {
                let reg_temp = self.registers.reg_a.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefB => {
                let reg_temp = self.registers.reg_b.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefC => {
                let reg_temp = self.registers.reg_c.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefX => {
                let reg_temp = self.registers.reg_x.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefY => {
                let reg_temp = self.registers.reg_y.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefZ => {
                let reg_temp = self.registers.reg_z.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefI => {
                let reg_temp = self.registers.reg_i.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::DerefJ => {
                let reg_temp = self.registers.reg_j.to_usize();
                mem_ref[reg_temp]
            }
            AOperand::OffsetA => {
                let reg_temp = self.registers.reg_a.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetB => {
                let reg_temp = self.registers.reg_b.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetC => {
                let reg_temp = self.registers.reg_c.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetX => {
                let reg_temp = self.registers.reg_x.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetY => {
                let reg_temp = self.registers.reg_y.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetZ => {
                let reg_temp = self.registers.reg_z.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetI => {
                let reg_temp = self.registers.reg_i.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::OffsetJ => {
                let reg_temp = self.registers.reg_j.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            AOperand::Pop => {
                let stack_pointer = self.hidden_state.stack_pointer.to_usize();
                self.hidden_state.stack_pointer -= 1;
                mem_ref[stack_pointer]
            }
            AOperand::Peek => mem_ref[self.hidden_state.stack_pointer.to_usize()],
            AOperand::Pick => {
                let stack_pointer = self.hidden_state.stack_pointer.to_usize();
                let next_word = mem_ref[self.hidden_state.program_counter.to_usize()];
                self.hidden_state.program_counter += 1;
                mem_ref[stack_pointer + next_word.to_usize()]
            }
            AOperand::StackPointer => self.hidden_state.stack_pointer,
            AOperand::ProgramCounter => self.hidden_state.program_counter,
            AOperand::Excess => self.hidden_state.reg_excess,
            AOperand::DerefImmediate => {
                let next_word = mem_ref[self.hidden_state.program_counter.to_usize() + 1];
                self.hidden_state.program_counter += 1;
                mem_ref[next_word.to_usize()]
            }
            AOperand::ValueImmediate => {
                let next_word = mem_ref[self.hidden_state.program_counter.to_usize() + 1];
                self.hidden_state.program_counter += 1;
                next_word
            }
            AOperand::Literal(word) => word,
        };
        retval
            .try_into()
            .expect("impossible Word conversion error.")
    }

    ///Fetch the current value for the destination/b-operand. Takes a snapshot of the value as-it-is.
    fn fetch_b_value(&mut self, operand: &BOperand, memory: Memory) -> Word {
        let mem_ref = memory.borrow_mut();
        let retval = match operand {
            BOperand::RegA => self.registers.reg_a,
            BOperand::RegB => self.registers.reg_b,
            BOperand::RegC => self.registers.reg_c,
            BOperand::RegX => self.registers.reg_x,
            BOperand::RegY => self.registers.reg_y,
            BOperand::RegZ => self.registers.reg_z,
            BOperand::RegI => self.registers.reg_i,
            BOperand::RegJ => self.registers.reg_j,
            BOperand::DerefA => {
                let reg_temp = self.registers.reg_a.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefB => {
                let reg_temp = self.registers.reg_b.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefC => {
                let reg_temp = self.registers.reg_c.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefX => {
                let reg_temp = self.registers.reg_x.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefY => {
                let reg_temp = self.registers.reg_y.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefZ => {
                let reg_temp = self.registers.reg_z.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefI => {
                let reg_temp = self.registers.reg_i.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::DerefJ => {
                let reg_temp = self.registers.reg_j.to_usize();
                mem_ref[reg_temp]
            }
            BOperand::OffsetA => {
                let reg_temp = self.registers.reg_a.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetB => {
                let reg_temp = self.registers.reg_b.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetC => {
                let reg_temp = self.registers.reg_c.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetX => {
                let reg_temp = self.registers.reg_x.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetY => {
                let reg_temp = self.registers.reg_y.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetZ => {
                let reg_temp = self.registers.reg_z.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetI => {
                let reg_temp = self.registers.reg_i.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::OffsetJ => {
                let reg_temp = self.registers.reg_j.to_usize();
                let pc = self.hidden_state.program_counter.to_usize();
                self.hidden_state.program_counter += 1;
                mem_ref[reg_temp + pc]
            }
            BOperand::Push => {
                //Note to self: If used as a destination value, the stack pointer
                //gets updated when writing the result value.
                let stack_pointer = self.hidden_state.stack_pointer.to_usize();
                mem_ref[stack_pointer]
            }
            BOperand::Peek => mem_ref[self.hidden_state.stack_pointer.to_usize()],
            BOperand::Pick => {
                let stack_pointer = self.hidden_state.stack_pointer.to_usize();
                let next_word = mem_ref[self.hidden_state.program_counter.to_usize()];
                self.hidden_state.program_counter += 1;
                mem_ref[stack_pointer + next_word.to_usize()]
            }
            BOperand::StackPointer => self.hidden_state.stack_pointer,
            BOperand::ProgramCounter => self.hidden_state.program_counter,
            BOperand::Excess => self.hidden_state.reg_excess,
            BOperand::DerefImmediate => {
                let next_word = mem_ref[self.hidden_state.program_counter.to_usize()];
                self.hidden_state.program_counter += 1;
                mem_ref[next_word.to_usize()]
            }
            BOperand::ValueImmediate => {
                let next_word = mem_ref[self.hidden_state.program_counter.to_usize()];
                self.hidden_state.program_counter += 1;
                next_word
            }
        };
        retval
    }

    ///Store a value in the correct location, according to the provided `BOperand`. `a_next_word` should be set to the result
    /// of calling `uses_next_word()` on the `AOperand` instance for this instruction.
    pub(crate) fn store_value(
        &mut self,
        operand: &BOperand,
        memory: Memory,
        a_next_word: bool,
        value: Word,
    ) {
        match operand {
            BOperand::RegA => self.registers.reg_a = value,
            BOperand::RegB => self.registers.reg_b = value,
            BOperand::RegC => self.registers.reg_c = value,
            BOperand::RegX => self.registers.reg_x = value,
            BOperand::RegY => self.registers.reg_y = value,
            BOperand::RegZ => self.registers.reg_z = value,
            BOperand::RegI => self.registers.reg_i = value,
            BOperand::RegJ => self.registers.reg_j = value,
            BOperand::DerefA => {
                let dest_addr = self.registers.reg_a.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefB => {
                let dest_addr = self.registers.reg_b.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefC => {
                let dest_addr = self.registers.reg_c.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefX => {
                let dest_addr = self.registers.reg_x.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefY => {
                let dest_addr = self.registers.reg_y.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefZ => {
                let dest_addr = self.registers.reg_z.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefI => {
                let dest_addr = self.registers.reg_i.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::DerefJ => {
                let dest_addr = self.registers.reg_j.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::OffsetA => {
                let mut dest_addr = self.registers.reg_a.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetB => {
                let mut dest_addr = self.registers.reg_b.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetC => {
                let mut dest_addr = self.registers.reg_c.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetX => {
                let mut dest_addr = self.registers.reg_x.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetY => {
                let mut dest_addr = self.registers.reg_y.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetZ => {
                let mut dest_addr = self.registers.reg_z.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetI => {
                let mut dest_addr = self.registers.reg_i.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::OffsetJ => {
                let mut dest_addr = self.registers.reg_j.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    //Separate block, to ensure the .borrow() gets dropped and the next use of memory doesn't panic.
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::Push => {
                let dest_addr = self.hidden_state.stack_pointer - 1;
                self.hidden_state.stack_pointer = dest_addr;
                memory.borrow_mut()[dest_addr.to_usize()] = value;
            }
            BOperand::Peek => {
                let dest_addr = self.hidden_state.stack_pointer.to_usize();
                memory.borrow_mut()[dest_addr] = value;
            }
            BOperand::Pick => {
                let mut dest_addr = self.hidden_state.stack_pointer.to_usize();
                let mut offset_addr = self.hidden_state.program_counter.to_usize() + 1;
                if a_next_word {
                    offset_addr += 1
                };
                {
                    dest_addr += memory.borrow()[offset_addr & 0xffff].to_usize();
                }
                {
                    memory.borrow_mut()[dest_addr] = value;
                }
            }
            BOperand::StackPointer => {
                self.hidden_state.stack_pointer = value;
            }
            BOperand::ProgramCounter => {
                self.hidden_state.program_counter = value;
            }
            BOperand::Excess => {
                self.hidden_state.reg_excess = value;
            }
            BOperand::DerefImmediate => todo!(), //Not sure what this should do...
            BOperand::ValueImmediate => { /*Fails silently.*/ }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_execute() {
        //let mut memory: Box<[Word]> = Box::from([Word(0); 0xffff]);
        //memory[0] = (0x08 | (0x01 << 5)).into(); //MOD B, A
        //let memory = Rc::new(RefCell::new(memory));
        let memory = Memory::new_empty();
        {
            //Separate scope to ensure the mutable borrow gets dropped.
            memory.borrow_mut()[0] = (0x08 | (0x01 << 5)).into();
        }
        let processor = VirtualCpu::default();
        let (processor, tick_result) = processor.processor_step(memory.dup());
        assert_eq!(Ok(TickResult::PartialInstr), tick_result);
        let (processor, tick_result) = processor.processor_step(memory.dup());
        assert_eq!(Ok(TickResult::PartialInstr), tick_result);
        let (_, tick_result) = processor.processor_step(memory.dup());
        assert_eq!(Ok(TickResult::Instruction), tick_result);
    }

    #[test]
    fn test_fibbonacci_seq() {
        let test_program: [Word; 15] = [
            0b100001_00000_00001.into(), //SET A, 0
            0b100010_00001_00001.into(), //SET B, 1
            0b011111_00010_00001.into(), //SET C, 0x0100
            0b0000000100000000.into(),
            0b011111_00011_00001.into(), //SET X, 0x0200
            0b0000001000000000.into(),
            0b000001_00000_00010.into(), //ADD A, B (address: 6)
            0b000000_01010_00001.into(), //SET [C], A
            0b000001_00000_01100.into(), //XOR A, B
            0b000000_00001_01100.into(), //XOR B, A
            0b000001_00000_01100.into(), //XOR A, B
            0b100010_00010_00010.into(), //ADD 1, C (address: B/11)
            0b000011_00010_10110.into(), //IFL C, X
            0b100111_11100_00001.into(), //SET PC, 6
            0b100001_11100_00010.into(), //ADD PC, 0 (address: E/14)
        ];

        let memory = Memory::new_preinit(&test_program[..]);

        let mut processor = VirtualCpu::default();

        let mut last_c = Word(0);
        let mut ticks = 0;

        while ticks < 16 {
            let result: Result<TickResult, Word>;
            (processor, result) = processor.processor_step(memory.dup());

            println!(
                "A:{:04x}; B:{:04x}; C:{:04x}; X:{:04x}; PC:{:04x}",
                *processor.registers.reg_a,
                *processor.registers.reg_b,
                *processor.registers.reg_c,
                *processor.registers.reg_x,
                *processor.hidden_state.program_counter
            );

            //As a 'terminating condition' for the test: If register C doesn't change for 16
            // ticks, then the program must be in the infinite loop and finished.
            ticks += 1;
            if last_c != processor.registers.reg_c {
                last_c = processor.registers.reg_c;
                ticks = 0;
            }
            if let Err(w) = result {
                assert!(false, "Error at instruction {:x}", *w);
            }
        }

        assert_eq!(
            Word(0x000E),
            processor.hidden_state.program_counter,
            "Halted at instruction 0x{:04x} instead of 0x000E",
            *processor.hidden_state.program_counter
        );
        let mem_borrow = memory.borrow();
        for i in 0x0100..0x0200usize {
            print!("{}, ", *mem_borrow[i]);
        }
    }
}
