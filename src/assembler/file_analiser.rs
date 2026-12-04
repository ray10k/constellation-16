#[derive(Debug, PartialEq, Eq)]
///Steps of the assembly process.
pub(crate) enum AssemblyFile {
    ///The file path is known, but not yet fetched.
    Unfetched { file_path: String },
    ///The contents of the file are fetched, currently as a string-in-memory.
    Unparsed { file_contents: String },
    ///The file has been split up into tokens, each representing one section of a line.
    Tokenized {},
    ///The tokens have been 'condensed' to instruction-structs.
    Parsed {},
    ///All work is done, a binary blob is ready for saving as a memory file.
    Assembled {},
}
