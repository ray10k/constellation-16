use clap::Parser;
use std::fs::{File, metadata};
use std::io::prelude::*;

use crate::file_analiser::AssemblyFile;

mod file_analiser;
mod tokenizer;

//Starting point for the Observatory assembler.
#[derive(Parser, Debug)]
struct Args {
    #[arg(help = "Source files to assemble. More than one will fail (for now)")]
    source_files: Vec<String>,
}

fn main() {
    let args = Args::parse();
    let files_to_fetch: Vec<AssemblyFile> = args
        .source_files
        .into_iter()
        .map(|path| AssemblyFile::Unfetched { file_path: path })
        .collect();

    if files_to_fetch.len() > 1 {
        panic!("Parsing of multiple files not yet implemented.");
    }

    let files_to_tokenize: Vec<AssemblyFile> = files_to_fetch
        .into_iter()
        .map(|f| {
            if let AssemblyFile::Unfetched { file_path } = f {
                let metadata = metadata(&file_path)
                    .expect(&format!("Could not open file {file_path} for inspection."));
                let mut file = File::open(&file_path)
                    .expect(&format!("Could not open file {file_path} for reading."));
                let mut file_buff = String::with_capacity(metadata.len() as usize);
                file.read_to_string(&mut file_buff)
                    .expect(&format!("Could not read file {file_path}."));
                return AssemblyFile::Unparsed {
                    file_contents: file_buff,
                };
            };
            f
        })
        .collect();
}
